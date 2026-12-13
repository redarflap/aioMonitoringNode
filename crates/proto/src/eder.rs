//! Kind 2: the Eder MultiControl pressure-maintenance unit.

use heapless::CapacityError;

use crate::{Bit, Bytes, Field, Section, Type, encode_fields, fields_changed};

/// One Eder telegram as it goes on the wire, every field in wire units. A
/// field at its type's missing value (`MAX` unsigned, `MIN` signed) is
/// missing. `crates/eder` fills it from a telegram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eder {
    /// The flags of `FLAG_BITS`, the other bits 0.
    pub flags: u8,
    /// The device's code: 0 limit, 1 uncontrolled, 2 schedule.
    pub refill_mode: u8,
    /// The device's code: 0 locked, 1 pressurizing, 2 degassing, 3 pause,
    /// 4 valve open, 5 overpressure.
    pub degassing_status: u8,
    /// Vessel level in %.
    pub level: u8,
    /// Refilling starts below this level, in %.
    pub refill_start: u8,
    /// Refilling stops at this level, in %.
    pub refill_stop: u8,
    /// System pressure in bar × 100.
    pub pressure: i16,
    /// Target pressure range in bar × 100.
    pub pressure_target_min: i16,
    pub pressure_target_max: i16,
    /// Pump 1 speed in % × 100.
    pub pump1_speed: i16,
    /// Water temperature in °C × 10.
    pub temperature: i16,
    /// The vessel's pressure sensors in mbar.
    pub pressure_bottom: i16,
    pub pressure_top: i16,
    /// The controller board's temperature in °C × 100.
    pub pcb_temperature: i16,
    /// Litres left that refilling may still add.
    pub refill_rest: i16,
    /// Pump 1's total runtime in s.
    pub pump1_seconds: u32,
    /// Litres refilled in total.
    pub refill_total: u32,
    /// Total degassing time in s.
    pub degassing_seconds: u32,
}

/// The flags in `Eder::flags`, at the same bits as in byte 0 of a telegram.
const FLAG_BITS: &[Bit] = &[
    flag("warning", 0, "problem"),
    flag("error", 1, "problem"),
    flag("refill", 2, "running"),
    flag("pump1", 3, "running"),
    flag("rapid_degassing", 5, "running"),
];

const fn flag(key: &'static str, bit: u8, device_class: &'static str) -> Bit {
    Bit {
        key,
        bit,
        device_class: Some(device_class),
    }
}

/// The bits of `FLAG_BITS` as a mask.
const fn mask(bits: &[Bit]) -> u8 {
    let mut mask = 0;
    let mut i = 0;
    while i < bits.len() {
        mask |= 1 << bits[i].bit;
        i += 1;
    }
    mask
}

impl Eder {
    /// The bits of `flags` that hold a flag: `crates/eder` masks the
    /// telegram's byte 0 with it. 0x2F, so `flags` is never 0xFF (missing)
    /// once there is a telegram.
    pub const FLAG_MASK: u8 = mask(FLAG_BITS);

    /// No telegram yet, or the last one is too old: every field missing.
    pub const MISSING: Self = Self {
        flags: u8::MAX,
        refill_mode: u8::MAX,
        degassing_status: u8::MAX,
        level: u8::MAX,
        refill_start: u8::MAX,
        refill_stop: u8::MAX,
        pressure: i16::MIN,
        pressure_target_min: i16::MIN,
        pressure_target_max: i16::MIN,
        pump1_speed: i16::MIN,
        temperature: i16::MIN,
        pressure_bottom: i16::MIN,
        pressure_top: i16::MIN,
        pcb_temperature: i16::MIN,
        refill_rest: i16::MIN,
        pump1_seconds: u32::MAX,
        refill_total: u32::MAX,
        degassing_seconds: u32::MAX,
    };

    /// The fields in `FIELDS` order.
    fn values(&self) -> [i64; 18] {
        [
            self.flags.into(),
            self.refill_mode.into(),
            self.degassing_status.into(),
            self.level.into(),
            self.refill_start.into(),
            self.refill_stop.into(),
            self.pressure.into(),
            self.pressure_target_min.into(),
            self.pressure_target_max.into(),
            self.pump1_speed.into(),
            self.temperature.into(),
            self.pressure_bottom.into(),
            self.pressure_top.into(),
            self.pcb_temperature.into(),
            self.refill_rest.into(),
            self.pump1_seconds.into(),
            self.refill_total.into(),
            self.degassing_seconds.into(),
        ]
    }
}

/// A percentage: `u8`, no classes. A change by more than `threshold` sends.
const fn percent(key: &'static str, threshold: u32) -> Field {
    Field::new(key, Type::U8, 1)
        .with_unit("%")
        .with_state_class("measurement")
        .with_threshold(threshold)
}

/// A pressure measurement: `i16` in bar / `divisor`, or mbar for divisor 1.
const fn pressure(key: &'static str, unit: &'static str, divisor: u32) -> Field {
    Field::new(key, Type::I16, divisor)
        .with_unit(unit)
        .with_device_class("pressure")
        .with_state_class("measurement")
}

/// A temperature measurement: `i16` in °C / `divisor`.
const fn celsius(key: &'static str, divisor: u32) -> Field {
    Field::new(key, Type::I16, divisor)
        .with_unit("°C")
        .with_device_class("temperature")
        .with_state_class("measurement")
}

/// A counter that only grows: `u32`, it rides along and never sends.
const fn total(key: &'static str, unit: &'static str, device_class: &'static str) -> Field {
    Field::new(key, Type::U32, 1)
        .with_unit(unit)
        .with_device_class(device_class)
        .with_state_class("total_increasing")
}

impl Section for Eder {
    const KIND: u8 = 2;

    /// Settings, flags and codes send on any change. The water's pressure,
    /// level and temperature send when they move by more than 0.05 bar, 1 %
    /// or 0.5 °C. The rest only rides along: pump speed and the vessel's
    /// sensors move with the flags anyway, and counters grow all the time.
    const FIELDS: &'static [Field] = &[
        Field::new("flags", Type::U8, 1)
            .with_bits(FLAG_BITS)
            .with_threshold(0),
        Field::new("refill_mode", Type::U8, 1).with_threshold(0),
        Field::new("degassing_status", Type::U8, 1).with_threshold(0),
        percent("level", 1),
        percent("refill_start", 0),
        percent("refill_stop", 0),
        pressure("pressure", "bar", 100).with_threshold(5),
        pressure("pressure_target_min", "bar", 100).with_threshold(0),
        pressure("pressure_target_max", "bar", 100).with_threshold(0),
        Field::new("pump1_speed", Type::I16, 100)
            .with_unit("%")
            .with_state_class("measurement"),
        celsius("temperature", 10).with_threshold(5),
        pressure("pressure_bottom", "mbar", 1),
        pressure("pressure_top", "mbar", 1),
        celsius("pcb_temperature", 100),
        Field::new("refill_rest", Type::I16, 1)
            .with_unit("L")
            .with_device_class("volume_storage")
            .with_state_class("measurement")
            .with_threshold(0),
        total("pump1_seconds", "s", "duration"),
        total("refill_total", "L", "water"),
        total("degassing_seconds", "s", "duration"),
    ];

    fn encode(&self, out: &mut Bytes) -> Result<(), CapacityError> {
        encode_fields(Self::FIELDS, &self.values(), out)
    }

    fn changed(&self, last: &Self, thresholds: &[Option<u32>]) -> bool {
        fields_changed(Self::FIELDS, &self.values(), &last.values(), thresholds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Battery, Packet};

    /// Values like the legacy HA sensors show, with warning and pump 1 on.
    const SAMPLE: Eder = Eder {
        flags: 0x09,
        refill_mode: 0,
        degassing_status: 2,
        level: 39,
        refill_start: 20,
        refill_stop: 30,
        pressure: 200,
        pressure_target_min: 188,
        pressure_target_max: 248,
        pump1_speed: 5000,
        temperature: 192,
        pressure_bottom: -12,
        pressure_top: 1013,
        pcb_temperature: 3125,
        refill_rest: 43,
        pump1_seconds: 123_456,
        refill_total: 789,
        degassing_seconds: 0x0102_0304,
    };

    /// The body bytes of `eder`.
    fn body(eder: &Eder) -> Bytes {
        let mut out = Bytes::new();
        eder.encode(&mut out).unwrap();
        out
    }

    /// The default thresholds, as the firmware gets them without overrides.
    fn defaults() -> [Option<u32>; Eder::THRESHOLDS] {
        core::array::from_fn(|i| Eder::FIELDS[i].threshold)
    }

    #[test]
    fn golden_bytes() {
        assert_eq!(
            body(&SAMPLE),
            [
                0x09, // flags: warning, pump1
                0x00, // refill_mode: limit
                0x02, // degassing_status: degassing
                0x27, // level: 39 %
                0x14, // refill_start: 20 %
                0x1E, // refill_stop: 30 %
                0xC8, 0x00, // pressure: 2.00 bar
                0xBC, 0x00, // pressure_target_min: 1.88 bar
                0xF8, 0x00, // pressure_target_max: 2.48 bar
                0x88, 0x13, // pump1_speed: 50.00 %
                0xC0, 0x00, // temperature: 19.2 °C
                0xF4, 0xFF, // pressure_bottom: -12 mbar
                0xF5, 0x03, // pressure_top: 1013 mbar
                0x35, 0x0C, // pcb_temperature: 31.25 °C
                0x2B, 0x00, // refill_rest: 43 l
                0x40, 0xE2, 0x01, 0x00, // pump1_seconds: 123456 s
                0x15, 0x03, 0x00, 0x00, // refill_total: 789 l
                0x04, 0x03, 0x02, 0x01, // degassing_seconds
            ]
        );
    }

    #[test]
    fn missing_is_each_types_missing_value() {
        let mut expected = std::vec![0xFF; 6];
        for _ in 0..9 {
            expected.extend([0x00, 0x80]);
        }
        expected.extend([0xFF; 12]);
        assert_eq!(body(&Eder::MISSING)[..], expected[..]);
    }

    #[test]
    fn body_matches_fields() {
        // So the struct and the schema can't drift apart. The golden bytes
        // check each field's place and size.
        let size: usize = Eder::FIELDS.iter().map(|field| field.ty.size()).sum();
        assert_eq!(size, 36);
        assert_eq!(body(&SAMPLE).len(), size);
        assert_eq!(SAMPLE.values().len(), Eder::FIELDS.len());
    }

    #[test]
    fn flags() {
        assert_eq!(Eder::FLAG_MASK, 0x2F);
        let flags = Eder::FIELDS[0];
        assert_eq!(flags.key, "flags");
        let keys: std::vec::Vec<(&str, u8)> =
            flags.bits.iter().map(|bit| (bit.key, bit.bit)).collect();
        assert_eq!(
            keys,
            [
                ("warning", 0),
                ("error", 1),
                ("refill", 2),
                ("pump1", 3),
                ("rapid_degassing", 5),
            ]
        );
    }

    #[test]
    fn same_telegram_is_no_change() {
        assert!(!SAMPLE.changed(&SAMPLE, &defaults()));
        assert!(!Eder::MISSING.changed(&Eder::MISSING, &defaults()));
    }

    #[test]
    fn any_flag_is_a_change() {
        for bit in [0, 1, 2, 3, 5] {
            let now = Eder {
                flags: SAMPLE.flags ^ (1 << bit),
                ..SAMPLE
            };
            assert!(now.changed(&SAMPLE, &defaults()), "bit {bit}");
        }
    }

    #[test]
    fn pressure_needs_more_than_5() {
        let now = |pressure| Eder { pressure, ..SAMPLE };
        assert!(!now(205).changed(&SAMPLE, &defaults()));
        assert!(!now(195).changed(&SAMPLE, &defaults()));
        assert!(now(206).changed(&SAMPLE, &defaults()));
        assert!(now(194).changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn counters_ride_along() {
        let now = Eder {
            pump1_seconds: SAMPLE.pump1_seconds + 600,
            refill_total: SAMPLE.refill_total + 10,
            pump1_speed: 0,
            pcb_temperature: 4000,
            ..SAMPLE
        };
        assert!(!now.changed(&SAMPLE, &defaults()));
        // Unless nodes.toml gives them a threshold.
        let mut thresholds = defaults();
        thresholds[15] = Some(60); // pump1_seconds
        assert!(now.changed(&SAMPLE, &thresholds));
    }

    #[test]
    fn telegram_appearing_or_going_is_a_change() {
        assert!(SAMPLE.changed(&Eder::MISSING, &defaults()));
        assert!(Eder::MISSING.changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn with_battery_in_a_packet() {
        let mut packet = Packet::new(3);
        packet.push(&Battery::from_millivolts(3700)).unwrap();
        packet.push(&SAMPLE).unwrap();
        let bytes = packet.as_bytes();
        assert_eq!(bytes.len(), 1 + 2 + 1 + 36);
        assert_eq!(bytes[..6], [0x03, 0x04, 0xB9, 0x02, 0x09, 0x00]);
    }
}
