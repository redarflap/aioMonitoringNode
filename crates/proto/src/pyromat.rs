//! Kind 3: the Köb Pyromat ECO wood boiler.

use heapless::CapacityError;

use crate::{Bytes, Field, Section, Type, encode_fields, fields_changed};

/// The boiler's values as they go on the wire, every field in wire units. A
/// field at its type's missing value (`MAX` unsigned, `MIN` signed) is
/// missing. `crates/pyromat` fills it from CAN frames. There's no boiler
/// clock: the receiver timestamps packets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pyromat {
    /// Temperatures in °C × 10.
    pub temp_system: i16,
    pub temp_return: i16,
    pub temp_buffer_top: i16,
    pub temp_buffer_middle: i16,
    pub temp_buffer_bottom: i16,
    pub temp_exhaust: i16,
    pub temp_system_target: i16,
    /// Residual oxygen in the exhaust in % × 10.
    pub rest_o2: i16,
    pub rest_o2_target: i16,
    /// Exhaust fan speed in rpm.
    pub fan_rpm: u16,
    /// Air flaps, raw: the legacy code says 90 = open; the scale is still to
    /// be checked.
    pub air_primary: u16,
    pub air_secondary: u16,
    /// Return mixing valve, raw. Signed: HA shows -200 to 200.
    pub valve_return_mixing: i16,
    /// Buffer valve, raw. HA's "Holzkessel Status" (codes 100 to 401) may be
    /// this value; the side-by-side check tells.
    pub valve_buffer: u16,
}

impl Pyromat {
    /// No frame yet: every field missing.
    pub const MISSING: Self = Self {
        temp_system: i16::MIN,
        temp_return: i16::MIN,
        temp_buffer_top: i16::MIN,
        temp_buffer_middle: i16::MIN,
        temp_buffer_bottom: i16::MIN,
        temp_exhaust: i16::MIN,
        temp_system_target: i16::MIN,
        rest_o2: i16::MIN,
        rest_o2_target: i16::MIN,
        fan_rpm: u16::MAX,
        air_primary: u16::MAX,
        air_secondary: u16::MAX,
        valve_return_mixing: i16::MIN,
        valve_buffer: u16::MAX,
    };

    /// The fields in `FIELDS` order.
    fn values(&self) -> [i64; 14] {
        [
            self.temp_system.into(),
            self.temp_return.into(),
            self.temp_buffer_top.into(),
            self.temp_buffer_middle.into(),
            self.temp_buffer_bottom.into(),
            self.temp_exhaust.into(),
            self.temp_system_target.into(),
            self.rest_o2.into(),
            self.rest_o2_target.into(),
            self.fan_rpm.into(),
            self.air_primary.into(),
            self.air_secondary.into(),
            self.valve_return_mixing.into(),
            self.valve_buffer.into(),
        ]
    }
}

/// A temperature in 0.1 °C. A change by more than `threshold` sends.
const fn celsius(key: &'static str, threshold: u32) -> Field {
    Field::new(key, Type::I16, 10)
        .with_unit("°C")
        .with_device_class("temperature")
        .with_state_class("measurement")
        .with_threshold(threshold)
}

/// A raw value whose scale isn't known yet: no unit until the side-by-side
/// check shows one.
const fn raw(key: &'static str, ty: Type, threshold: u32) -> Field {
    Field::new(key, ty, 1)
        .with_state_class("measurement")
        .with_threshold(threshold)
}

impl Section for Pyromat {
    const KIND: u8 = 3;

    /// Temperatures send when they move by more than 0.5 °C, the exhaust
    /// (which swings while burning) by more than 2 °C, the O2 by more than
    /// 1 %, the fan by more than 100 rpm. Targets and the buffer valve send
    /// on any change, the other flaps and valves when they move by more
    /// than 5.
    const FIELDS: &'static [Field] = &[
        celsius("temp_system", 5),
        celsius("temp_return", 5),
        celsius("temp_buffer_top", 5),
        celsius("temp_buffer_middle", 5),
        celsius("temp_buffer_bottom", 5),
        celsius("temp_exhaust", 20),
        Field::new("temp_system_target", Type::I16, 10)
            .with_unit("°C")
            .with_device_class("temperature")
            .with_threshold(0),
        Field::new("rest_o2", Type::I16, 10)
            .with_unit("%")
            .with_state_class("measurement")
            .with_threshold(10),
        Field::new("rest_o2_target", Type::I16, 10)
            .with_unit("%")
            .with_threshold(0),
        Field::new("fan_rpm", Type::U16, 1)
            .with_unit("rpm")
            .with_state_class("measurement")
            .with_threshold(100),
        raw("air_primary", Type::U16, 5),
        raw("air_secondary", Type::U16, 5),
        raw("valve_return_mixing", Type::I16, 5),
        raw("valve_buffer", Type::U16, 0),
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
    use crate::Packet;

    /// Values like the legacy HA sensors show while burning.
    const SAMPLE: Pyromat = Pyromat {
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
    };

    /// The body bytes of `pyromat`.
    fn body(pyromat: &Pyromat) -> Bytes {
        let mut out = Bytes::new();
        pyromat.encode(&mut out).unwrap();
        out
    }

    /// The default thresholds, as the firmware gets them without overrides.
    fn defaults() -> [Option<u32>; Pyromat::THRESHOLDS] {
        core::array::from_fn(|i| Pyromat::FIELDS[i].threshold)
    }

    #[test]
    fn golden_bytes() {
        assert_eq!(
            body(&SAMPLE),
            [
                0x04, 0x02, // temp_system: 51.6 °C
                0xE1, 0x01, // temp_return: 48.1 °C
                0xE7, 0x02, // temp_buffer_top: 74.3 °C
                0x07, 0x02, // temp_buffer_middle: 51.9 °C
                0x9B, 0x01, // temp_buffer_bottom: 41.1 °C
                0xF0, 0x05, // temp_exhaust: 152.0 °C
                0x20, 0x03, // temp_system_target: 80.0 °C
                0xCD, 0x00, // rest_o2: 20.5 %
                0x3C, 0x00, // rest_o2_target: 6.0 %
                0xFC, 0x08, // fan_rpm: 2300
                0x5A, 0x00, // air_primary: 90
                0x1E, 0x00, // air_secondary: 30
                0x38, 0xFF, // valve_return_mixing: -200
                0x91, 0x01, // valve_buffer: 401
            ]
        );
    }

    #[test]
    fn missing_is_each_types_missing_value() {
        let mut expected = std::vec::Vec::new();
        for _ in 0..9 {
            expected.extend([0x00, 0x80]);
        }
        for _ in 0..3 {
            expected.extend([0xFF, 0xFF]);
        }
        expected.extend([0x00, 0x80, 0xFF, 0xFF]);
        assert_eq!(body(&Pyromat::MISSING)[..], expected[..]);
    }

    #[test]
    fn body_matches_fields() {
        let size: usize = Pyromat::FIELDS.iter().map(|field| field.ty.size()).sum();
        assert_eq!(size, 28);
        assert_eq!(body(&SAMPLE).len(), size);
        assert_eq!(SAMPLE.values().len(), Pyromat::FIELDS.len());
        assert_eq!(Pyromat::THRESHOLDS, 14);
    }

    #[test]
    fn same_values_are_no_change() {
        assert!(!SAMPLE.changed(&SAMPLE, &defaults()));
        assert!(!Pyromat::MISSING.changed(&Pyromat::MISSING, &defaults()));
    }

    #[test]
    fn temperatures_need_more_than_half_a_degree() {
        let now = |temp_buffer_top| Pyromat {
            temp_buffer_top,
            ..SAMPLE
        };
        assert!(!now(748).changed(&SAMPLE, &defaults()));
        assert!(now(749).changed(&SAMPLE, &defaults()));
        assert!(now(737).changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn the_exhaust_needs_more_than_2_degrees() {
        let now = |temp_exhaust| Pyromat {
            temp_exhaust,
            ..SAMPLE
        };
        assert!(!now(1540).changed(&SAMPLE, &defaults()));
        assert!(now(1541).changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn any_buffer_valve_change_sends() {
        let now = Pyromat {
            valve_buffer: 400,
            ..SAMPLE
        };
        assert!(now.changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn a_field_going_missing_is_a_change() {
        let now = Pyromat {
            rest_o2_target: i16::MIN,
            ..SAMPLE
        };
        assert!(now.changed(&SAMPLE, &defaults()));
    }

    #[test]
    fn in_a_packet() {
        let mut packet = Packet::new(4);
        packet.push(&SAMPLE).unwrap();
        assert_eq!(packet.as_bytes().len(), 1 + 1 + 28);
        assert_eq!(packet.as_bytes()[..4], [0x04, 0x03, 0x04, 0x02]);
    }
}
