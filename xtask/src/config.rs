//! The config files in the repo root: `boards.toml` and `nodes.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use proto::{Field, Group, Section};
use serde::Deserialize;

/// The whole `boards.toml` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoardsFile {
    boards: BTreeMap<String, Board>,
}

/// One `[boards.<name>]` entry.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    pub chip: Chip,
    pub radio: Radio,
    /// SX126x only: the voltage in mV that the radio feeds its TCXO through DIO3.
    /// Boards without a TCXO leave it out.
    pub tcxo_mv: Option<u16>,
    pub lora: LoraPins,
    /// Boards that can't measure their battery leave it out.
    pub battery: Option<BatteryPins>,
    /// The GPIO of each 1-Wire bus, for example `onewire = [3, 4]`. Each bus
    /// needs a 4.7 kΩ pull-up to 3.3 V. Boards without 1-Wire leave it out.
    #[serde(default)]
    pub onewire: Vec<u8>,
    /// The GPIO that switches the power supply of the 1-Wire buses, pull-ups
    /// included: high = on. Boards whose sensors always have power leave it
    /// out.
    pub onewire_power: Option<u8>,
    /// A UART to a device: the Eder (only `rx`) or the heat meter (`rx` and
    /// `tx`). Boards without one leave it out.
    pub uart: Option<UartPins>,
    /// A CAN bus through a transceiver, for example the Pyromat's. The node
    /// only listens, but the TWAI driver still takes a TX pin, which stays
    /// recessive. Boards without one leave it out.
    pub can: Option<CanPins>,
}

impl Board {
    /// Every pin of the board, as (name, GPIO number), for example ("lora.sck", 6).
    /// Add new pin groups (1-Wire, UART, ...) here, so the pin rules check them too.
    pub fn pins(&self) -> Vec<(String, u8)> {
        let mut pins = Vec::new();
        for (name, gpio) in self.lora.pins() {
            pins.push((format!("lora.{name}"), gpio));
        }
        if let Some(battery) = &self.battery {
            pins.push(("battery.adc".to_string(), battery.adc));
        }
        for (bus, &gpio) in self.onewire.iter().enumerate() {
            pins.push((format!("onewire.{bus}"), gpio));
        }
        if let Some(gpio) = self.onewire_power {
            pins.push(("onewire_power".to_string(), gpio));
        }
        if let Some(uart) = &self.uart {
            pins.push(("uart.rx".to_string(), uart.rx));
            if let Some(tx) = uart.tx {
                pins.push(("uart.tx".to_string(), tx));
            }
        }
        if let Some(can) = &self.can {
            pins.push(("can.tx".to_string(), can.tx));
            pins.push(("can.rx".to_string(), can.rx));
        }
        pins
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chip {
    Esp32c6,
    Esp32s3,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Radio {
    Sx126x,
    Sx127x,
}

/// GPIO numbers of the LoRa radio.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoraPins {
    pub sck: u8,
    pub mosi: u8,
    pub miso: u8,
    pub cs: u8,
    pub rst: u8,
    /// DIO1 on SX126x, DIO0 on SX127x. SX127x boards may leave it out; the
    /// firmware then polls the radio over SPI instead.
    pub irq: Option<u8>,
    /// Only SX126x radios have a BUSY pin.
    pub busy: Option<u8>,
}

impl LoraPins {
    /// Every pin the board has, as (name, GPIO number).
    pub fn pins(&self) -> Vec<(&'static str, u8)> {
        let mut pins = vec![
            ("sck", self.sck),
            ("mosi", self.mosi),
            ("miso", self.miso),
            ("cs", self.cs),
            ("rst", self.rst),
        ];
        if let Some(irq) = self.irq {
            pins.push(("irq", irq));
        }
        if let Some(busy) = self.busy {
            pins.push(("busy", busy));
        }
        pins
    }
}

/// The pins of a UART.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UartPins {
    pub rx: u8,
    /// Only for sources that send on the UART (heatmeter); listening ones
    /// (eder) leave it out.
    pub tx: Option<u8>,
}

/// The pins to a CAN transceiver.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanPins {
    pub tx: u8,
    pub rx: u8,
}

/// The battery's voltage divider and the pin that reads it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatteryPins {
    /// The GPIO that reads the divided battery voltage.
    pub adc: u8,
    /// Battery voltage / pin voltage, for example 2.0 for two equal resistors.
    pub divider: f64,
    /// Below this battery voltage in mV, a deep-sleep node stops until the
    /// battery is charged again. Always-on nodes don't use it. Left out, the
    /// node never stops by itself.
    pub stop_below_mv: Option<u32>,
}

/// The whole `nodes.toml` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodesFile {
    /// First bytes that legacy nodes still send. No node may use them.
    pub reserved_node_ids: Vec<u8>,
    /// Node name -> node, sorted by name.
    pub nodes: BTreeMap<String, Node>,
    /// Device key -> HA device, sorted by key. None by default: then each
    /// node is one HA device with all its sources.
    #[serde(default)]
    pub devices: BTreeMap<String, Device>,
}

impl NodesFile {
    /// Looks up one `<node>.<source>` entry of a device, for example
    /// `dev-c6.battery`. Fails if the node doesn't exist or doesn't run that
    /// source.
    pub fn resolve(&self, entry: &str) -> Result<(&Node, Source), String> {
        let Some((node_name, source_name)) = entry.rsplit_once('.') else {
            return Err(format!(
                "`{entry}` isn't `<node>.<source>`, for example `dev-c6.battery`"
            ));
        };
        let Some(node) = self.nodes.get(node_name) else {
            let names: Vec<&str> = self.nodes.keys().map(String::as_str).collect();
            return Err(format!(
                "`{entry}`: there's no node `{node_name}`; the nodes are: {}",
                names.join(", ")
            ));
        };
        let Some(&source) = node.sources.keys().find(|s| s.name() == source_name) else {
            let names: Vec<&str> = node.sources.keys().map(Source::name).collect();
            return Err(format!(
                "`{entry}`: node `{node_name}` doesn't run `{source_name}`; its sources are: {}",
                names.join(", ")
            ));
        };
        Ok((node, source))
    }
}

/// One `[devices.<key>]` entry: an HA device that takes sources out of their
/// nodes' default devices, even across nodes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    /// The device's name in HA.
    pub name: String,
    /// `<node>.<source>` entries, for example `dev-c6.battery`. An empty list
    /// still parses, so that `validate.rs` can say why it's wrong.
    #[serde(default)]
    pub sources: Vec<String>,
}

/// One `[nodes.<name>]` entry.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Name of an entry in `boards.toml`.
    pub board: String,
    /// First byte of every packet this node sends.
    pub node_id: u8,
    pub power: Power,
    /// Seconds between packets when nothing changes.
    pub heartbeat: u32,
    /// Fewest seconds between two packets. At least 1, at most `heartbeat`.
    pub min_interval: u32,
    /// The sources the node runs, from `sources.<name> = { ... }`.
    /// A node needs at least one, but leaving them out still parses, so that
    /// `validate.rs` can say why it's wrong.
    #[serde(default)]
    pub sources: BTreeMap<Source, SourceParams>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Power {
    AlwaysOn,
    DeepSleep,
}

/// One thing a node reads. A name that isn't listed here is an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Ds18b20,
    Battery,
    Eder,
    Pyromat,
    Heatmeter,
}

impl Source {
    /// Every source, in the order `nodes.toml` sorts them.
    pub const ALL: [Source; 5] = [
        Source::Ds18b20,
        Source::Battery,
        Source::Eder,
        Source::Pyromat,
        Source::Heatmeter,
    ];

    /// The source's name in `nodes.toml`.
    pub fn name(&self) -> &'static str {
        match self {
            Source::Ds18b20 => "ds18b20",
            Source::Battery => "battery",
            Source::Eder => "eder",
            Source::Pyromat => "pyromat",
            Source::Heatmeter => "heatmeter",
        }
    }

    /// The kind number of the source's section. `None` while the source isn't
    /// ported yet.
    pub fn kind(&self) -> Option<u8> {
        match self {
            Source::Ds18b20 => Some(<proto::Ds18b20>::KIND),
            Source::Battery => Some(proto::Battery::KIND),
            Source::Eder => Some(proto::Eder::KIND),
            Source::Pyromat => Some(proto::Pyromat::KIND),
            Source::Heatmeter => Some(proto::Heatmeter::KIND),
        }
    }

    /// The fixed fields of the source's section, in wire order, with their
    /// default thresholds.
    pub fn fields(&self) -> &'static [Field] {
        match self {
            Source::Ds18b20 => <proto::Ds18b20>::FIELDS,
            Source::Battery => proto::Battery::FIELDS,
            Source::Eder => proto::Eder::FIELDS,
            Source::Pyromat => proto::Pyromat::FIELDS,
            Source::Heatmeter => proto::Heatmeter::FIELDS,
        }
    }

    /// The repeated group after the fixed fields, if the section has one.
    pub fn group(&self) -> Option<Group> {
        match self {
            Source::Ds18b20 => <proto::Ds18b20>::GROUP,
            Source::Battery => proto::Battery::GROUP,
            Source::Eder => proto::Eder::GROUP,
            Source::Pyromat => proto::Pyromat::GROUP,
            Source::Heatmeter => proto::Heatmeter::GROUP,
        }
    }

    /// Why the source needs an `always-on` node, as the end of "source `x` ...",
    /// or `None` if it works in deep sleep, too.
    pub fn needs_always_on(&self) -> Option<&'static str> {
        match self {
            Source::Ds18b20 | Source::Battery => None,
            // A sleeping node would miss what the device sends.
            Source::Eder | Source::Pyromat => Some("listens for data its device sends on its own"),
            // Deep sleep has no task for it, and the coprocessor can't talk
            // to the meter.
            Source::Heatmeter => {
                Some("polls the meter from the main core, which a deep-sleep node keeps asleep")
            }
        }
    }

    /// Every field that takes a threshold: the fixed fields, then the
    /// group's fields. The same order as the thresholds of
    /// `Section::changed`.
    pub fn threshold_fields(&self) -> Vec<Field> {
        let group = self.group().map_or(&[][..], |group| group.fields);
        self.fields().iter().chain(group).copied().collect()
    }
}

/// The parameters of a source. Every source takes `thresholds`; the others
/// belong to one source each, and `validate.rs` checks which source uses
/// which.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceParams {
    /// Field key -> threshold in wire units, for example `voltage = 2`.
    /// Overrides the field's default threshold from `crates/proto`. Fields left
    /// out keep their default.
    #[serde(default)]
    pub thresholds: BTreeMap<String, u32>,
    /// ds18b20 only, and required there: the most sensors the boot search
    /// keeps per 1-Wire bus. It fixes the longest packet the node can send.
    pub max_per_bus: Option<u8>,
    /// heatmeter only, and required there: seconds between two polls of the
    /// meter while no water flows. With flow, it's the node's `min_interval`.
    pub idle_interval: Option<u32>,
    /// heatmeter only, and required there: the same once no water has flowed
    /// for 2 days.
    pub long_idle_interval: Option<u32>,
}

/// Reads `boards.toml`. Returns board name -> board, sorted by name.
pub fn load_boards() -> Result<BTreeMap<String, Board>, String> {
    let file: BoardsFile = load("boards.toml")?;
    Ok(file.boards)
}

/// Reads `nodes.toml`.
pub fn load_nodes() -> Result<NodesFile, String> {
    load("nodes.toml")
}

/// Reads one TOML file from the repo root and turns it into `T`.
fn load<T: for<'de> Deserialize<'de>>(name: &str) -> Result<T, String> {
    let path = repo_root().join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("in {name}:\n{e}"))
}

/// The repo root is the folder that holds `xtask/`.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask/ is inside the repo")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses one node entry: the lines below a `[nodes.<name>]` header.
    fn node(text: &str) -> Result<Node, toml::de::Error> {
        let common = r#"
            board = "c6-dev"
            node_id = 100
            power = "always-on"
            heartbeat = 60
            min_interval = 10
        "#;
        toml::from_str(&format!("{common}\n{text}"))
    }

    #[test]
    fn missing_sources_still_parse() {
        assert!(node("").unwrap().sources.is_empty());
    }

    #[test]
    fn known_source() {
        let node = node("sources.battery = {}").unwrap();
        assert_eq!(node.sources.keys().collect::<Vec<_>>(), [&Source::Battery]);
    }

    #[test]
    fn unknown_source_is_an_error() {
        let error = node("sources.foo = {}").unwrap_err().to_string();
        assert!(error.contains("unknown variant `foo`"), "{error}");
    }

    #[test]
    fn threshold_override() {
        let node = node("sources.battery = { thresholds = { voltage = 2 } }").unwrap();
        assert_eq!(node.sources[&Source::Battery].thresholds["voltage"], 2);
    }

    #[test]
    fn negative_threshold_is_an_error() {
        let error = node("sources.battery = { thresholds = { voltage = -1 } }")
            .unwrap_err()
            .to_string();
        assert!(error.contains("invalid value"), "{error}");
    }

    #[test]
    fn devices_are_optional() {
        let nodes: NodesFile = toml::from_str("reserved_node_ids = []\nnodes = {}").unwrap();
        assert!(nodes.devices.is_empty());
    }

    #[test]
    fn device() {
        let nodes: NodesFile = toml::from_str(
            r#"
            reserved_node_ids = []
            nodes = {}
            [devices.heating]
            name = "Heating"
            sources = ["dev-c6.battery"]
            "#,
        )
        .unwrap();
        assert_eq!(nodes.devices["heating"].name, "Heating");
        assert_eq!(nodes.devices["heating"].sources, ["dev-c6.battery"]);
    }

    #[test]
    fn threshold_fields_include_the_group() {
        let keys = |source: Source| -> Vec<&str> {
            source
                .threshold_fields()
                .iter()
                .map(|field| field.key)
                .collect()
        };
        assert_eq!(keys(Source::Battery), ["voltage"]);
        // ds18b20 has no fixed fields, only its group's `temp`.
        assert_eq!(keys(Source::Ds18b20), ["temp"]);
        // A bit field takes one threshold for all its flags.
        assert_eq!(keys(Source::Eder)[..2], ["flags", "refill_mode"]);
        assert_eq!(keys(Source::Pyromat).len(), 14);
        assert_eq!(keys(Source::Heatmeter).len(), 8);
    }

    #[test]
    fn max_per_bus() {
        let ds18b20 = node("sources.ds18b20 = { max_per_bus = 3 }").unwrap();
        assert_eq!(ds18b20.sources[&Source::Ds18b20].max_per_bus, Some(3));
        let battery = node("sources.battery = {}").unwrap();
        assert_eq!(battery.sources[&Source::Battery].max_per_bus, None);
    }

    #[test]
    fn idle_intervals() {
        let heatmeter =
            node("sources.heatmeter = { idle_interval = 600, long_idle_interval = 3600 }").unwrap();
        let params = &heatmeter.sources[&Source::Heatmeter];
        assert_eq!(params.idle_interval, Some(600));
        assert_eq!(params.long_idle_interval, Some(3600));
        // Left out, they still parse, so that `validate.rs` can say what's missing.
        let without = node("sources.heatmeter = {}").unwrap();
        assert_eq!(without.sources[&Source::Heatmeter].idle_interval, None);
    }

    #[test]
    fn onewire_pins_are_optional() {
        let lora = "lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }";
        let board = |onewire: &str| -> Board {
            toml::from_str(&format!(
                "chip = \"esp32c6\"\nradio = \"sx127x\"\n{lora}\n{onewire}"
            ))
            .unwrap()
        };
        assert!(board("").onewire.is_empty());
        let names: Vec<(String, u8)> = board("onewire = [3, 4]")
            .pins()
            .into_iter()
            .filter(|(name, _)| name.starts_with("onewire"))
            .collect();
        assert_eq!(
            names,
            [("onewire.0".to_string(), 3), ("onewire.1".to_string(), 4)]
        );
    }

    #[test]
    fn uart_and_can_pins() {
        let lora = "lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }";
        let board: Board = toml::from_str(&format!(
            "chip = \"esp32s3\"\nradio = \"sx127x\"\n{lora}\n\
             uart = {{ rx = 17 }}\ncan = {{ tx = 42, rx = 41 }}"
        ))
        .unwrap();
        let pins: Vec<(String, u8)> = board
            .pins()
            .into_iter()
            .filter(|(name, _)| !name.starts_with("lora"))
            .collect();
        assert_eq!(
            pins,
            [
                ("uart.rx".to_string(), 17),
                ("can.tx".to_string(), 42),
                ("can.rx".to_string(), 41),
            ]
        );
    }

    #[test]
    fn uart_with_tx() {
        let lora = "lora = { sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }";
        let board: Board = toml::from_str(&format!(
            "chip = \"esp32c6\"\nradio = \"sx127x\"\n{lora}\nuart = {{ tx = 6, rx = 7 }}"
        ))
        .unwrap();
        let pins: Vec<(String, u8)> = board
            .pins()
            .into_iter()
            .filter(|(name, _)| !name.starts_with("lora"))
            .collect();
        assert_eq!(
            pins,
            [("uart.rx".to_string(), 7), ("uart.tx".to_string(), 6)]
        );
        // A UART always has its RX pin.
        let error = toml::from_str::<Board>(&format!(
            "chip = \"esp32c6\"\nradio = \"sx127x\"\n{lora}\nuart = {{ tx = 6 }}"
        ))
        .unwrap_err()
        .to_string();
        assert!(error.contains("missing field `rx`"), "{error}");
    }

    #[test]
    fn at_most_one_source_has_a_group() {
        // A group runs to the end of the packet, so a node can run only one
        // source with a group. While only one source has a group, no node
        // can break that. If this fails, add a rule for it to validate.rs.
        let with_group = Source::ALL.iter().filter(|s| s.group().is_some()).count();
        assert_eq!(with_group, 1);
    }

    #[test]
    fn unknown_parameter_is_an_error() {
        let error = node("sources.battery = { foo = 1 }")
            .unwrap_err()
            .to_string();
        assert!(error.contains("unknown field `foo`"), "{error}");
    }
}
