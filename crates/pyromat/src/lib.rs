//! Köb Pyromat CAN frame -> field mapping.
//!
//! The boiler's controllers talk on a CAN bus at 125 kbit/s with standard
//! IDs. The node only listens. Frames with an ID strictly between 0x200 and
//! 0x600 and 8 data bytes carry values:
//!
//! - `data[0..2]`: a little-endian `u16` index that says what the values are
//!   (the ID itself doesn't matter);
//! - `data[2..4]`, `[4..6]`, `[6..8]`: three little-endian 16-bit values,
//!   called v1, v2 and v3 here.
//!
//! [`Collector`] keeps the latest value of each field, and
//! [`Collector::snapshot`] turns them into kind 3's section.
#![cfg_attr(not(test), no_std)]

use proto::Pyromat;

/// A value that hasn't come again for this many seconds is sent as missing,
/// so a cut cable shows up in HA as unknown values, not as old ones. Some
/// indexes come less often than every 30 s (the legacy node, which reset
/// every value after each packet, often sent `rest_o2_target` as 0).
pub const STALE_S: u64 = 300;

// Each field's place in `Collector::values`, in kind 3's wire order.
const TEMP_SYSTEM: usize = 0;
const TEMP_RETURN: usize = 1;
const TEMP_BUFFER_TOP: usize = 2;
const TEMP_BUFFER_MIDDLE: usize = 3;
const TEMP_BUFFER_BOTTOM: usize = 4;
const TEMP_EXHAUST: usize = 5;
const TEMP_SYSTEM_TARGET: usize = 6;
const REST_O2: usize = 7;
const REST_O2_TARGET: usize = 8;
const FAN_RPM: usize = 9;
const AIR_PRIMARY: usize = 10;
const AIR_SECONDARY: usize = 11;
const VALVE_RETURN_MIXING: usize = 12;
const VALVE_BUFFER: usize = 13;
const FIELDS: usize = 14;

/// Where each field comes from: (index, value 1–3, field). From the legacy
/// `pyromat_to_lora`. Indexes 0x42 and 0x44 hold the boiler's clock, which
/// isn't sent.
const MAP: [(u16, usize, usize); FIELDS] = [
    (0x1e, 3, REST_O2),
    (0x66, 1, TEMP_EXHAUST),
    (0x66, 3, FAN_RPM),
    (0x7b, 3, VALVE_RETURN_MIXING),
    (0x7e, 2, VALVE_BUFFER),
    (0x8a, 1, AIR_PRIMARY),
    (0x8c, 3, REST_O2_TARGET),
    (0x8d, 3, TEMP_RETURN),
    (0x92, 2, AIR_SECONDARY),
    (0x9c, 3, TEMP_SYSTEM),
    (0x9f, 1, TEMP_SYSTEM_TARGET),
    (0x171, 2, TEMP_BUFFER_TOP),
    (0x171, 3, TEMP_BUFFER_MIDDLE),
    (0x174, 1, TEMP_BUFFER_BOTTOM),
];

/// The latest value of each field, from the frames seen so far.
pub struct Collector {
    /// Each field's raw value and the second it came; `None` before its
    /// first frame.
    values: [Option<(u16, u64)>; FIELDS],
}

impl Collector {
    pub const fn new() -> Self {
        Self {
            values: [None; FIELDS],
        }
    }

    /// Takes one frame with a standard `id`, seen at second `now_s`. Returns
    /// whether it carried a value of kind 3.
    pub fn frame(&mut self, id: u16, data: &[u8], now_s: u64) -> bool {
        if !(0x201..=0x5FF).contains(&id) {
            return false;
        }
        let Ok(data) = <&[u8; 8]>::try_from(data) else {
            return false;
        };
        let index = u16::from_le_bytes([data[0], data[1]]);
        let mut took = false;
        for &(_, value, field) in MAP.iter().filter(|(at, _, _)| *at == index) {
            let at = 2 * value;
            let raw = u16::from_le_bytes([data[at], data[at + 1]]);
            self.values[field] = Some((raw, now_s));
            took = true;
        }
        took
    }

    /// Kind 3's section at second `now_s`: each field's latest value, or
    /// missing if none came within the last `STALE_S` seconds.
    pub fn snapshot(&self, now_s: u64) -> Pyromat {
        let fresh = |field: usize| match self.values[field] {
            Some((raw, at)) if now_s.saturating_sub(at) <= STALE_S => Some(raw),
            _ => None,
        };
        let unsigned = |field| fresh(field).unwrap_or(u16::MAX);
        // The bus carries 16 bits; for these fields they're two's complement.
        let signed = |field| fresh(field).map_or(i16::MIN, |raw| raw as i16);
        Pyromat {
            temp_system: signed(TEMP_SYSTEM),
            temp_return: signed(TEMP_RETURN),
            temp_buffer_top: signed(TEMP_BUFFER_TOP),
            temp_buffer_middle: signed(TEMP_BUFFER_MIDDLE),
            temp_buffer_bottom: signed(TEMP_BUFFER_BOTTOM),
            temp_exhaust: signed(TEMP_EXHAUST),
            temp_system_target: signed(TEMP_SYSTEM_TARGET),
            rest_o2: signed(REST_O2),
            rest_o2_target: signed(REST_O2_TARGET),
            fan_rpm: unsigned(FAN_RPM),
            air_primary: unsigned(AIR_PRIMARY),
            air_secondary: unsigned(AIR_SECONDARY),
            valve_return_mixing: signed(VALVE_RETURN_MIXING),
            valve_buffer: unsigned(VALVE_BUFFER),
        }
    }
}

impl Default for Collector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 8 data bytes of a frame with `index` and values v1, v2, v3.
    fn data(index: u16, v1: u16, v2: u16, v3: u16) -> [u8; 8] {
        let mut data = [0; 8];
        data[0..2].copy_from_slice(&index.to_le_bytes());
        data[2..4].copy_from_slice(&v1.to_le_bytes());
        data[4..6].copy_from_slice(&v2.to_le_bytes());
        data[6..8].copy_from_slice(&v3.to_le_bytes());
        data
    }

    /// A collector after one frame per index of the legacy table, at second
    /// 0. Each value that a field reads is unique; the others are 0xEEEE.
    fn full() -> Collector {
        let mut c = Collector::new();
        let e = 0xEEEE;
        let frames = [
            data(0x1e, e, e, 205),
            data(0x66, 1520, e, 2300),
            data(0x7b, e, e, (-200i16) as u16),
            data(0x7e, e, 401, e),
            data(0x8a, 90, e, e),
            data(0x8c, e, e, 60),
            data(0x8d, e, e, 481),
            data(0x92, e, 30, e),
            data(0x9c, e, e, 516),
            data(0x9f, 800, e, e),
            data(0x171, e, 743, 519),
            data(0x174, 411, e, e),
        ];
        for frame in frames {
            assert!(c.frame(0x300, &frame, 0));
        }
        c
    }

    #[test]
    fn every_index_lands_in_its_field() {
        assert_eq!(
            full().snapshot(0),
            Pyromat {
                temp_system: 516,
                temp_return: 481,
                temp_buffer_top: 743,
                temp_buffer_middle: 519,
                temp_buffer_bottom: 411,
                temp_exhaust: 1520,
                temp_system_target: 800,
                rest_o2: 205,
                rest_o2_target: 60,
                fan_rpm: 2300,
                air_primary: 90,
                air_secondary: 30,
                valve_return_mixing: -200,
                valve_buffer: 401,
            }
        );
    }

    #[test]
    fn nothing_yet_is_all_missing() {
        assert_eq!(Collector::new().snapshot(0), Pyromat::MISSING);
    }

    #[test]
    fn signed_fields_read_twos_complement() {
        let mut c = Collector::new();
        // -5.0 °C in the buffer, a negative O2 reading.
        c.frame(0x300, &data(0x174, (-50i16) as u16, 0, 0), 0);
        c.frame(0x300, &data(0x1e, 0, 0, (-3i16) as u16), 0);
        let s = c.snapshot(0);
        assert_eq!(s.temp_buffer_bottom, -50);
        assert_eq!(s.rest_o2, -3);
    }

    #[test]
    fn the_id_must_be_strictly_between_0x200_and_0x600() {
        let frame = data(0x174, 411, 0, 0);
        for id in [0x000, 0x100, 0x200, 0x600, 0x7FF] {
            let mut c = Collector::new();
            assert!(!c.frame(id, &frame, 0), "{id:#x}");
            assert_eq!(c.snapshot(0), Pyromat::MISSING);
        }
        for id in [0x201, 0x400, 0x5FF] {
            assert!(Collector::new().frame(id, &frame, 0), "{id:#x}");
        }
    }

    #[test]
    fn frames_without_8_bytes_are_ignored() {
        let frame = data(0x174, 411, 0, 0);
        let mut c = Collector::new();
        assert!(!c.frame(0x300, &frame[..7], 0));
        assert!(!c.frame(0x300, &[], 0));
        assert_eq!(c.snapshot(0), Pyromat::MISSING);
    }

    #[test]
    fn other_indexes_are_ignored() {
        let mut c = Collector::new();
        // The clock, and an index the table doesn't know.
        assert!(!c.frame(0x300, &data(0x42, 1, 2, 3), 0));
        assert!(!c.frame(0x300, &data(0x44, 1, 2, 3), 0));
        assert!(!c.frame(0x300, &data(0x1234, 1, 2, 3), 0));
        assert_eq!(c.snapshot(0), Pyromat::MISSING);
    }

    #[test]
    fn a_new_value_replaces_the_old_one() {
        let mut c = full();
        c.frame(0x300, &data(0x9c, 0, 0, 600), 10);
        assert_eq!(c.snapshot(10).temp_system, 600);
    }

    #[test]
    fn values_older_than_5_minutes_are_missing() {
        let mut c = full();
        assert_eq!(c.snapshot(STALE_S), full().snapshot(0));
        // Only temp_system comes again, at second 200.
        c.frame(0x300, &data(0x9c, 0, 0, 520), 200);
        let s = c.snapshot(STALE_S + 1);
        assert_eq!(s.temp_system, 520);
        assert_eq!(s.temp_return, i16::MIN);
        assert_eq!(s.fan_rpm, u16::MAX);
        assert_eq!(
            Pyromat {
                temp_system: i16::MIN,
                ..s
            },
            Pyromat::MISSING
        );
    }

    #[test]
    fn the_table_fills_every_field_once() {
        let mut fields: std::vec::Vec<usize> = MAP.iter().map(|&(_, _, field)| field).collect();
        fields.sort();
        assert_eq!(fields, (0..FIELDS).collect::<std::vec::Vec<_>>());
        assert!(MAP.iter().all(|&(_, value, _)| (1..=3).contains(&value)));
    }
}
