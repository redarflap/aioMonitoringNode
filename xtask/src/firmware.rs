//! Builds the firmware of one node from `nodes.toml`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

use proto::Field;

use crate::config::{self, Board, Chip, Node, Power, Radio, Source};
use crate::{mqtt, schemas, validate};

/// The folder with our own bootloader for each chip, from the repo root.
const BOOTLOADERS: &str = "firmware/bootloader";
/// The flash layout of every board, from the repo root.
const PARTITIONS: &str = "firmware/node/partitions.csv";
/// The partition a USB flash writes the firmware to.
const FIRST_SLOT: &str = "ota_0";
/// The partition that says which slot to start. Empty means the first one.
const SLOT_CHOICE: &str = "otadata";

/// What cargo needs to know to build the firmware of one node.
struct Firmware {
    /// The chip of the node's board.
    chip: Chip,
    /// The radio chip of the node's board.
    radio: Radio,
    /// Whether the node deep-sleeps. Then its HP firmware embeds the
    /// coprocessor program `lp-tempsense`, which is built first.
    deep_sleep: bool,
    /// The node's sources.
    sources: Vec<Source>,
    /// `AIO_*` env vars with the node's values and its board's pins and settings.
    /// The firmware reads them with `env!`.
    env: BTreeMap<String, String>,
}

/// Builds the node's firmware and returns the path of its ELF file.
pub fn build(node_name: &str) -> Result<PathBuf, String> {
    let firmware = resolve(node_name)?;
    firmware.cargo("build")?;
    Ok(firmware.elf())
}

/// Builds the firmware of every node in `nodes.toml`, one after the other, and
/// stops at the first one that fails. Nodes on the same chip share one ELF path,
/// so each build overwrites the ELF of the one before.
pub fn build_all() -> Result<(), String> {
    let nodes = config::load_nodes()?;
    for node_name in nodes.nodes.keys() {
        println!("== {node_name}");
        build(node_name).map_err(|e| format!("{node_name}: {e}"))?;
    }
    println!("built {} nodes", nodes.nodes.len());
    Ok(())
}

/// Runs clippy on the node's firmware.
pub fn clippy(node_name: &str) -> Result<(), String> {
    resolve(node_name)?.cargo("clippy")
}

/// Builds the node's firmware, publishes `schemas.json`, flashes the firmware
/// and shows the log.
pub fn run(node_name: &str, port: Option<&str>) -> Result<(), String> {
    let firmware = resolve(node_name)?;
    firmware.cargo("build")?;
    // So the decoder knows the node before its first packet. `resolve` has
    // already validated the config. Flashing works without the broker, so a
    // failure is only a warning.
    let published = config::load_nodes()
        .and_then(|nodes| schemas::write(&nodes))
        .and_then(|text| mqtt::publish_schemas(&text));
    if let Err(e) = published {
        eprintln!("warning: schemas.json isn't published: {e}");
    }
    wait(
        "espflash flash",
        espflash("flash", port)
            .arg("--bootloader")
            .arg(firmware.chip.bootloader())
            .arg("--partition-table")
            .arg(config::repo_root().join(PARTITIONS))
            // Into the first slot. After an update over Wi-Fi, the node may
            // run from the second one, and would go on doing so: erasing the
            // note about it makes the bootloader start the first slot again.
            .args(["--target-app-partition", FIRST_SLOT])
            .args(["--erase-parts", SLOT_CHOICE])
            .arg("--monitor")
            .arg(firmware.elf()),
    )
}

/// Shows the log of a node that is already flashed. espflash needs the ELF file
/// to turn the defmt log back into text.
pub fn monitor(node_name: &str, port: Option<&str>) -> Result<(), String> {
    let elf = resolve(node_name)?.elf();
    if !elf.exists() {
        return Err(format!(
            "{} doesn't exist; run `cargo xtask build {node_name}` first",
            elf.display()
        ));
    }
    wait(
        "espflash monitor",
        espflash("monitor", port).arg("--elf").arg(&elf),
    )
}

/// Validates the config files, then looks up the node and its board.
fn resolve(node_name: &str) -> Result<Firmware, String> {
    let boards = config::load_boards()?;
    let nodes = config::load_nodes()?;
    validate::run(&boards, &nodes)?;

    let Some(node) = nodes.nodes.get(node_name) else {
        let names: Vec<&str> = nodes.nodes.keys().map(String::as_str).collect();
        return Err(format!(
            "node `{node_name}` isn't in nodes.toml; the nodes are: {}",
            names.join(", ")
        ));
    };
    // `validate::run` has already checked that the board exists.
    let board = &boards[&node.board];

    let mut env = node_env(node);
    env.extend(board_env(board));
    Ok(Firmware {
        chip: board.chip,
        radio: board.radio,
        deep_sleep: matches!(node.power, Power::DeepSleep),
        sources: node.sources.keys().copied().collect(),
        env,
    })
}

/// The node's values from `nodes.toml`, as env vars for `firmware/node/src/config.rs`.
/// Each source with fields gets `AIO_THRESHOLDS_<SOURCE>`, for example
/// `AIO_THRESHOLDS_BATTERY=-`: its fixed fields, then its group's fields.
fn node_env(node: &Node) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = [
        ("AIO_NODE_ID", node.node_id.to_string()),
        ("AIO_HEARTBEAT", node.heartbeat.to_string()),
        ("AIO_MIN_INTERVAL", node.min_interval.to_string()),
    ]
    .into_iter()
    .map(|(var, value)| (var.to_string(), value))
    .collect();
    for (source, params) in &node.sources {
        if let Some(max) = params.max_per_bus {
            env.insert("AIO_DS18B20_MAX_PER_BUS".to_string(), max.to_string());
        }
        if let Some(seconds) = params.idle_interval {
            env.insert(
                "AIO_HEATMETER_IDLE_INTERVAL".to_string(),
                seconds.to_string(),
            );
        }
        if let Some(seconds) = params.long_idle_interval {
            env.insert(
                "AIO_HEATMETER_LONG_IDLE_INTERVAL".to_string(),
                seconds.to_string(),
            );
        }
        let fields = source.threshold_fields();
        // Sources that aren't ported yet have no fields, so nothing to export.
        if !fields.is_empty() {
            let var = format!("AIO_THRESHOLDS_{}", source.name().to_uppercase());
            env.insert(var, thresholds(&fields, &params.thresholds));
        }
    }
    env
}

/// One threshold per field in `fields` order, comma-separated: the override
/// from `nodes.toml` if there is one, else the field's default. `-` for none.
/// For example `5,-,0`.
fn thresholds(fields: &[Field], overrides: &BTreeMap<String, u32>) -> String {
    let list: Vec<String> = fields
        .iter()
        .map(
            |field| match overrides.get(field.key).copied().or(field.threshold) {
                Some(threshold) => threshold.to_string(),
                None => "-".to_string(),
            },
        )
        .collect();
    list.join(",")
}

/// The board's pins and settings from `boards.toml`, as env vars for
/// `firmware/node/src/config.rs`. `lora.sck = 6` becomes `AIO_PIN_LORA_SCK=6`,
/// `tcxo_mv = 1800` becomes `AIO_TCXO_MV=1800`, `battery.divider = 2.0` becomes
/// `AIO_BATTERY_DIVIDER_PERMILLE=2000`, so the firmware only does integer math.
/// The 1-Wire buses become one list, `onewire = [3, 4]` `AIO_PIN_ONEWIRE=3,4`;
/// `onewire_power = 1` becomes `AIO_PIN_ONEWIRE_POWER=1`.
/// What the board doesn't have (like `busy` on an SX127x board) isn't exported.
fn board_env(board: &Board) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = board
        .pins()
        .into_iter()
        // Exported below, as one list.
        .filter(|(name, _)| !name.starts_with("onewire."))
        .map(|(name, gpio)| {
            let var = format!("AIO_PIN_{}", name.replace('.', "_").to_uppercase());
            (var, gpio.to_string())
        })
        .collect();
    if let Some(mv) = board.tcxo_mv {
        env.insert("AIO_TCXO_MV".to_string(), mv.to_string());
    }
    if !board.onewire.is_empty() {
        let pins: Vec<String> = board.onewire.iter().map(u8::to_string).collect();
        env.insert("AIO_PIN_ONEWIRE".to_string(), pins.join(","));
    }
    if let Some(battery) = &board.battery {
        let permille = (battery.divider * 1000.0).round() as u32;
        env.insert(
            "AIO_BATTERY_DIVIDER_PERMILLE".to_string(),
            permille.to_string(),
        );
        if let Some(mv) = battery.stop_below_mv {
            env.insert("AIO_BATTERY_STOP_BELOW_MV".to_string(), mv.to_string());
        }
    }
    env
}

impl Firmware {
    /// Runs `cargo <subcommand>` inside `firmware/node`, so cargo also reads
    /// `firmware/node/.cargo/config.toml`. Cargo rebuilds by itself when an
    /// `AIO_*` value changes. A deep-sleep node's firmware embeds the
    /// coprocessor program, so that one is built first.
    fn cargo(&self, subcommand: &str) -> Result<(), String> {
        if self.deep_sleep {
            build_lp(self.chip)?;
        }
        wait(
            &format!("cargo {subcommand}"),
            self.chip
                .cargo(subcommand)
                .args(["--release", "--target", self.chip.target()])
                .args(["--features", &self.features().join(",")])
                .envs(&self.env)
                .current_dir(config::repo_root().join("firmware").join("node")),
        )
    }

    /// The cargo features that pick the chip, the radio, the power mode and
    /// the sources.
    fn features(&self) -> Vec<&'static str> {
        let mut features = vec![self.chip.feature(), self.radio.feature()];
        if self.deep_sleep {
            features.push("deep-sleep");
        }
        features.extend(self.sources.iter().map(Source::feature));
        features
    }

    /// The file that `cargo build` writes. All crates of the workspace share the
    /// `target/` folder in the repo root.
    fn elf(&self) -> PathBuf {
        config::repo_root()
            .join("target")
            .join(self.chip.target())
            .join("release")
            .join("node")
    }
}

/// Builds the coprocessor program `lp-tempsense` for `chip`. It's the same
/// for every node of a chip: the node's values come in the `lp-shared` block
/// at run time, so it takes no `AIO_*` vars. The HP firmware embeds it from
/// `target/<lp target>/release/lp-tempsense`.
fn build_lp(chip: Chip) -> Result<(), String> {
    wait(
        "cargo build (lp-tempsense)",
        Command::new("cargo")
            .args(["build", "--release", "--target", chip.lp_target()])
            .args(["--features", chip.feature()])
            .current_dir(config::repo_root().join("firmware").join("lp-tempsense")),
    )
}

/// Starts an `espflash <subcommand>` command that decodes the defmt log.
/// Without a port, espflash looks for the board itself.
fn espflash(subcommand: &str, port: Option<&str>) -> Command {
    let mut command = Command::new("espflash");
    command.args([subcommand, "--log-format", "defmt"]);
    if let Some(port) = port {
        command.args(["--port", port]);
    }
    command
}

/// Runs `command` and waits until it ends. Its output goes straight to the terminal.
/// `name` is what error messages call it, for example `cargo build`.
fn wait(name: &str, command: &mut Command) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("can't start {name}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed"))
    }
}

impl Chip {
    /// Our bootloader for this chip: ESP-IDF's, with the rollback that
    /// espflash's own lacks. See `firmware/bootloader/README.md`.
    fn bootloader(&self) -> PathBuf {
        config::repo_root()
            .join(BOOTLOADERS)
            .join(format!("{}.bin", self.feature()))
    }

    /// Starts `cargo <subcommand>` with the toolchain this chip needs.
    ///
    /// It starts `cargo` by name, not through the `CARGO` env var that
    /// `cargo xtask` sets: that one points straight to the stable cargo, which
    /// doesn't understand `+esp`.
    fn cargo(&self, subcommand: &str) -> Command {
        let mut command = Command::new("cargo");
        match self {
            Chip::Esp32c6 => command.arg(subcommand),
            // S3 only; delete this arm together with S3 support. Normal Rust can't
            // compile for the S3's Xtensa CPU, so it takes Espressif's `esp`
            // toolchain. That one has no ready-made `core` library for the S3, so
            // cargo builds it from source (`build-std`).
            Chip::Esp32s3 => command.args(["+esp", subcommand, "-Zbuild-std=core"]),
        };
        command
    }

    /// The compiler's name for the chip's CPU.
    fn target(&self) -> &'static str {
        match self {
            Chip::Esp32c6 => "riscv32imac-unknown-none-elf",
            Chip::Esp32s3 => "xtensa-esp32s3-none-elf",
        }
    }

    /// The compiler's name for the chip's coprocessor: the C6's LP core, the
    /// S3's ULP-RISC-V, which lacks the atomic extension.
    fn lp_target(&self) -> &'static str {
        match self {
            Chip::Esp32c6 => "riscv32imac-unknown-none-elf",
            // S3 only; delete this arm together with S3 support.
            Chip::Esp32s3 => "riscv32imc-unknown-none-elf",
        }
    }

    /// The cargo feature that picks this chip in `firmware/node` and
    /// `firmware/lp-tempsense`.
    fn feature(&self) -> &'static str {
        match self {
            Chip::Esp32c6 => "esp32c6",
            Chip::Esp32s3 => "esp32s3",
        }
    }
}

impl Radio {
    /// The cargo feature that picks this radio chip in `firmware/node`.
    fn feature(&self) -> &'static str {
        match self {
            Radio::Sx126x => "sx126x",
            Radio::Sx127x => "sx127x",
        }
    }
}

impl Source {
    /// The cargo feature that turns this source on in `firmware/node`.
    fn feature(&self) -> &'static str {
        match self {
            Source::Ds18b20 => "source-ds18b20",
            Source::Battery => "source-battery",
            Source::Eder => "source-eder",
            Source::Pyromat => "source-pyromat",
            Source::Heatmeter => "source-heatmeter",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_idf_part::{AppType, DataType, PartitionTable, SubType, Type};

    #[test]
    fn two_equal_slots_fit_the_smallest_flash() {
        let csv = std::fs::read_to_string(config::repo_root().join(PARTITIONS)).unwrap();
        let table = PartitionTable::try_from_str(csv).unwrap();
        // No overlaps, and every slot starts at a multiple of 64 KB.
        table.validate().unwrap();

        let first = table.find(FIRST_SLOT).unwrap();
        assert_eq!(first.subtype(), SubType::App(AppType::Ota_0));
        let choice = table.find(SLOT_CHOICE).unwrap();
        assert_eq!(choice.subtype(), SubType::Data(DataType::Ota));

        let slots: Vec<u32> = table
            .partitions()
            .iter()
            .filter(|partition| partition.ty() == Type::App)
            .map(|partition| partition.size())
            .collect();
        assert_eq!(slots, [1984 * 1024; 2]);

        let end = table.partitions().iter().map(|p| p.offset() + p.size());
        assert!(end.max().unwrap() <= 4 * 1024 * 1024);
    }

    #[test]
    fn each_chip_has_its_bootloader() {
        // The chip numbers from ESP-IDF's `esp_chip_id_t`.
        for (chip, id) in [(Chip::Esp32c6, 13), (Chip::Esp32s3, 9)] {
            let image = std::fs::read(chip.bootloader()).unwrap();
            assert_eq!(image[0], 0xE9, "{chip:?}: not an ESP image");
            assert_eq!(u16::from_le_bytes([image[12], image[13]]), id, "{chip:?}");
            // It starts at 0, and the partition table comes at 0x8000.
            assert!(image.len() <= 0x8000, "{chip:?}: too big");
        }
    }

    #[test]
    fn pins_become_env_vars() {
        let board: Board = toml::from_str(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20 }
            battery = { adc = 3, divider = 4.014 }
            "#,
        )
        .unwrap();
        let env = board_env(&board);
        assert_eq!(env["AIO_PIN_LORA_SCK"], "6");
        assert_eq!(env["AIO_PIN_LORA_IRQ"], "20");
        assert_eq!(env["AIO_PIN_BATTERY_ADC"], "3");
        assert_eq!(env["AIO_BATTERY_DIVIDER_PERMILLE"], "4014");
        // An SX127x board has no `busy` pin and no TCXO, so they aren't exported.
        assert!(!env.contains_key("AIO_PIN_LORA_BUSY"));
        assert!(!env.contains_key("AIO_TCXO_MV"));
        assert_eq!(env.len(), 8);
    }

    #[test]
    fn onewire_pins_become_one_list() {
        let board: Board = toml::from_str(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }
            onewire = [3, 4]
            "#,
        )
        .unwrap();
        let env = board_env(&board);
        assert_eq!(env["AIO_PIN_ONEWIRE"], "3,4");
        assert!(!env.keys().any(|var| var.starts_with("AIO_PIN_ONEWIRE_")));
    }

    #[test]
    fn battery_stop_becomes_env_var() {
        let env = |stop: &str| {
            let board: Board = toml::from_str(&format!(
                r#"
                chip = "esp32c6"
                radio = "sx127x"
                lora = {{ sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }}
                battery = {{ adc = 0, divider = 2.0{stop} }}
                "#
            ))
            .unwrap();
            board_env(&board)
        };
        let with = env(", stop_below_mv = 3200");
        assert_eq!(with["AIO_BATTERY_STOP_BELOW_MV"], "3200");
        assert!(!env("").contains_key("AIO_BATTERY_STOP_BELOW_MV"));
    }

    #[test]
    fn onewire_power_becomes_env_var() {
        let board: Board = toml::from_str(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }
            onewire = [3, 4]
            onewire_power = 1
            "#,
        )
        .unwrap();
        let env = board_env(&board);
        assert_eq!(env["AIO_PIN_ONEWIRE"], "3,4");
        assert_eq!(env["AIO_PIN_ONEWIRE_POWER"], "1");
    }

    #[test]
    fn uart_and_can_pins_become_env_vars() {
        let board: Board = toml::from_str(
            r#"
            chip = "esp32s3"
            radio = "sx127x"
            lora = { sck = 36, mosi = 35, miso = 37, cs = 5, rst = 6 }
            uart = { rx = 17 }
            can = { tx = 42, rx = 41 }
            "#,
        )
        .unwrap();
        let env = board_env(&board);
        assert_eq!(env["AIO_PIN_UART_RX"], "17");
        assert!(!env.contains_key("AIO_PIN_UART_TX"));
        assert_eq!(env["AIO_PIN_CAN_TX"], "42");
        assert_eq!(env["AIO_PIN_CAN_RX"], "41");
    }

    #[test]
    fn uart_tx_becomes_env_var() {
        let board: Board = toml::from_str(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }
            uart = { tx = 6, rx = 7 }
            "#,
        )
        .unwrap();
        let env = board_env(&board);
        assert_eq!(env["AIO_PIN_UART_TX"], "6");
        assert_eq!(env["AIO_PIN_UART_RX"], "7");
    }

    #[test]
    fn tcxo_becomes_env_var() {
        let board: Board = toml::from_str(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            tcxo_mv = 1800
            lora = { sck = 5, mosi = 6, miso = 3, cs = 7, rst = 8, irq = 33, busy = 34 }
            "#,
        )
        .unwrap();
        assert_eq!(board_env(&board)["AIO_TCXO_MV"], "1800");
    }

    /// A node on board c6-dev with the given `sources.<name> = { ... }` lines.
    fn node(sources: &str) -> Node {
        toml::from_str(&format!(
            r#"
            board = "c6-dev"
            node_id = 100
            power = "always-on"
            heartbeat = 60
            min_interval = 10
            {sources}
            "#
        ))
        .unwrap()
    }

    #[test]
    fn thresholds_become_env_vars() {
        let env = node_env(&node(
            "sources.battery = {}
sources.eder = {}",
        ));
        // The battery's one field, voltage, has no default threshold.
        assert_eq!(env["AIO_THRESHOLDS_BATTERY"], "-");
        // One per eder field: flags, refill_mode, ... degassing_seconds.
        assert_eq!(
            env["AIO_THRESHOLDS_EDER"],
            "0,0,0,1,0,0,5,0,0,-,5,-,-,-,0,-,-,-"
        );
        assert!(!env.contains_key("AIO_THRESHOLDS_PYROMAT"));
    }

    #[test]
    fn threshold_override_becomes_env_var() {
        let env = node_env(&node("sources.battery = { thresholds = { voltage = 2 } }"));
        assert_eq!(env["AIO_THRESHOLDS_BATTERY"], "2");
    }

    #[test]
    fn group_thresholds_become_env_vars() {
        // ds18b20 has no fixed fields; `temp` of its group has default 7.
        let env = node_env(&node("sources.ds18b20 = { max_per_bus = 3 }"));
        assert_eq!(env["AIO_THRESHOLDS_DS18B20"], "7");
        let env = node_env(&node(
            "sources.ds18b20 = { max_per_bus = 3, thresholds = { temp = 2 } }",
        ));
        assert_eq!(env["AIO_THRESHOLDS_DS18B20"], "2");
    }

    #[test]
    fn max_per_bus_becomes_env_var() {
        let env = node_env(&node("sources.ds18b20 = { max_per_bus = 3 }"));
        assert_eq!(env["AIO_DS18B20_MAX_PER_BUS"], "3");
        let env = node_env(&node("sources.battery = {}"));
        assert!(!env.contains_key("AIO_DS18B20_MAX_PER_BUS"));
    }

    #[test]
    fn idle_intervals_become_env_vars() {
        let env = node_env(&node(
            "sources.heatmeter = { idle_interval = 600, long_idle_interval = 3600 }",
        ));
        assert_eq!(env["AIO_HEATMETER_IDLE_INTERVAL"], "600");
        assert_eq!(env["AIO_HEATMETER_LONG_IDLE_INTERVAL"], "3600");
        let env = node_env(&node("sources.battery = {}"));
        assert!(!env.contains_key("AIO_HEATMETER_IDLE_INTERVAL"));
        assert!(!env.contains_key("AIO_HEATMETER_LONG_IDLE_INTERVAL"));
    }

    /// A `u8` field with the given key and default threshold.
    fn field(key: &'static str, threshold: Option<u32>) -> Field {
        Field {
            key,
            ty: proto::Type::U8,
            divisor: 1,
            unit: None,
            device_class: None,
            state_class: None,
            threshold,
            bits: &[],
        }
    }

    #[test]
    fn thresholds_keep_field_order() {
        let fields = [
            field("a", Some(5)),
            field("b", None),
            field("c", Some(0)),
            field("d", Some(7)),
        ];
        assert_eq!(thresholds(&fields, &BTreeMap::new()), "5,-,0,7");

        // Overrides replace a number or a "none"; the order stays the same.
        let overrides = BTreeMap::from([("d".to_string(), 1), ("b".to_string(), 3)]);
        assert_eq!(thresholds(&fields, &overrides), "5,3,0,1");
    }

    #[test]
    fn sources_become_features() {
        let firmware = Firmware {
            chip: Chip::Esp32c6,
            radio: Radio::Sx127x,
            deep_sleep: false,
            sources: vec![Source::Battery, Source::Eder],
            env: BTreeMap::new(),
        };
        assert_eq!(
            firmware.features(),
            ["esp32c6", "sx127x", "source-battery", "source-eder"]
        );
    }

    #[test]
    fn deep_sleep_becomes_a_feature() {
        let firmware = Firmware {
            chip: Chip::Esp32s3,
            radio: Radio::Sx126x,
            deep_sleep: true,
            sources: vec![Source::Ds18b20, Source::Battery],
            env: BTreeMap::new(),
        };
        assert_eq!(
            firmware.features(),
            [
                "esp32s3",
                "sx126x",
                "deep-sleep",
                "source-ds18b20",
                "source-battery"
            ]
        );
    }
}
