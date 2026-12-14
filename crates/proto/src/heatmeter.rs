//! Kind 5: a heat meter, read over M-Bus.

use heapless::CapacityError;

use crate::{Bit, Bytes, Field, Section, Type, encode_fields, fields_changed};

/// The meter's current values as they go on the wire, every field in wire
/// units. A field at its type's missing value (`MAX` unsigned, `MIN` signed)
/// is missing. `crates/mbus` fills it from the meter's reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heatmeter {
    /// Heat energy in kWh, since the meter was made. Only grows.
    pub energy: u32,
    /// Water volume in l, since the meter was made. Only grows.
    pub volume: u32,
    /// Heat power in kW × 100.
    pub power: u16,
    /// Water flow in l/h.
    pub flow: u16,
    /// Water temperatures in °C × 100.
    pub temp_flow: i16,
    pub temp_return: i16,
    /// The flags of `STATUS_BITS`, at the same bits as in the reply's status
    /// byte, the other bits 0.
    pub status: u8,
}

/// The flags in `Heatmeter::status`. EN 13757-3's status byte: bits 0 and 1
/// are 01 busy, 10 any application error, 11 abnormal, so bit 1 is set for
/// both kinds of error; busy isn't one.
const STATUS_BITS: &[Bit] = &[
    flag("app_error", 1, "problem"),
    // HA's `battery` class: on means low.
    flag("power_low", 2, "battery"),
    flag("permanent_error", 3, "problem"),
    flag("temporary_error", 4, "problem"),
];

const fn flag(key: &'static str, bit: u8, device_class: &'static str) -> Bit {
    Bit {
        key,
        bit,
        device_class: Some(device_class),
    }
}

/// The bits of `bits` as a mask.
const fn mask(bits: &[Bit]) -> u8 {
    let mut mask = 0;
    let mut i = 0;
    while i < bits.len() {
        mask |= 1 << bits[i].bit;
        i += 1;
    }
    mask
}

impl Heatmeter {
    /// The bits of `status` that hold a flag: `crates/mbus` masks the
    /// reply's status byte with it. 0x1E, so `status` is never 0xFF
    /// (missing) once there is a reply.
    pub const STATUS_MASK: u8 = mask(STATUS_BITS);

    /// No reply, or a bad one: every field missing.
    pub const MISSING: Self = Self {
        energy: u32::MAX,
        volume: u32::MAX,
        power: u16::MAX,
        flow: u16::MAX,
        temp_flow: i16::MIN,
        temp_return: i16::MIN,
        status: u8::MAX,
    };

    /// The fields in `FIELDS` order.
    fn values(&self) -> [i64; 7] {
        [
            self.energy.into(),
            self.volume.into(),
            self.power.into(),
            self.flow.into(),
            self.temp_flow.into(),
            self.temp_return.into(),
            self.status.into(),
        ]
    }
}

/// A water temperature: `i16` in °C × 100. A change by more than 0.5 °C
/// sends.
const fn celsius(key: &'static str) -> Field {
    Field::new(key, Type::I16, 100)
        .with_unit("°C")
        .with_device_class("temperature")
        .with_state_class("measurement")
        .with_threshold(50)
}

impl Section for Heatmeter {
    const KIND: u8 = 5;

    /// Power sends when it moves by more than 1 kW, temperatures by more
    /// than 0.5 °C, the flags on any change. The counters grow all the time
    /// and the flow moves with the power, so they only ride along.
    const FIELDS: &'static [Field] = &[
        // `total_increasing`, so HA's energy dashboard can use it.
        Field::new("energy", Type::U32, 1)
            .with_unit("kWh")
            .with_device_class("energy")
            .with_state_class("total_increasing"),
        Field::new("volume", Type::U32, 1000)
            .with_unit("m³")
            .with_device_class("volume")
            .with_state_class("total_increasing"),
        Field::new("power", Type::U16, 100)
            .with_unit("kW")
            .with_device_class("power")
            .with_state_class("measurement")
            .with_threshold(100),
        Field::new("flow", Type::U16, 1000)
            .with_unit("m³/h")
            .with_device_class("volume_flow_rate")
            .with_state_class("measurement"),
        celsius("temp_flow"),
        celsius("temp_return"),
        Field::new("status", Type::U8, 1)
            .with_bits(STATUS_BITS)
            .with_threshold(0),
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

    /// The Kamstrup Multical 601's values from `crates/mbus`'s tests, with
    /// a temporary error.
    const SAMPLE: Heatmeter = Heatmeter {
        energy: 37_351,
        volume: 561_080,
        power: 3470,
        flow: 543,
        temp_flow: 10_169,
        temp_return: 4616,
        status: 0x10,
    };

    /// The body bytes of `meter`.
    fn body(meter: &Heatmeter) -> Bytes {
        let mut out = Bytes::new();
        meter.encode(&mut out).unwrap();
        out
    }

    /// The default thresholds, as the firmware gets them without overrides.
    fn defaults() -> [Option<u32>; Heatmeter::THRESHOLDS] {
        core::array::from_fn(|i| Heatmeter::FIELDS[i].threshold)
    }

    #[test]
    fn golden_bytes() {
        assert_eq!(
            body(&SAMPLE),
            [
                0xE7, 0x91, 0x00, 0x00, // energy: 37351 kWh
                0xB8, 0x8F, 0x08, 0x00, // volume: 561.080 m³
                0x8E, 0x0D, // power: 34.70 kW
                0x1F, 0x02, // flow: 0.543 m³/h
                0xB9, 0x27, // temp_flow: 101.69 °C
                0x08, 0x12, // temp_return: 46.16 °C
                0x10, // status: temporary_error
            ]
        );
    }

    #[test]
    fn missing_is_each_types_missing_value() {
        let mut expected = std::vec![0xFF; 12];
        expected.extend([0x00, 0x80, 0x00, 0x80, 0xFF]);
        assert_eq!(body(&Heatmeter::MISSING)[..], expected[..]);
    }

    #[test]
    fn body_matches_fields() {
        // So the struct and the schema can't drift apart. The golden bytes
        // check each field's place and size.
        let size: usize = Heatmeter::FIELDS.iter().map(|field| field.ty.size()).sum();
        assert_eq!(size, 17);
        assert_eq!(body(&SAMPLE).len(), size);
        assert_eq!(SAMPLE.values().len(), Heatmeter::FIELDS.len());
    }

    #[test]
    fn status_flags() {
        assert_eq!(Heatmeter::STATUS_MASK, 0x1E);
        let status = Heatmeter::FIELDS[6];
        assert_eq!(status.key, "status");
        let keys: std::vec::Vec<(&str, u8)> =
            status.bits.iter().map(|bit| (bit.key, bit.bit)).collect();
        assert_eq!(
            keys,
            [
                ("app_error", 1),
                ("power_low", 2),
                ("permanent_error", 3),
                ("temporary_error", 4),
            ]
        );
    }

    #[test]
    fn same_reply_is_no_change() {
        assert!(!SAMPLE.changed(&SAMPLE, &defaults()));
        assert!(!Heatmeter::MISSING.changed(&Heatmeter::MISSING, &defaults()));
    }

    #[test]
    fn any_flag_is_a_change() {
        for bit in [1, 2, 3, 4] {
            let now = Heatmeter {
                status: SAMPLE.status ^ (1 << bit),
                ..SAMPLE
            };
            assert!(now.changed(&SAMPLE, &defaults()), "bit {bit}");
        }
    }

    #[test]
    fn power_needs_more_than_1_kw() {
        let now = |power| Heatmeter { power, ..SAMPLE };
        assert!(!now(3570).changed(&SAMPLE, &defaults()));
        assert!(!now(3370).changed(&SAMPLE, &defaults()));
        assert!(now(3571).changed(&SAMPLE, &defaults()));
        assert!(now(3369).changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn temperatures_need_more_than_half_a_degree() {
        let flow = |temp_flow| Heatmeter {
            temp_flow,
            ..SAMPLE
        };
        assert!(!flow(10_219).changed(&SAMPLE, &defaults()));
        assert!(flow(10_220).changed(&SAMPLE, &defaults()));
        let back = |temp_return| Heatmeter {
            temp_return,
            ..SAMPLE
        };
        assert!(!back(4566).changed(&SAMPLE, &defaults()));
        assert!(back(4565).changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn counters_and_flow_ride_along() {
        let now = Heatmeter {
            energy: SAMPLE.energy + 100,
            volume: SAMPLE.volume + 5000,
            flow: 0,
            ..SAMPLE
        };
        assert!(!now.changed(&SAMPLE, &defaults()));
        // Unless nodes.toml gives them a threshold.
        let mut thresholds = defaults();
        thresholds[0] = Some(10); // energy
        assert!(now.changed(&SAMPLE, &thresholds));
    }

    #[test]
    fn reply_appearing_or_going_is_a_change() {
        assert!(SAMPLE.changed(&Heatmeter::MISSING, &defaults()));
        assert!(Heatmeter::MISSING.changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn with_battery_in_a_packet() {
        let mut packet = Packet::new(5);
        packet.push(&Battery::from_millivolts(3700)).unwrap();
        packet.push(&SAMPLE).unwrap();
        let bytes = packet.as_bytes();
        assert_eq!(bytes.len(), 1 + 2 + 1 + 17);
        assert_eq!(bytes[..8], [0x05, 0x04, 0xB9, 0x05, 0xE7, 0x91, 0x00, 0x00]);
    }
}
