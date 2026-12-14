//! How long a node's packet can get, and how long it takes on air.

use crate::config::{Board, Node, Source, SourceParams};

/// The most bytes a LoRa packet can carry.
pub const MAX_BYTES: usize = proto::MAX_PACKET_LEN;

/// The longest packet the node can send: the node ID, then each source's kind
/// byte and body, with its repeated group full. Sources that aren't ported yet
/// count nothing, because they have no section yet.
pub fn worst_case_bytes(node: &Node, board: &Board) -> usize {
    let sections: usize = node
        .sources
        .iter()
        .filter(|(source, _)| source.kind().is_some())
        .map(|(source, params)| {
            let fixed: usize = source.fields().iter().map(|f| f.ty.size()).sum();
            let group = source.group().map_or(0, |group| {
                let entry =
                    group.key_ty.size() + group.fields.iter().map(|f| f.ty.size()).sum::<usize>();
                entry * max_entries(*source, params, board)
            });
            1 + fixed + group
        })
        .sum();
    1 + sections
}

/// The most entries the source's repeated group can have.
fn max_entries(source: Source, params: &SourceParams, board: &Board) -> usize {
    match source {
        // One entry per sensor the boot search keeps.
        Source::Ds18b20 => board.onewire.len() * usize::from(params.max_per_bus.unwrap_or(0)),
        // No repeated group.
        Source::Battery | Source::Eder | Source::Pyromat | Source::Heatmeter => 0,
    }
}

// The radio settings from ARCHITECTURE.md, "Radio". Change them together.
/// Spreading factor.
const SF: u32 = 7;
const BANDWIDTH_HZ: f64 = 125_000.0;
/// 4/5 is coding rate 1.
const CODING_RATE: u64 = 1;
const PREAMBLE_SYMBOLS: f64 = 8.0;

/// How long a packet of `bytes` takes on air, in ms. The formula from
/// Semtech's SX1276 datasheet, with an explicit header, CRC on and no low
/// data rate optimisation (that's only for SF11 and up).
pub fn airtime_ms(bytes: usize) -> f64 {
    let symbol_ms = f64::from(1u32 << SF) / BANDWIDTH_HZ * 1000.0;
    // The radio adds 4.25 symbols to the preamble.
    let preamble = PREAMBLE_SYMBOLS + 4.25;
    // 8 symbols always go out. The datasheet's 8 × bytes − 4 × SF + 28 bits
    // (+ 16 for the CRC) follow in blocks of 4 × SF bits, each block
    // `4 + CODING_RATE` symbols long.
    let bits = (8 * bytes as i64 - 4 * i64::from(SF) + 28 + 16).max(0) as u64;
    let blocks = bits.div_ceil(4 * u64::from(SF));
    let payload = 8 + blocks * (4 + CODING_RATE);
    (preamble + payload as f64) * symbol_ms
}

/// The share of time on air, in %, when a packet of `bytes` goes out every
/// `interval_s` seconds.
pub fn duty_cycle_percent(bytes: usize, interval_s: u32) -> f64 {
    airtime_ms(bytes) / (f64::from(interval_s) * 1000.0) * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Board;

    /// `actual` is within 0.001 of `expected`.
    fn assert_near(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn airtime() {
        // Checked against the Semtech LoRa calculator; TTN's airtime
        // calculator also gives 61.7 ms for 23 bytes (10 + LoRaWAN's 13).
        assert_near(airtime_ms(3), 30.976);
        assert_near(airtime_ms(23), 61.696);
        assert_near(airtime_ms(255), 399.616);
    }

    #[test]
    fn duty_cycle() {
        // 30.976 ms every 10 s.
        assert_near(duty_cycle_percent(3, 10), 0.30976);
    }

    /// A node on a board with `buses` 1-Wire buses, running `sources`.
    fn node_on_board(buses: usize, sources: &str) -> (Node, Board) {
        let onewire: Vec<String> = (0..buses).map(|bus| bus.to_string()).collect();
        let board = toml::from_str(&format!(
            r#"
            chip = "esp32c6"
            radio = "sx127x"
            lora = {{ sck = 20, mosi = 19, miso = 18, cs = 21, rst = 22 }}
            battery = {{ adc = 2, divider = 2.0 }}
            onewire = [{}]
            "#,
            onewire.join(", ")
        ))
        .unwrap();
        let node = toml::from_str(&format!(
            r#"
            board = "b"
            node_id = 100
            power = "always-on"
            heartbeat = 60
            min_interval = 10
            {sources}
            "#
        ))
        .unwrap();
        (node, board)
    }

    #[test]
    fn worst_case() {
        // node ID + battery kind + 1 byte.
        let (node, board) = node_on_board(0, "sources.battery = {}");
        assert_eq!(worst_case_bytes(&node, &board), 3);

        // + ds18b20 kind + 2 buses × 3 sensors × 4 bytes.
        let (node, board) = node_on_board(
            2,
            "sources.battery = {}\nsources.ds18b20 = { max_per_bus = 3 }",
        );
        assert_eq!(worst_case_bytes(&node, &board), 3 + 1 + 24);

        // + eder kind + 36 bytes.
        let (node, board) = node_on_board(0, "sources.battery = {}\nsources.eder = {}");
        assert_eq!(worst_case_bytes(&node, &board), 3 + 1 + 36);

        // node ID + pyromat kind + 28 bytes.
        let (node, board) = node_on_board(0, "sources.pyromat = {}");
        assert_eq!(worst_case_bytes(&node, &board), 1 + 1 + 28);
    }
}
