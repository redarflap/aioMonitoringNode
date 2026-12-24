//! Kind 5: a heat meter, the Engelmann SensoStar U.

use heapless::CapacityError;

use crate::{Bit, Bytes, Field, Section, Type, encode_fields, fields_changed};

/// The meter's current values as they go on the wire, every field in wire
/// units. A field at its type's missing value (`MAX` unsigned, `MIN` signed)
/// is missing. `crates/sensostar` fills it from the meter's reply.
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
    /// Water temperatures in °C × 100. Our SensoStar U sends only whole °C;
    /// `crates/sensostar` estimates them to 0.1 °C with `temp_diff`.
    pub temp_flow: i16,
    pub temp_return: i16,
    /// `temp_flow` minus `temp_return` in K × 100, as the meter gives it (our
    /// SensoStar U: in 0.01 K).
    pub temp_diff: i16,
    /// The meter's error flags (`ERROR_BITS`), the low byte of its error-flag
    /// record.
    pub errors: u8,
}

/// The flags in `Heatmeter::errors`, as esphome-sensostar reads the
/// SensoStar's error-flag record. Sensor 1 and 2 are the meter's two
/// temperature sensors.
const ERROR_BITS: &[Bit] = &[
    flag("sensor1_break", 0, "problem"),
    flag("sensor1_short", 1, "problem"),
    flag("sensor2_break", 2, "problem"),
    flag("sensor2_short", 3, "problem"),
    flag("flow_error", 4, "problem"),
    flag("electronics_error", 5, "problem"),
    flag("reset", 6, "problem"),
    // HA's `battery` class: on means low.
    flag("battery_low", 7, "battery"),
];

const fn flag(key: &'static str, bit: u8, device_class: &'static str) -> Bit {
    Bit {
        key,
        bit,
        device_class: Some(device_class),
    }
}

impl Heatmeter {
    /// No reply, or a bad one: every field missing. `errors` 0xFF can't be
    /// real: a sensor can't be broken and shorted at once.
    pub const MISSING: Self = Self {
        energy: u32::MAX,
        volume: u32::MAX,
        power: u16::MAX,
        flow: u16::MAX,
        temp_flow: i16::MIN,
        temp_return: i16::MIN,
        temp_diff: i16::MIN,
        errors: u8::MAX,
    };

    /// The fields in `FIELDS` order.
    fn values(&self) -> [i64; 8] {
        [
            self.energy.into(),
            self.volume.into(),
            self.power.into(),
            self.flow.into(),
            self.temp_flow.into(),
            self.temp_return.into(),
            self.temp_diff.into(),
            self.errors.into(),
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
    /// than 0.5 °C, the flags on any change. The counters grow all the time,
    /// and the flow and the temperature difference move with the power, so
    /// they only ride along.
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
        // No device class: HA would turn a "temperature" in K into °C by
        // subtracting 273.15.
        Field::new("temp_diff", Type::I16, 100)
            .with_unit("K")
            .with_state_class("measurement"),
        Field::new("errors", Type::U8, 1)
            .with_bits(ERROR_BITS)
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

    /// The Kamstrup Multical 601's values from `crates/sensostar`'s tests, with
    /// an error at the flow measurement.
    const SAMPLE: Heatmeter = Heatmeter {
        energy: 37_351,
        volume: 561_080,
        power: 3470,
        flow: 543,
        temp_flow: 10_169,
        temp_return: 4616,
        temp_diff: 5553,
        errors: 0x10,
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
                0xB1, 0x15, // temp_diff: 55.53 K
                0x10, // errors: flow_error
            ]
        );
    }

    #[test]
    fn missing_is_each_types_missing_value() {
        let mut expected = std::vec![0xFF; 12];
        expected.extend([0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0xFF]);
        assert_eq!(body(&Heatmeter::MISSING)[..], expected[..]);
    }

    #[test]
    fn body_matches_fields() {
        // So the struct and the schema can't drift apart. The golden bytes
        // check each field's place and size.
        let size: usize = Heatmeter::FIELDS.iter().map(|field| field.ty.size()).sum();
        assert_eq!(size, 19);
        assert_eq!(body(&SAMPLE).len(), size);
        assert_eq!(SAMPLE.values().len(), Heatmeter::FIELDS.len());
    }

    #[test]
    fn error_flags() {
        let errors = Heatmeter::FIELDS[7];
        assert_eq!(errors.key, "errors");
        let keys: std::vec::Vec<(&str, u8)> =
            errors.bits.iter().map(|bit| (bit.key, bit.bit)).collect();
        assert_eq!(
            keys,
            [
                ("sensor1_break", 0),
                ("sensor1_short", 1),
                ("sensor2_break", 2),
                ("sensor2_short", 3),
                ("flow_error", 4),
                ("electronics_error", 5),
                ("reset", 6),
                ("battery_low", 7),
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
        for bit in 0..8 {
            let now = Heatmeter {
                errors: SAMPLE.errors ^ (1 << bit),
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
    fn counters_flow_and_difference_ride_along() {
        let now = Heatmeter {
            energy: SAMPLE.energy + 100,
            volume: SAMPLE.volume + 5000,
            flow: 0,
            temp_diff: 0,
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
        assert_eq!(bytes.len(), 1 + 2 + 1 + 19);
        assert_eq!(bytes[..8], [0x05, 0x04, 0xB9, 0x05, 0xE7, 0x91, 0x00, 0x00]);
    }
}
