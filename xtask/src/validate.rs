//! Rules that `boards.toml` and `nodes.toml` must follow.
//!
//! Each rule is a small function that returns its problems as messages.
//! An empty list means the rule passed.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::config::{Board, Chip, NodesFile, Power, Radio, Source};
use crate::packet;

/// Runs every rule and prints what they find. Warnings are only printed, errors fail the check.
pub fn run(boards: &BTreeMap<String, Board>, nodes: &NodesFile) -> Result<(), String> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    errors.extend(boards_exist(boards, nodes));
    errors.extend(unique_node_ids(nodes));
    errors.extend(no_reserved_node_ids(nodes));
    errors.extend(has_sources(nodes));
    errors.extend(sources_have_pins(boards, nodes));
    errors.extend(sources_need_always_on(nodes));
    errors.extend(one_source_on_uart1(nodes));
    errors.extend(deep_sleep_needs_ds18b20(nodes));
    errors.extend(no_battery_thresholds_in_deep_sleep(nodes));
    errors.extend(deep_sleep_onewire_on_lp_pins(boards, nodes));
    errors.extend(battery_stop_needs_battery(boards, nodes));
    errors.extend(thresholds_are_fields(nodes));
    errors.extend(max_per_bus_only_on_ds18b20(nodes));
    errors.extend(idle_intervals_only_on_heatmeter(nodes));
    errors.extend(packet_fits(boards, nodes));
    warnings.extend(duty_cycle(boards, nodes));
    errors.extend(intervals_in_order(nodes));
    errors.extend(device_keys_valid(nodes));
    errors.extend(devices_have_sources(nodes));
    errors.extend(device_sources_exist(nodes));
    errors.extend(sources_in_one_device(nodes));
    for (name, board) in boards {
        errors.extend(pins_exist(name, board));
        errors.extend(no_pin_twice(name, board));
        errors.extend(no_flash_pins(name, board));
        errors.extend(busy_matches_radio(name, board));
        errors.extend(irq_on_sx126x(name, board));
        errors.extend(tcxo_matches_radio(name, board));
        errors.extend(battery_on_adc1(name, board));
        errors.extend(divider_at_least_one(name, board));
        errors.extend(battery_stop_in_range(name, board));
        errors.extend(onewire_power_needs_onewire(name, board));
        warnings.extend(strapping_pins(name, board));
    }

    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    for error in &errors {
        eprintln!("error: {error}");
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} error(s) in boards.toml / nodes.toml",
            errors.len()
        ))
    }
}

/// Every node's `board` is an entry in `boards.toml`.
fn boards_exist(boards: &BTreeMap<String, Board>, nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if !boards.contains_key(&node.board) {
            errors.push(format!(
                "node `{name}`: board `{}` isn't in boards.toml",
                node.board
            ));
        }
    }
    errors
}

/// No two nodes share a `node_id`.
fn unique_node_ids(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    // node_id -> name of the node that uses it
    let mut seen: BTreeMap<u8, &str> = BTreeMap::new();
    for (name, node) in &nodes.nodes {
        // `insert` hands back the old entry, if there was one.
        if let Some(other) = seen.insert(node.node_id, name) {
            errors.push(format!(
                "nodes `{other}` and `{name}` both use node_id {}",
                node.node_id
            ));
        }
    }
    errors
}

/// No node uses a `node_id` that a legacy node still sends.
fn no_reserved_node_ids(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        let id = node.node_id;
        if nodes.reserved_node_ids.contains(&id) {
            errors.push(format!(
                "node `{name}`: node_id {id} ({id:#04x}) is in reserved_node_ids"
            ));
        }
    }
    errors
}

/// Every node runs at least one source, because a packet holds at least one section.
fn has_sources(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if node.sources.is_empty() {
            errors.push(format!(
                "node `{name}`: no sources, but a packet needs at least one; \
                 add one like `sources.battery = {{}}`"
            ));
        }
    }
    errors
}

/// Each source of a node finds its pins on the node's board.
fn sources_have_pins(boards: &BTreeMap<String, Board>, nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        // `boards_exist` already reports a missing board.
        let Some(board) = boards.get(&node.board) else {
            continue;
        };
        for source in node.sources.keys() {
            // The pins the source needs, and whether the board has them.
            let (needs, found) = match source {
                Source::Battery => ("`battery` pins", board.battery.is_some()),
                Source::Ds18b20 => ("`onewire` pins", !board.onewire.is_empty()),
                Source::Eder => ("`uart` pins", board.uart.is_some()),
                Source::Pyromat => ("`can` pins", board.can.is_some()),
                // It sends requests to the meter, too.
                Source::Heatmeter => (
                    "`uart` pins with `tx`",
                    board.uart.as_ref().is_some_and(|uart| uart.tx.is_some()),
                ),
            };
            if !found {
                errors.push(format!(
                    "node `{name}`: source `{}` needs {needs}, but board `{}` has none",
                    source.name(),
                    node.board
                ));
            }
        }
    }
    errors
}

/// A node with a listening source (eder, pyromat) or a heatmeter is
/// `always-on`: a sleeping node would miss what a listening source's device
/// sends, and the heatmeter polls from the main core, which deep sleep keeps
/// asleep.
fn sources_need_always_on(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if !matches!(node.power, Power::DeepSleep) {
            continue;
        }
        for source in node.sources.keys() {
            if let Some(reason) = source.needs_always_on() {
                errors.push(format!(
                    "node `{name}`: source `{}` {reason}, so it needs power = \"always-on\"",
                    source.name()
                ));
            }
        }
    }
    errors
}

/// `eder` and `heatmeter` both take the chip's UART1 (UART0 may carry the
/// log), so a node runs only one of them.
fn one_source_on_uart1(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if node.sources.contains_key(&Source::Eder) && node.sources.contains_key(&Source::Heatmeter)
        {
            errors.push(format!(
                "node `{name}`: sources `eder` and `heatmeter` both use the chip's UART1, \
                 so a node can run only one of them"
            ));
        }
    }
    errors
}

/// A `deep-sleep` node runs `ds18b20`: its coprocessor polls the sensors and
/// is what wakes the node.
fn deep_sleep_needs_ds18b20(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if matches!(node.power, Power::DeepSleep) && !node.sources.contains_key(&Source::Ds18b20) {
            errors.push(format!(
                "node `{name}`: power = \"deep-sleep\" needs source `ds18b20`, because its \
                 coprocessor is what wakes the node; add it or use power = \"always-on\""
            ));
        }
    }
    errors
}

/// A `deep-sleep` node sets no battery thresholds: it reads the battery only
/// when it's awake to send, so the battery can't trigger a packet.
fn no_battery_thresholds_in_deep_sleep(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if !matches!(node.power, Power::DeepSleep) {
            continue;
        }
        let Some(battery) = node.sources.get(&Source::Battery) else {
            continue;
        };
        if !battery.thresholds.is_empty() {
            errors.push(format!(
                "node `{name}`: a deep-sleep node reads the battery only when it's awake to send, \
                 so battery thresholds can't trigger a packet; remove them"
            ));
        }
    }
    errors
}

/// On a `deep-sleep` node, the coprocessor polls the DS18B20s, so every 1-Wire
/// pin of its board, and the pin that switches the buses' power, must be one
/// the coprocessor can drive.
fn deep_sleep_onewire_on_lp_pins(
    boards: &BTreeMap<String, Board>,
    nodes: &NodesFile,
) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if !matches!(node.power, Power::DeepSleep) || !node.sources.contains_key(&Source::Ds18b20) {
            continue;
        }
        // `boards_exist` already reports a missing board.
        let Some(board) = boards.get(&node.board) else {
            continue;
        };
        let lp = board.chip.lp_pins();
        for (pin, gpio) in board.pins() {
            if pin.starts_with("onewire") && !lp.contains(&gpio) {
                errors.push(format!(
                    "node `{name}`: {pin} of board `{}` is GPIO {gpio}, but on a \
                     deep-sleep node the coprocessor drives the 1-Wire buses, and on the {:?} \
                     it reaches only GPIO {} to {}",
                    node.board,
                    board.chip,
                    lp.start(),
                    lp.end()
                ));
            }
        }
    }
    errors
}

/// On a board with `battery.stop_below_mv`, a `deep-sleep` node runs the
/// `battery` source: without it, it wouldn't know when to stop.
fn battery_stop_needs_battery(boards: &BTreeMap<String, Board>, nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        let stops = boards
            .get(&node.board)
            .and_then(|board| board.battery.as_ref())
            .is_some_and(|battery| battery.stop_below_mv.is_some());
        if stops
            && matches!(node.power, Power::DeepSleep)
            && !node.sources.contains_key(&Source::Battery)
        {
            errors.push(format!(
                "node `{name}`: board `{}` has battery.stop_below_mv, so the node must read the \
                 battery; add `sources.battery = {{}}`",
                node.board
            ));
        }
    }
    errors
}

/// Every threshold override names a field of its source: a fixed field or a
/// field of its repeated group.
fn thresholds_are_fields(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        for (source, params) in &node.sources {
            let fields = source.threshold_fields();
            let keys: Vec<&str> = fields.iter().map(|field| field.key).collect();
            for key in params.thresholds.keys() {
                if keys.contains(&key.as_str()) {
                    continue;
                }
                let known = if keys.is_empty() {
                    "it has no fields yet".to_string()
                } else {
                    format!("its fields are: {}", keys.join(", "))
                };
                errors.push(format!(
                    "node `{name}`: source `{}` has no field `{key}`; {known}",
                    source.name()
                ));
            }
        }
    }
    errors
}

/// `max_per_bus` is set on every ds18b20 source, at least 1, and on no other
/// source.
fn max_per_bus_only_on_ds18b20(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        for (source, params) in &node.sources {
            match (source, params.max_per_bus) {
                (Source::Ds18b20, None) => errors.push(format!(
                    "node `{name}`: source `ds18b20` needs `max_per_bus`, the most sensors \
                     per 1-Wire bus, for example `sources.ds18b20 = {{ max_per_bus = 3 }}`"
                )),
                (Source::Ds18b20, Some(0)) => errors.push(format!(
                    "node `{name}`: ds18b20 max_per_bus = 0, but it must be at least 1"
                )),
                (Source::Ds18b20, Some(_)) | (_, None) => {}
                (_, Some(_)) => errors.push(format!(
                    "node `{name}`: source `{}` takes no `max_per_bus`; only ds18b20 does",
                    source.name()
                )),
            }
        }
    }
    errors
}

/// `idle_interval` and `long_idle_interval` are set on every heatmeter source,
/// with `min_interval <= idle_interval <= long_idle_interval`, and on no other
/// source.
fn idle_intervals_only_on_heatmeter(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        for (source, params) in &node.sources {
            match (source, params.idle_interval, params.long_idle_interval) {
                (Source::Heatmeter, Some(idle), Some(long_idle)) => {
                    if idle < node.min_interval {
                        errors.push(format!(
                            "node `{name}`: heatmeter idle_interval = {idle} s is shorter than \
                             min_interval = {} s",
                            node.min_interval
                        ));
                    }
                    if long_idle < idle {
                        errors.push(format!(
                            "node `{name}`: heatmeter long_idle_interval = {long_idle} s is \
                             shorter than idle_interval = {idle} s"
                        ));
                    }
                }
                (Source::Heatmeter, _, _) => errors.push(format!(
                    "node `{name}`: source `heatmeter` needs `idle_interval` and \
                     `long_idle_interval`, the seconds between polls without flow, for example \
                     `sources.heatmeter = {{ idle_interval = 600, long_idle_interval = 3600 }}`"
                )),
                (_, None, None) => {}
                (_, _, _) => errors.push(format!(
                    "node `{name}`: source `{}` takes no `idle_interval` or \
                     `long_idle_interval`; only heatmeter does",
                    source.name()
                )),
            }
        }
    }
    errors
}

/// The longest packet the node can send fits into one LoRa packet: packets
/// are never split.
fn packet_fits(boards: &BTreeMap<String, Board>, nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        // `boards_exist` already reports a missing board.
        let Some(board) = boards.get(&node.board) else {
            continue;
        };
        let bytes = packet::worst_case_bytes(node, board);
        if bytes > packet::MAX_BYTES {
            errors.push(format!(
                "node `{name}`: its packet can reach {bytes} bytes, but LoRa carries at most {}; \
                 lower ds18b20's max_per_bus",
                packet::MAX_BYTES
            ));
        }
    }
    errors
}

/// Returns warnings: the longest packet, sent every `min_interval`, stays
/// within the band's 1 % duty cycle. It's only a warning, because a node
/// sends that often only while its values keep changing.
fn duty_cycle(boards: &BTreeMap<String, Board>, nodes: &NodesFile) -> Vec<String> {
    let mut warnings = Vec::new();
    for (name, node) in &nodes.nodes {
        let Some(board) = boards.get(&node.board) else {
            continue;
        };
        let bytes = packet::worst_case_bytes(node, board);
        let percent = packet::duty_cycle_percent(bytes, node.min_interval);
        if percent > 1.0 {
            warnings.push(format!(
                "node `{name}`: a {bytes}-byte packet ({:.1} ms on air) every min_interval = {} s \
                 is {percent:.2} % airtime, above the band's 1 % duty cycle",
                packet::airtime_ms(bytes),
                node.min_interval
            ));
        }
    }
    warnings
}

/// `1 <= min_interval <= heartbeat`. With 0 the node could send in a loop,
/// and the heartbeat sends anyway, whatever `min_interval` says.
fn intervals_in_order(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, node) in &nodes.nodes {
        if node.min_interval == 0 {
            errors.push(format!(
                "node `{name}`: min_interval = 0, but it must be at least 1 s"
            ));
        } else if node.min_interval > node.heartbeat {
            errors.push(format!(
                "node `{name}`: min_interval = {} s is longer than heartbeat = {} s",
                node.min_interval, node.heartbeat
            ));
        }
    }
    errors
}

/// A device key matches `[a-z][a-z0-9_-]*`. It becomes `aio_<key>` in HA
/// topics; starting with a letter, it can't clash with a node's `aio_<node_id>`.
fn device_keys_valid(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for key in nodes.devices.keys() {
        let mut chars = key.chars();
        let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase());
        let rest_ok = chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'));
        if !(first_ok && rest_ok) {
            errors.push(format!(
                "device `{key}`: a key must start with a-z and hold only a-z, 0-9, `_` and `-`"
            ));
        }
    }
    errors
}

/// Every device has at least one source; HA has nothing to show otherwise.
fn devices_have_sources(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (key, device) in &nodes.devices {
        if device.sources.is_empty() {
            errors.push(format!(
                "device `{key}`: no sources; add one like `sources = [\"dev-c6.battery\"]`"
            ));
        }
    }
    errors
}

/// Every `<node>.<source>` entry names an existing node that runs that source.
fn device_sources_exist(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    for (key, device) in &nodes.devices {
        for entry in &device.sources {
            if let Err(e) = nodes.resolve(entry) {
                errors.push(format!("device `{key}`: {e}"));
            }
        }
    }
    errors
}

/// No source is in two devices, or twice in one: each HA sensor belongs to
/// exactly one device.
fn sources_in_one_device(nodes: &NodesFile) -> Vec<String> {
    let mut errors = Vec::new();
    // entry -> key of the device that lists it
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for (key, device) in &nodes.devices {
        for entry in &device.sources {
            match seen.insert(entry, key) {
                Some(other) if other == key => {
                    errors.push(format!("device `{key}`: lists `{entry}` twice"));
                }
                Some(other) => {
                    errors.push(format!("`{entry}` is in devices `{other}` and `{key}`"));
                }
                None => {}
            }
        }
    }
    errors
}

/// Every pin exists on the board's chip.
fn pins_exist(name: &str, board: &Board) -> Vec<String> {
    let mut errors = Vec::new();
    for (pin, gpio) in board.pins() {
        if !board.chip.has_gpio(gpio) {
            errors.push(format!(
                "board `{name}`: {pin} is GPIO {gpio}, which the {:?} doesn't have",
                board.chip
            ));
        }
    }
    errors
}

/// No GPIO is used by two pins of the same board.
fn no_pin_twice(name: &str, board: &Board) -> Vec<String> {
    let mut errors = Vec::new();
    // GPIO -> name of the pin that uses it
    let mut seen: BTreeMap<u8, String> = BTreeMap::new();
    for (pin, gpio) in board.pins() {
        if let Some(other) = seen.insert(gpio, pin.clone()) {
            errors.push(format!(
                "board `{name}`: {other} and {pin} both use GPIO {gpio}"
            ));
        }
    }
    errors
}

/// No pin is wired to the chip's SPI flash.
fn no_flash_pins(name: &str, board: &Board) -> Vec<String> {
    let mut errors = Vec::new();
    for (pin, gpio) in board.pins() {
        if board.chip.is_flash_pin(gpio) {
            errors.push(format!(
                "board `{name}`: {pin} is GPIO {gpio}, which the flash uses"
            ));
        }
    }
    errors
}

/// Returns warnings, not errors: strapping pins work, but whatever is wired to them
/// must not pull them to the wrong level at reset.
fn strapping_pins(name: &str, board: &Board) -> Vec<String> {
    let mut warnings = Vec::new();
    for (pin, gpio) in board.pins() {
        if board.chip.is_strapping_pin(gpio) {
            warnings.push(format!(
                "board `{name}`: {pin} is GPIO {gpio}, a strapping pin; \
                 make sure the hardware leaves it at the right level during reset"
            ));
        }
    }
    warnings
}

/// SX126x radios have a BUSY pin, SX127x radios don't.
fn busy_matches_radio(name: &str, board: &Board) -> Vec<String> {
    match (&board.radio, board.lora.busy) {
        (Radio::Sx126x, None) => vec![format!("board `{name}`: sx126x radios need lora.busy")],
        (Radio::Sx127x, Some(_)) => vec![format!(
            "board `{name}`: sx127x radios have no BUSY pin, remove lora.busy"
        )],
        _ => Vec::new(),
    }
}

/// SX126x boards must wire the IRQ pin. SX127x boards may leave it out,
/// because the firmware can poll an SX127x radio over SPI instead.
fn irq_on_sx126x(name: &str, board: &Board) -> Vec<String> {
    match (&board.radio, board.lora.irq) {
        (Radio::Sx126x, None) => vec![format!(
            "board `{name}`: sx126x radios need lora.irq (DIO1)"
        )],
        _ => Vec::new(),
    }
}

/// The TCXO voltages in mV that lora-phy can set on an SX126x.
const TCXO_MV: [u16; 8] = [1600, 1700, 1800, 2200, 2400, 2700, 3000, 3300];

/// `tcxo_mv` is only for SX126x radios, and only with a voltage lora-phy can set.
fn tcxo_matches_radio(name: &str, board: &Board) -> Vec<String> {
    match (&board.radio, board.tcxo_mv) {
        (Radio::Sx127x, Some(_)) => vec![format!(
            "board `{name}`: tcxo_mv is only for sx126x radios, remove it"
        )],
        (Radio::Sx126x, Some(mv)) if !TCXO_MV.contains(&mv) => vec![format!(
            "board `{name}`: tcxo_mv = {mv} isn't supported, use one of {TCXO_MV:?}"
        )],
        _ => Vec::new(),
    }
}

/// The battery is read through ADC1: the C6 has no other ADC, so the battery
/// driver only supports ADC1.
fn battery_on_adc1(name: &str, board: &Board) -> Vec<String> {
    let adc1 = board.chip.adc1_pins();
    match &board.battery {
        Some(battery) if !adc1.contains(&battery.adc) => vec![format!(
            "board `{name}`: battery.adc is GPIO {}, which isn't on ADC1; \
             the {:?} has ADC1 on GPIO {} to {}",
            battery.adc,
            board.chip,
            adc1.start(),
            adc1.end()
        )],
        _ => Vec::new(),
    }
}

/// A voltage divider only makes the voltage smaller, so battery voltage / pin
/// voltage is at least 1.
fn divider_at_least_one(name: &str, board: &Board) -> Vec<String> {
    match &board.battery {
        Some(battery) if battery.divider < 1.0 => vec![format!(
            "board `{name}`: battery.divider = {} is below 1; it's battery voltage / pin voltage, \
             for example 2.0 for two equal resistors",
            battery.divider
        )],
        _ => Vec::new(),
    }
}

/// `battery.stop_below_mv` is in the range of a Li-ion cell, in mV. Higher,
/// and the node might not start with a charged cell.
fn battery_stop_in_range(name: &str, board: &Board) -> Vec<String> {
    match board.battery.as_ref().and_then(|b| b.stop_below_mv) {
        Some(mv) if !(2500..=3800).contains(&mv) => vec![format!(
            "board `{name}`: battery.stop_below_mv = {mv} isn't between 2500 and 3800 mV"
        )],
        _ => Vec::new(),
    }
}

/// `onewire_power` switches the 1-Wire buses' power, so the board has buses.
fn onewire_power_needs_onewire(name: &str, board: &Board) -> Vec<String> {
    if board.onewire_power.is_some() && board.onewire.is_empty() {
        vec![format!(
            "board `{name}`: onewire_power switches the power of the 1-Wire buses, \
             but the board has no `onewire` pins"
        )]
    } else {
        Vec::new()
    }
}

impl Chip {
    /// Does the chip have this GPIO?
    fn has_gpio(&self, gpio: u8) -> bool {
        match self {
            Chip::Esp32c6 => gpio <= 30,
            Chip::Esp32s3 => gpio <= 21 || (26..=48).contains(&gpio),
        }
    }

    /// Is this GPIO wired to the SPI flash?
    ///
    /// S3 modules with octal PSRAM also lose GPIO 33–37. That isn't checked,
    /// because the feather-s3 and t3s3 use those pins for LoRa.
    fn is_flash_pin(&self, gpio: u8) -> bool {
        match self {
            Chip::Esp32c6 => (24..=30).contains(&gpio),
            Chip::Esp32s3 => (26..=32).contains(&gpio),
        }
    }

    /// Does the chip read this GPIO at reset, to pick how it boots?
    fn is_strapping_pin(&self, gpio: u8) -> bool {
        match self {
            Chip::Esp32c6 => matches!(gpio, 4 | 5 | 8 | 9 | 15),
            Chip::Esp32s3 => matches!(gpio, 0 | 3 | 45 | 46),
        }
    }

    /// The GPIOs that ADC1 can read.
    fn adc1_pins(&self) -> RangeInclusive<u8> {
        match self {
            Chip::Esp32c6 => 0..=6,
            Chip::Esp32s3 => 1..=10,
        }
    }

    /// The GPIOs that the coprocessor can drive: the C6 LP core's LP GPIOs,
    /// the S3 ULP's RTC GPIOs.
    fn lp_pins(&self) -> RangeInclusive<u8> {
        match self {
            Chip::Esp32c6 => 0..=7,
            // S3 only; delete this arm together with S3 support.
            Chip::Esp32s3 => 0..=21,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses one board entry: the lines below a `[boards.<name>]` header.
    fn board(text: &str) -> Board {
        toml::from_str(text).unwrap()
    }

    /// Parses a whole `nodes.toml`.
    fn nodes(text: &str) -> NodesFile {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn node_board_must_exist() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [c6-dev]
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20, busy = 21 }
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10 }
            nodes.bad = { board = "nope", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10 }
            "#,
        );
        assert_eq!(
            boards_exist(&boards, &nodes),
            ["node `bad`: board `nope` isn't in boards.toml"]
        );
    }

    #[test]
    fn node_ids_must_be_unique() {
        let good = nodes(
            r#"
            reserved_node_ids = []
            nodes.a = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10 }
            nodes.b = { board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10 }
            "#,
        );
        assert!(unique_node_ids(&good).is_empty());

        let bad = nodes(
            r#"
            reserved_node_ids = []
            nodes.a = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10 }
            nodes.b = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10 }
            "#,
        );
        assert_eq!(
            unique_node_ids(&bad),
            ["nodes `a` and `b` both use node_id 100"]
        );
    }

    #[test]
    fn node_id_must_not_be_reserved() {
        let nodes = nodes(
            r#"
            reserved_node_ids = [0x00, 0x7C]
            nodes.good = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10 }
            nodes.bad = { board = "c6-dev", node_id = 0x7C, power = "always-on", heartbeat = 60, min_interval = 10 }
            "#,
        );
        assert_eq!(
            no_reserved_node_ids(&nodes),
            ["node `bad`: node_id 124 (0x7c) is in reserved_node_ids"]
        );
    }

    #[test]
    fn node_needs_a_source() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {} }
            nodes.bad = { board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10 }
            "#,
        );
        assert_eq!(
            has_sources(&nodes),
            ["node `bad`: no sources, but a packet needs at least one; \
                 add one like `sources.battery = {}`"]
        );
    }

    #[test]
    fn sources_need_their_pins() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [with-battery]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 16, mosi = 17, miso = 18, cs = 19, rst = 20 }
            battery = { adc = 2, divider = 2.0 }

            [without-battery]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 16, mosi = 17, miso = 18, cs = 19, rst = 20 }
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "with-battery", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {} }
            nodes.bad = { board = "without-battery", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {} }
            "#,
        );
        assert_eq!(
            sources_have_pins(&boards, &nodes),
            [
                "node `bad`: source `battery` needs `battery` pins, but board `without-battery` has none"
            ]
        );
    }

    #[test]
    fn thresholds_must_name_a_field() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = { thresholds = { voltage = 2 } } }
            nodes.bad = { board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = { thresholds = { foo = 1 } } }
            nodes.eder = { board = "c6-dev", node_id = 102, power = "always-on", heartbeat = 60, min_interval = 10, sources.eder = { thresholds = { pressure = 5, error = 0 } } }
            nodes.group = { board = "c6-dev", node_id = 103, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { thresholds = { temp = 2 } } }
            nodes.group-key = { board = "c6-dev", node_id = 104, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { thresholds = { sensor_id = 2 } } }
            "#,
        );
        // A group's fields take thresholds, its key doesn't. A bit field
        // takes one for all its flags, so a flag takes none.
        let errors = thresholds_are_fields(&nodes);
        assert_eq!(
            errors[..2],
            [
                "node `bad`: source `battery` has no field `foo`; its fields are: voltage",
                "node `eder`: source `eder` has no field `error`; its fields are: flags, \
                 refill_mode, degassing_status, level, refill_start, refill_stop, pressure, \
                 pressure_target_min, pressure_target_max, pump1_speed, temperature, \
                 pressure_bottom, pressure_top, pcb_temperature, refill_rest, pump1_seconds, \
                 refill_total, degassing_seconds",
            ]
        );
        assert_eq!(
            errors[2..],
            ["node `group-key`: source `ds18b20` has no field `sensor_id`; its fields are: temp"]
        );
    }

    #[test]
    fn heatmeter_needs_uart_with_tx() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [with-tx]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }
            uart = { tx = 6, rx = 7 }

            [rx-only]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }
            uart = { rx = 7 }

            [without]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "with-tx", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.heatmeter = {} }
            nodes.listens = { board = "rx-only", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.heatmeter = {} }
            nodes.none = { board = "without", node_id = 102, power = "always-on", heartbeat = 60, min_interval = 10, sources.heatmeter = {} }
            "#,
        );
        assert_eq!(
            sources_have_pins(&boards, &nodes),
            [
                "node `listens`: source `heatmeter` needs `uart` pins with `tx`, \
                 but board `rx-only` has none",
                "node `none`: source `heatmeter` needs `uart` pins with `tx`, \
                 but board `without` has none",
            ]
        );
    }

    #[test]
    fn eder_needs_uart_and_pyromat_can_pins() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [with-both]
            chip = "esp32s3"
            radio = "sx127x"
            lora = { sck = 36, mosi = 35, miso = 37, cs = 5, rst = 6 }
            uart = { rx = 17 }
            can = { tx = 42, rx = 41 }

            [without]
            chip = "esp32s3"
            radio = "sx127x"
            lora = { sck = 36, mosi = 35, miso = 37, cs = 5, rst = 6 }
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "with-both", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.eder = {}, sources.pyromat = {} }
            nodes.bad = { board = "without", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.eder = {}, sources.pyromat = {} }
            "#,
        );
        assert_eq!(
            sources_have_pins(&boards, &nodes),
            [
                "node `bad`: source `eder` needs `uart` pins, but board `without` has none",
                "node `bad`: source `pyromat` needs `can` pins, but board `without` has none",
            ]
        );
    }

    #[test]
    fn listening_sources_and_heatmeter_need_always_on() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.awake = { board = "b", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.eder = {}, sources.pyromat = {} }
            nodes.sleepy = { board = "b", node_id = 101, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = {}, sources.eder = {}, sources.pyromat = {}, sources.heatmeter = {} }
            nodes.polls = { board = "b", node_id = 102, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = {}, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.meter = { board = "b", node_id = 103, power = "always-on", heartbeat = 60, min_interval = 10, sources.heatmeter = {} }
            "#,
        );
        assert_eq!(
            sources_need_always_on(&nodes),
            [
                "node `sleepy`: source `eder` listens for data its device sends on its own, \
                 so it needs power = \"always-on\"",
                "node `sleepy`: source `pyromat` listens for data its device sends on its own, \
                 so it needs power = \"always-on\"",
                "node `sleepy`: source `heatmeter` polls the meter from the main core, \
                 which a deep-sleep node keeps asleep, so it needs power = \"always-on\"",
            ]
        );
    }

    #[test]
    fn eder_and_heatmeter_not_on_one_node() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.both = { board = "b", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.eder = {}, sources.heatmeter = {} }
            nodes.eder = { board = "b", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.eder = {}, sources.pyromat = {} }
            nodes.meter = { board = "b", node_id = 102, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {}, sources.heatmeter = {} }
            "#,
        );
        assert_eq!(
            one_source_on_uart1(&nodes),
            [
                "node `both`: sources `eder` and `heatmeter` both use the chip's UART1, \
              so a node can run only one of them"
            ]
        );
    }

    #[test]
    fn deep_sleep_node_needs_ds18b20() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.awake = { board = "b", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {} }
            nodes.sleepy = { board = "b", node_id = 101, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = {} }
            nodes.polls = { board = "b", node_id = 102, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = {}, sources.ds18b20 = { max_per_bus = 3 } }
            "#,
        );
        assert_eq!(
            deep_sleep_needs_ds18b20(&nodes),
            [
                "node `sleepy`: power = \"deep-sleep\" needs source `ds18b20`, because its \
                 coprocessor is what wakes the node; add it or use power = \"always-on\""
            ]
        );
    }

    #[test]
    fn deep_sleep_node_takes_no_battery_thresholds() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.awake = { board = "b", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = { thresholds = { voltage = 2 } } }
            nodes.sleepy = { board = "b", node_id = 101, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = { thresholds = { voltage = 2 } }, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.plain = { board = "b", node_id = 102, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = {}, sources.ds18b20 = { max_per_bus = 3, thresholds = { temp = 2 } } }
            "#,
        );
        // Thresholds of ds18b20 still count: the coprocessor applies them.
        assert_eq!(
            no_battery_thresholds_in_deep_sleep(&nodes),
            [
                "node `sleepy`: a deep-sleep node reads the battery only when it's awake to send, \
                 so battery thresholds can't trigger a packet; remove them"
            ]
        );
    }

    #[test]
    fn deep_sleep_onewire_pins_must_be_lp_pins() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [c6]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 16, mosi = 17, miso = 18, cs = 19, rst = 20 }
            onewire = [0, 7, 8]
            onewire_power = 9

            [s3]
            chip = "esp32s3"
            radio = "sx127x"
            lora = { sck = 36, mosi = 35, miso = 37, cs = 5, rst = 6 }
            onewire = [21, 38]
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.awake = { board = "c6", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.c6-sleep = { board = "c6", node_id = 101, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.s3-sleep = { board = "s3", node_id = 102, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            "#,
        );
        // GPIO 0, 7 (C6) and 21 (S3) are the edges of the ranges, so they pass.
        assert_eq!(
            deep_sleep_onewire_on_lp_pins(&boards, &nodes),
            [
                "node `c6-sleep`: onewire.2 of board `c6` is GPIO 8, but on a deep-sleep node \
                 the coprocessor drives the 1-Wire buses, and on the Esp32c6 it reaches only \
                 GPIO 0 to 7",
                "node `c6-sleep`: onewire_power of board `c6` is GPIO 9, but on a deep-sleep node \
                 the coprocessor drives the 1-Wire buses, and on the Esp32c6 it reaches only \
                 GPIO 0 to 7",
                "node `s3-sleep`: onewire.1 of board `s3` is GPIO 38, but on a deep-sleep node \
                 the coprocessor drives the 1-Wire buses, and on the Esp32s3 it reaches only \
                 GPIO 0 to 21",
            ]
        );
    }

    #[test]
    fn battery_stop_out_of_range() {
        let with = |stop: &str| {
            board(&format!(
                r#"
                chip = "esp32c6"
                radio = "sx127x"
                lora = {{ sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }}
                battery = {{ adc = 0, divider = 2.0{stop} }}
                "#
            ))
        };
        for good in ["", ", stop_below_mv = 2500", ", stop_below_mv = 3800"] {
            assert!(battery_stop_in_range("test", &with(good)).is_empty());
        }
        assert_eq!(
            battery_stop_in_range("test", &with(", stop_below_mv = 32")),
            ["board `test`: battery.stop_below_mv = 32 isn't between 2500 and 3800 mV"]
        );
        assert_eq!(
            battery_stop_in_range("test", &with(", stop_below_mv = 3801")).len(),
            1
        );
    }

    #[test]
    fn battery_stop_without_battery_source() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [stops]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }
            battery = { adc = 0, divider = 2.0, stop_below_mv = 3200 }
            onewire = [2]
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.awake = { board = "stops", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.good = { board = "stops", node_id = 101, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.battery = {}, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.bad = { board = "stops", node_id = 102, power = "deep-sleep", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            "#,
        );
        assert_eq!(
            battery_stop_needs_battery(&boards, &nodes),
            [
                "node `bad`: board `stops` has battery.stop_below_mv, so the node must read the \
                 battery; add `sources.battery = {}`"
            ]
        );
    }

    #[test]
    fn onewire_power_without_buses() {
        let with = |onewire: &str| {
            board(&format!(
                r#"
                chip = "esp32c6"
                radio = "sx127x"
                lora = {{ sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }}
                {onewire}
                "#
            ))
        };
        let good = with("onewire = [2]\nonewire_power = 1");
        assert!(onewire_power_needs_onewire("test", &good).is_empty());
        let bad = with("onewire_power = 1");
        assert_eq!(
            onewire_power_needs_onewire("test", &bad),
            [
                "board `test`: onewire_power switches the power of the 1-Wire buses, \
                 but the board has no `onewire` pins"
            ]
        );
        // The pin rules see it, too.
        let twice = with("onewire = [1]\nonewire_power = 1");
        assert_eq!(
            no_pin_twice("test", &twice),
            ["board `test`: onewire.0 and onewire_power both use GPIO 1"]
        );
    }

    #[test]
    fn ds18b20_needs_onewire_pins() {
        let boards: BTreeMap<String, Board> = toml::from_str(
            r#"
            [with-onewire]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 16, mosi = 17, miso = 18, cs = 19, rst = 20 }
            onewire = [3]

            [without-onewire]
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 16, mosi = 17, miso = 18, cs = 19, rst = 20 }
            "#,
        )
        .unwrap();
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "with-onewire", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            nodes.bad = { board = "without-onewire", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 3 } }
            "#,
        );
        assert_eq!(
            sources_have_pins(&boards, &nodes),
            [
                "node `bad`: source `ds18b20` needs `onewire` pins, but board `without-onewire` has none"
            ]
        );
    }

    #[test]
    fn max_per_bus_on_ds18b20_only() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 1 }, sources.battery = {} }
            nodes.missing = { board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = {} }
            nodes.zero = { board = "c6-dev", node_id = 102, power = "always-on", heartbeat = 60, min_interval = 10, sources.ds18b20 = { max_per_bus = 0 } }
            nodes.wrong = { board = "c6-dev", node_id = 103, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = { max_per_bus = 3 } }
            "#,
        );
        assert_eq!(
            max_per_bus_only_on_ds18b20(&nodes),
            [
                "node `missing`: source `ds18b20` needs `max_per_bus`, the most sensors \
                 per 1-Wire bus, for example `sources.ds18b20 = { max_per_bus = 3 }`",
                "node `wrong`: source `battery` takes no `max_per_bus`; only ds18b20 does",
                "node `zero`: ds18b20 max_per_bus = 0, but it must be at least 1",
            ]
        );
    }

    #[test]
    fn idle_intervals_on_heatmeter_only() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.good = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 300, min_interval = 120, sources.heatmeter = { idle_interval = 600, long_idle_interval = 3600 }, sources.battery = {} }
            nodes.equal = { board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 300, min_interval = 120, sources.heatmeter = { idle_interval = 120, long_idle_interval = 120 } }
            nodes.none = { board = "c6-dev", node_id = 102, power = "always-on", heartbeat = 300, min_interval = 120, sources.heatmeter = {} }
            nodes.one = { board = "c6-dev", node_id = 103, power = "always-on", heartbeat = 300, min_interval = 120, sources.heatmeter = { idle_interval = 600 } }
            nodes.short-idle = { board = "c6-dev", node_id = 104, power = "always-on", heartbeat = 300, min_interval = 120, sources.heatmeter = { idle_interval = 119, long_idle_interval = 3600 } }
            nodes.short-long = { board = "c6-dev", node_id = 105, power = "always-on", heartbeat = 300, min_interval = 120, sources.heatmeter = { idle_interval = 600, long_idle_interval = 599 } }
            nodes.wrong = { board = "c6-dev", node_id = 106, power = "always-on", heartbeat = 300, min_interval = 120, sources.battery = { long_idle_interval = 3600 } }
            "#,
        );
        let missing = |name: &str| {
            format!(
                "node `{name}`: source `heatmeter` needs `idle_interval` and \
                 `long_idle_interval`, the seconds between polls without flow, for example \
                 `sources.heatmeter = {{ idle_interval = 600, long_idle_interval = 3600 }}`"
            )
        };
        assert_eq!(
            idle_intervals_only_on_heatmeter(&nodes),
            [
                missing("none"),
                missing("one"),
                "node `short-idle`: heatmeter idle_interval = 119 s is shorter than \
                 min_interval = 120 s"
                    .to_string(),
                "node `short-long`: heatmeter long_idle_interval = 599 s is shorter than \
                 idle_interval = 600 s"
                    .to_string(),
                "node `wrong`: source `battery` takes no `idle_interval` or \
                 `long_idle_interval`; only heatmeter does"
                    .to_string(),
            ]
        );
    }

    /// A board `b` with `buses` 1-Wire buses and a battery, and one node `n`
    /// on it with battery, ds18b20 and these values.
    fn sized(
        buses: usize,
        max_per_bus: u8,
        min_interval: u32,
    ) -> (BTreeMap<String, Board>, NodesFile) {
        let onewire: Vec<String> = (0..buses).map(|bus| bus.to_string()).collect();
        let boards = toml::from_str(&format!(
            r#"
            [b]
            chip = "esp32c6"
            radio = "sx127x"
            lora = {{ sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }}
            battery = {{ adc = 7, divider = 2.0 }}
            onewire = [{}]
            "#,
            onewire.join(", ")
        ))
        .unwrap();
        let nodes = nodes(&format!(
            r#"
            reserved_node_ids = []
            nodes.n = {{ board = "b", node_id = 100, power = "always-on", heartbeat = 600, min_interval = {min_interval}, sources.battery = {{}}, sources.ds18b20 = {{ max_per_bus = {max_per_bus} }} }}
            "#
        ));
        (boards, nodes)
    }

    #[test]
    fn packet_must_fit() {
        // 1 + 2 (battery) + 1 + 4 × 15 × 4 = 244 bytes.
        let (boards, nodes) = sized(4, 15, 60);
        assert!(packet_fits(&boards, &nodes).is_empty());
        // 1 + 2 + 1 + 4 × 16 × 4 = 260 bytes.
        let (boards, nodes) = sized(4, 16, 60);
        assert_eq!(
            packet_fits(&boards, &nodes),
            [
                "node `n`: its packet can reach 260 bytes, but LoRa carries at most 255; \
                 lower ds18b20's max_per_bus"
            ]
        );
    }

    #[test]
    fn duty_cycle_above_1_percent_is_a_warning() {
        // 1 + 2 + 1 + 4 × 3 × 4 = 52 bytes take 102.7 ms: 0.93 % every 11 s.
        let (boards, nodes) = sized(4, 3, 11);
        assert!(duty_cycle(&boards, &nodes).is_empty());
        // 1.03 % every 10 s.
        let (boards, nodes) = sized(4, 3, 10);
        assert_eq!(
            duty_cycle(&boards, &nodes),
            [
                "node `n`: a 52-byte packet (102.7 ms on air) every min_interval = 10 s \
                 is 1.03 % airtime, above the band's 1 % duty cycle"
            ]
        );
    }

    #[test]
    fn min_interval_between_1_and_heartbeat() {
        let nodes = nodes(
            r#"
            reserved_node_ids = []
            nodes.one = { board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 1 }
            nodes.equal = { board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 60 }
            nodes.zero = { board = "c6-dev", node_id = 102, power = "always-on", heartbeat = 60, min_interval = 0 }
            nodes.longer = { board = "c6-dev", node_id = 103, power = "always-on", heartbeat = 60, min_interval = 61 }
            nodes.no-heartbeat = { board = "c6-dev", node_id = 104, power = "always-on", heartbeat = 0, min_interval = 1 }
            "#,
        );
        assert_eq!(
            intervals_in_order(&nodes),
            [
                "node `longer`: min_interval = 61 s is longer than heartbeat = 60 s",
                "node `no-heartbeat`: min_interval = 1 s is longer than heartbeat = 0 s",
                "node `zero`: min_interval = 0, but it must be at least 1 s",
            ]
        );
    }

    /// A `nodes.toml` with nodes `a` (battery) and `b` (battery, eder), and
    /// the given `[devices.*]` lines.
    fn with_devices(devices: &str) -> NodesFile {
        nodes(&format!(
            r#"
            reserved_node_ids = []
            nodes.a = {{ board = "c6-dev", node_id = 100, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {{}} }}
            nodes.b = {{ board = "c6-dev", node_id = 101, power = "always-on", heartbeat = 60, min_interval = 10, sources.battery = {{}}, sources.eder = {{}} }}
            {devices}
            "#
        ))
    }

    #[test]
    fn device_key_starts_with_a_letter() {
        let nodes = with_devices(
            r#"
            devices.heating_2-b = { name = "Good", sources = ["a.battery"] }
            devices.2nd = { name = "Digit first", sources = ["b.battery"] }
            devices.Heating = { name = "Upper case", sources = ["b.eder"] }
            devices."a.b" = { name = "Dot", sources = [] }
            "#,
        );
        assert_eq!(
            device_keys_valid(&nodes),
            [
                "device `2nd`: a key must start with a-z and hold only a-z, 0-9, `_` and `-`",
                "device `Heating`: a key must start with a-z and hold only a-z, 0-9, `_` and `-`",
                "device `a.b`: a key must start with a-z and hold only a-z, 0-9, `_` and `-`",
            ]
        );
    }

    #[test]
    fn device_needs_a_source() {
        let nodes = with_devices(
            r#"
            devices.good = { name = "Good", sources = ["a.battery"] }
            devices.empty = { name = "Empty", sources = [] }
            devices.missing = { name = "Missing" }
            "#,
        );
        assert_eq!(
            devices_have_sources(&nodes),
            [
                "device `empty`: no sources; add one like `sources = [\"dev-c6.battery\"]`",
                "device `missing`: no sources; add one like `sources = [\"dev-c6.battery\"]`",
            ]
        );
    }

    #[test]
    fn device_sources_must_exist() {
        let nodes = with_devices(
            r#"
            devices.good = { name = "Good", sources = ["a.battery", "b.eder"] }
            devices.bad = { name = "Bad", sources = ["a.eder", "c.battery", "a", "a.foo"] }
            "#,
        );
        assert_eq!(
            device_sources_exist(&nodes),
            [
                "device `bad`: `a.eder`: node `a` doesn't run `eder`; its sources are: battery",
                "device `bad`: `c.battery`: there's no node `c`; the nodes are: a, b",
                "device `bad`: `a` isn't `<node>.<source>`, for example `dev-c6.battery`",
                "device `bad`: `a.foo`: node `a` doesn't run `foo`; its sources are: battery",
            ]
        );
    }

    #[test]
    fn source_in_one_device_only() {
        let good = with_devices(
            r#"
            devices.one = { name = "One", sources = ["a.battery", "b.battery"] }
            devices.two = { name = "Two", sources = ["b.eder"] }
            "#,
        );
        assert!(sources_in_one_device(&good).is_empty());

        let bad = with_devices(
            r#"
            devices.one = { name = "One", sources = ["a.battery", "b.eder", "a.battery"] }
            devices.two = { name = "Two", sources = ["b.eder"] }
            "#,
        );
        assert_eq!(
            sources_in_one_device(&bad),
            [
                "device `one`: lists `a.battery` twice",
                "`b.eder` is in devices `one` and `two`",
            ]
        );
    }

    #[test]
    fn pins_must_exist_on_the_chip() {
        // GPIO 33 and 34 exist on the S3.
        let good = board(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            lora = { sck = 5, mosi = 6, miso = 3, cs = 7, rst = 8, irq = 33, busy = 34 }
            "#,
        );
        assert!(pins_exist("test", &good).is_empty());

        // The S3 has no GPIO 22.
        let bad_s3 = board(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            lora = { sck = 22, mosi = 6, miso = 3, cs = 7, rst = 8, irq = 33, busy = 34 }
            "#,
        );
        assert_eq!(
            pins_exist("test", &bad_s3),
            ["board `test`: lora.sck is GPIO 22, which the Esp32s3 doesn't have"]
        );

        // The C6 stops at GPIO 30.
        let bad_c6 = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 31, busy = 21 }
            "#,
        );
        assert_eq!(
            pins_exist("test", &bad_c6),
            ["board `test`: lora.irq is GPIO 31, which the Esp32c6 doesn't have"]
        );
    }

    #[test]
    fn no_gpio_used_twice() {
        let good = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20, busy = 21 }
            "#,
        );
        assert!(no_pin_twice("test", &good).is_empty());

        let bad = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 6, miso = 2, cs = 18, rst = 19, irq = 20, busy = 21 }
            "#,
        );
        assert_eq!(
            no_pin_twice("test", &bad),
            ["board `test`: lora.sck and lora.mosi both use GPIO 6"]
        );
    }

    #[test]
    fn no_flash_pin() {
        let c6 = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 24, rst = 19, irq = 20, busy = 21 }
            "#,
        );
        assert_eq!(
            no_flash_pins("test", &c6),
            ["board `test`: lora.cs is GPIO 24, which the flash uses"]
        );

        let s3 = board(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            lora = { sck = 5, mosi = 6, miso = 3, cs = 7, rst = 32, irq = 33, busy = 34 }
            "#,
        );
        assert_eq!(
            no_flash_pins("test", &s3),
            ["board `test`: lora.rst is GPIO 32, which the flash uses"]
        );
    }

    #[test]
    fn strapping_pin_is_a_warning() {
        let good = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20, busy = 21 }
            "#,
        );
        assert!(strapping_pins("test", &good).is_empty());

        let bad = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 8, cs = 18, rst = 19, irq = 20, busy = 21 }
            "#,
        );
        assert_eq!(strapping_pins("test", &bad).len(), 1);
        assert!(strapping_pins("test", &bad)[0].contains("lora.miso is GPIO 8"));
    }

    #[test]
    fn busy_only_on_sx126x() {
        let sx126x_without_busy = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20 }
            "#,
        );
        assert_eq!(
            busy_matches_radio("test", &sx126x_without_busy),
            ["board `test`: sx126x radios need lora.busy"]
        );

        let sx127x_with_busy = board(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20, busy = 21 }
            "#,
        );
        assert_eq!(
            busy_matches_radio("test", &sx127x_with_busy),
            ["board `test`: sx127x radios have no BUSY pin, remove lora.busy"]
        );

        let sx127x_without_busy = board(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, irq = 20 }
            "#,
        );
        assert!(busy_matches_radio("test", &sx127x_without_busy).is_empty());
    }

    #[test]
    fn irq_required_only_on_sx126x() {
        let sx126x_without_irq = board(
            r#"
            chip = "esp32c6"
            radio = "sx126x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19, busy = 21 }
            "#,
        );
        assert_eq!(
            irq_on_sx126x("test", &sx126x_without_irq),
            ["board `test`: sx126x radios need lora.irq (DIO1)"]
        );

        let sx127x_without_irq = board(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }
            "#,
        );
        assert!(irq_on_sx126x("test", &sx127x_without_irq).is_empty());
        // The firmware learns that the pin is missing because it isn't exported.
        assert!(
            !sx127x_without_irq
                .pins()
                .iter()
                .any(|(pin, _)| pin == "lora.irq")
        );
    }

    #[test]
    fn tcxo_only_on_sx126x() {
        let sx126x = board(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            tcxo_mv = 1800
            lora = { sck = 5, mosi = 6, miso = 3, cs = 7, rst = 8, irq = 33, busy = 34 }
            "#,
        );
        assert!(tcxo_matches_radio("test", &sx126x).is_empty());

        // Boards without a TCXO leave it out.
        let sx126x_without_tcxo = board(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            lora = { sck = 5, mosi = 6, miso = 3, cs = 7, rst = 8, irq = 33, busy = 34 }
            "#,
        );
        assert!(tcxo_matches_radio("test", &sx126x_without_tcxo).is_empty());

        let unsupported = board(
            r#"
            chip = "esp32s3"
            radio = "sx126x"
            tcxo_mv = 1900
            lora = { sck = 5, mosi = 6, miso = 3, cs = 7, rst = 8, irq = 33, busy = 34 }
            "#,
        );
        assert_eq!(
            tcxo_matches_radio("test", &unsupported),
            ["board `test`: tcxo_mv = 1900 isn't supported, \
                 use one of [1600, 1700, 1800, 2200, 2400, 2700, 3000, 3300]"]
        );

        let sx127x = board(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            tcxo_mv = 1800
            lora = { sck = 6, mosi = 7, miso = 2, cs = 18, rst = 19 }
            "#,
        );
        assert_eq!(
            tcxo_matches_radio("test", &sx127x),
            ["board `test`: tcxo_mv is only for sx126x radios, remove it"]
        );
    }

    /// A board on `chip` with `battery = <battery>`, for example `{ adc = 1, divider = 2.0 }`.
    fn with_battery(chip: &str, battery: &str) -> Board {
        board(&format!(
            r#"
            chip = "{chip}"
            radio = "sx127x"
            lora = {{ sck = 16, mosi = 17, miso = 18, cs = 19, rst = 20 }}
            battery = {battery}
            "#
        ))
    }

    #[test]
    fn battery_must_be_on_adc1() {
        // The first and last ADC1 pin of each chip.
        for (chip, adc) in [
            ("esp32c6", 0),
            ("esp32c6", 6),
            ("esp32s3", 1),
            ("esp32s3", 10),
        ] {
            let good = with_battery(chip, &format!("{{ adc = {adc}, divider = 2.0 }}"));
            assert!(
                battery_on_adc1("test", &good).is_empty(),
                "{chip} GPIO {adc}"
            );
        }

        let c6 = with_battery("esp32c6", "{ adc = 7, divider = 2.0 }");
        assert_eq!(
            battery_on_adc1("test", &c6),
            ["board `test`: battery.adc is GPIO 7, which isn't on ADC1; \
                 the Esp32c6 has ADC1 on GPIO 0 to 6"]
        );

        // GPIO 11 is on the S3's ADC2.
        let s3 = with_battery("esp32s3", "{ adc = 11, divider = 2.0 }");
        assert_eq!(
            battery_on_adc1("test", &s3),
            [
                "board `test`: battery.adc is GPIO 11, which isn't on ADC1; \
                 the Esp32s3 has ADC1 on GPIO 1 to 10"
            ]
        );
    }

    #[test]
    fn divider_must_be_at_least_one() {
        // 1.0 means no divider: the battery is wired straight to the pin.
        let good = with_battery("esp32c6", "{ adc = 2, divider = 1.0 }");
        assert!(divider_at_least_one("test", &good).is_empty());

        // Written upside down: pin voltage / battery voltage.
        let bad = with_battery("esp32c6", "{ adc = 2, divider = 0.5 }");
        assert_eq!(
            divider_at_least_one("test", &bad),
            [
                "board `test`: battery.divider = 0.5 is below 1; it's battery voltage / pin voltage, \
                 for example 2.0 for two equal resistors"
            ]
        );
    }
}
