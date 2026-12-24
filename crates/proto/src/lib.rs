//! LoRa packet format and schema registry.
//!
//! A packet is `[node_id] { [kind] [section body] }+`: the node ID, then one
//! section per source. ARCHITECTURE.md has the rules for the bodies.
#![cfg_attr(not(test), no_std)]

use heapless::{CapacityError, Vec};

mod battery;
mod ds18b20;
mod eder;
mod heatmeter;
mod pyromat;

pub use battery::Battery;
pub use ds18b20::{Ds18b20, InsertError, Reading};
pub use eder::Eder;
pub use heatmeter::Heatmeter;
pub use pyromat::Pyromat;

/// The most bytes a LoRa packet can carry.
pub const MAX_PACKET_LEN: usize = 255;

/// The bytes of a packet while it's being built.
pub type Bytes = Vec<u8, MAX_PACKET_LEN>;

/// How a field's value is stored on the wire: an integer, little-endian.
/// The missing value follows from the type: `MIN` for signed types, `MAX`
/// for unsigned ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
}

impl Type {
    /// How many bytes the value takes on the wire.
    pub const fn size(self) -> usize {
        match self {
            Type::U8 | Type::I8 => 1,
            Type::U16 | Type::I16 => 2,
            Type::U32 | Type::I32 => 4,
        }
    }

    /// The missing value: `MIN` for signed types, `MAX` for unsigned ones.
    pub const fn missing(self) -> i64 {
        match self {
            Type::U8 => u8::MAX as i64,
            Type::I8 => i8::MIN as i64,
            Type::U16 => u16::MAX as i64,
            Type::I16 => i16::MIN as i64,
            Type::U32 => u32::MAX as i64,
            Type::I32 => i32::MIN as i64,
        }
    }

    /// Appends `value` little-endian in `size()` bytes. `value` must fit the
    /// type: the bytes above are cut off.
    fn write(self, value: i64, out: &mut Bytes) -> Result<(), CapacityError> {
        out.extend_from_slice(&value.to_le_bytes()[..self.size()])
    }
}

/// Appends the body of a section with fixed fields only: `values[i]` as
/// `fields[i].ty`, in wire order. Each value must fit its type.
fn encode_fields(fields: &[Field], values: &[i64], out: &mut Bytes) -> Result<(), CapacityError> {
    for (field, &value) in fields.iter().zip(values) {
        field.ty.write(value, out)?;
    }
    Ok(())
}

/// Whether any of `now` changed since `last` by more than its threshold, for
/// a section with fixed fields only. All three lists are in `fields` order;
/// a field's missing value counts as `None` (see `policy::changed`).
fn fields_changed(fields: &[Field], now: &[i64], last: &[i64], thresholds: &[Option<u32>]) -> bool {
    let value = |field: &Field, raw: i64| (raw != field.ty.missing()).then_some(raw);
    fields.iter().zip(now.iter().zip(last)).zip(thresholds).any(
        |((field, (&now, &last)), &threshold)| {
            policy::changed(value(field, last), value(field, now), threshold)
        },
    )
}

/// One value of a section, as the decoder and Home Assistant need it.
/// `cargo xtask schemas` exports these to `schemas.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// The field's name, for example `voltage`. `nodes.toml` uses it for
    /// threshold overrides, the decoder as the key in the state JSON.
    pub key: &'static str,
    pub ty: Type,
    /// The decoder shows raw / `divisor`. An integer, so that no floats are
    /// needed here, and JS prints exact values (185 / 50 = 3.7).
    pub divisor: u32,
    /// HA's unit, for example `V`.
    pub unit: Option<&'static str>,
    /// HA's device class, for example `voltage`.
    pub device_class: Option<&'static str>,
    /// HA's state class, for example `measurement`.
    pub state_class: Option<&'static str>,
    /// The default threshold in wire units: a change by more than this is
    /// worth a packet. `None`: the field never triggers a packet and only
    /// rides along.
    pub threshold: Option<u32>,
    /// Empty for a plain number. Otherwise the field is a set of on/off
    /// flags in an unsigned type: the decoder shows one `binary_sensor` per
    /// bit, and not the number itself. The threshold still applies to the
    /// whole number, so 0 sends a packet when any flag changes. Only fixed
    /// fields can have bits, not those of a repeated group.
    pub bits: &'static [Bit],
}

impl Field {
    /// A plain number: no unit, no classes, no threshold and no bits. The
    /// `with_*` methods add them, so a section's `FIELDS` stay short.
    pub const fn new(key: &'static str, ty: Type, divisor: u32) -> Self {
        Self {
            key,
            ty,
            divisor,
            unit: None,
            device_class: None,
            state_class: None,
            threshold: None,
            bits: &[],
        }
    }

    pub const fn with_unit(self, unit: &'static str) -> Self {
        Self {
            unit: Some(unit),
            ..self
        }
    }

    pub const fn with_device_class(self, device_class: &'static str) -> Self {
        Self {
            device_class: Some(device_class),
            ..self
        }
    }

    pub const fn with_state_class(self, state_class: &'static str) -> Self {
        Self {
            state_class: Some(state_class),
            ..self
        }
    }

    pub const fn with_threshold(self, threshold: u32) -> Self {
        Self {
            threshold: Some(threshold),
            ..self
        }
    }

    pub const fn with_bits(self, bits: &'static [Bit]) -> Self {
        Self { bits, ..self }
    }
}

/// One on/off flag inside a field: bit `bit` of its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bit {
    /// The flag's name, for example `error`. The decoder uses it as the key
    /// in the state JSON, in place of the field's key.
    pub key: &'static str,
    /// 0 is the lowest bit.
    pub bit: u8,
    /// HA's device class for binary sensors, for example `problem`.
    pub device_class: Option<&'static str>,
}

/// A repeated group at the end of a section: entries of a key and some
/// fields, one after the other until the packet ends. There's no count
/// field, so a section with a group must be the packet's last, and a node
/// has at most one such source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    /// The name of the key that tells the entries apart, for example
    /// `sensor_id`. Entries are sorted by it, and each key comes once.
    pub key: &'static str,
    /// How the key is stored on the wire. The decoder and HA show it in hex.
    pub key_ty: Type,
    /// The fields of each entry, in wire order after the key.
    pub fields: &'static [Field],
}

/// The data of one source, as it goes on the wire.
pub trait Section {
    /// Picks the section's schema. Each source has its own kind, and numbers
    /// are never reused.
    const KIND: u8;

    /// The section's fixed fields, in wire order.
    const FIELDS: &'static [Field];

    /// The repeated group after `FIELDS`, if the section has one.
    const GROUP: Option<Group> = None;

    /// How many thresholds `changed` takes: one per field of `FIELDS`, then
    /// one per field of `GROUP`.
    const THRESHOLDS: usize = Self::FIELDS.len()
        + match Self::GROUP {
            Some(group) => group.fields.len(),
            None => 0,
        };

    /// Appends the section body to `out`. Fails if it doesn't fit.
    fn encode(&self, out: &mut Bytes) -> Result<(), CapacityError>;

    /// Whether any field changed since `last` by more than its threshold
    /// (see `policy::changed`). `thresholds` has one entry per field of
    /// `FIELDS`, then one per field of `GROUP`, in the same order.
    fn changed(&self, last: &Self, thresholds: &[Option<u32>]) -> bool;
}

/// A section doesn't fit into the packet's 255 bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct TooLong;

/// One packet: the node ID, then one section per source.
pub struct Packet {
    bytes: Bytes,
}

impl Packet {
    /// Starts a packet with the node ID and no sections yet.
    pub fn new(node_id: u8) -> Self {
        let mut bytes = Bytes::new();
        // Can't fail: the packet is still empty.
        bytes.push(node_id).unwrap();
        Self { bytes }
    }

    /// Appends `[kind] [body]`. If the section doesn't fit, the packet stays
    /// as it was.
    pub fn push<S: Section>(&mut self, section: &S) -> Result<(), TooLong> {
        let len = self.bytes.len();
        let fits = self.bytes.push(S::KIND).is_ok() && section.encode(&mut self.bytes).is_ok();
        if fits {
            Ok(())
        } else {
            self.bytes.truncate(len);
            Err(TooLong)
        }
    }

    /// The finished packet, ready to send.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Checks the rules every section's fields follow, for each section's tests.
#[cfg(test)]
pub(crate) fn assert_valid_fields(fields: &[Field]) {
    // The keys in the state JSON: each field's key, or its bits' keys.
    let mut keys = std::vec::Vec::new();
    for field in fields {
        if field.bits.is_empty() {
            keys.push(field.key);
            continue;
        }
        let key = field.key;
        assert!(
            matches!(field.ty, Type::U8 | Type::U16 | Type::U32),
            "{key}: bits need an unsigned type"
        );
        assert_eq!(field.divisor, 1, "{key}: bits need divisor 1");
        assert_eq!(field.unit, None, "{key}: bits have no unit");
        assert_eq!(
            field.device_class, None,
            "{key}: bits have their own classes"
        );
        assert_eq!(field.state_class, None, "{key}: bits have no state class");
        let mut seen = std::vec::Vec::new();
        for bit in field.bits {
            assert!(
                usize::from(bit.bit) < 8 * field.ty.size(),
                "{key}.{}: bit {} doesn't fit",
                bit.key,
                bit.bit
            );
            assert!(!seen.contains(&bit.bit), "{key}: bit {} twice", bit.bit);
            seen.push(bit.bit);
            keys.push(bit.key);
        }
    }
    for (i, key) in keys.iter().enumerate() {
        assert!(!keys[..i].contains(key), "key `{key}` twice");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_follow_the_field_rules() {
        assert_valid_fields(Battery::FIELDS);
        assert_valid_fields(Eder::FIELDS);
        assert_valid_fields(Pyromat::FIELDS);
        assert_valid_fields(Heatmeter::FIELDS);
        assert_valid_fields(<Ds18b20>::FIELDS);
        let group = <Ds18b20>::GROUP.unwrap();
        assert_valid_fields(group.fields);
        assert!(group.fields.iter().all(|field| field.bits.is_empty()));
    }

    #[test]
    #[should_panic(expected = "key `b` twice")]
    fn a_bit_key_may_not_repeat_a_field_key() {
        let plain = |key| Field {
            key,
            ty: Type::U8,
            divisor: 1,
            unit: None,
            device_class: None,
            state_class: None,
            threshold: None,
            bits: &[],
        };
        let flags = Field {
            key: "flags",
            bits: &[Bit {
                key: "b",
                bit: 0,
                device_class: None,
            }],
            ..plain("flags")
        };
        assert_valid_fields(&[plain("a"), flags, plain("b")]);
    }

    #[test]
    #[should_panic(expected = "bit 8 doesn't fit")]
    fn bits_must_fit_the_type() {
        assert_valid_fields(&[Field {
            key: "flags",
            ty: Type::U8,
            divisor: 1,
            unit: None,
            device_class: None,
            state_class: None,
            threshold: Some(0),
            bits: &[Bit {
                key: "high",
                bit: 8,
                device_class: None,
            }],
        }]);
    }

    /// A test-only section of kind `KIND`. `Fill(len, value)` has a body of
    /// `len` bytes, all set to `value`. It has no fields, so it never changes.
    struct Fill<const KIND: u8>(usize, u8);

    impl<const KIND: u8> Section for Fill<KIND> {
        const KIND: u8 = KIND;
        const FIELDS: &'static [Field] = &[];

        fn encode(&self, out: &mut Bytes) -> Result<(), CapacityError> {
            out.extend_from_slice(&vec![self.1; self.0])
        }

        fn changed(&self, _last: &Self, _thresholds: &[Option<u32>]) -> bool {
            false
        }
    }

    #[test]
    fn type_sizes() {
        assert_eq!(Type::U8.size(), size_of::<u8>());
        assert_eq!(Type::I8.size(), size_of::<i8>());
        assert_eq!(Type::U16.size(), size_of::<u16>());
        assert_eq!(Type::I16.size(), size_of::<i16>());
        assert_eq!(Type::U32.size(), size_of::<u32>());
        assert_eq!(Type::I32.size(), size_of::<i32>());
    }

    #[test]
    fn missing_values() {
        assert_eq!(Type::U8.missing(), 0xFF);
        assert_eq!(Type::I8.missing(), -0x80);
        assert_eq!(Type::U16.missing(), 0xFFFF);
        assert_eq!(Type::I16.missing(), -0x8000);
        assert_eq!(Type::U32.missing(), 0xFFFF_FFFF);
        assert_eq!(Type::I32.missing(), -0x8000_0000);
    }

    #[test]
    fn write_is_little_endian() {
        let written = |ty: Type, value: i64| {
            let mut out = Bytes::new();
            ty.write(value, &mut out).unwrap();
            out
        };
        assert_eq!(written(Type::U8, 0xAB), [0xAB]);
        assert_eq!(written(Type::I8, -2), [0xFE]);
        assert_eq!(written(Type::U16, 0x1234), [0x34, 0x12]);
        assert_eq!(written(Type::I16, -0x8000), [0x00, 0x80]);
        assert_eq!(written(Type::U32, 0xFFFF_FFFF), [0xFF; 4]);
        assert_eq!(written(Type::I32, -2), [0xFE, 0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn fields_changed_treats_the_missing_value_as_none() {
        let fields = [
            Field::new("a", Type::I16, 1).with_threshold(5),
            Field::new("b", Type::U8, 1),
        ];
        let thresholds = [Some(5), None];
        let missing = Type::I16.missing();
        // Within the threshold, and a field without one.
        assert!(!fields_changed(
            &fields,
            &[105, 0],
            &[100, 200],
            &thresholds
        ));
        assert!(fields_changed(&fields, &[106, 0], &[100, 0], &thresholds));
        // Missing <-> there is a change, even though -32768 is far from 0
        // only as a number.
        assert!(fields_changed(&fields, &[missing, 0], &[0, 0], &thresholds));
        assert!(fields_changed(&fields, &[0, 0], &[missing, 0], &thresholds));
        assert!(!fields_changed(
            &fields,
            &[missing, 0],
            &[missing, 0],
            &thresholds
        ));
    }

    #[test]
    fn threshold_counts() {
        assert_eq!(Fill::<0xF0>::THRESHOLDS, 0);
        assert_eq!(Battery::THRESHOLDS, 1);
        assert_eq!(Eder::THRESHOLDS, 18);
        assert_eq!(Heatmeter::THRESHOLDS, 8);
        // No fixed fields, one group field.
        assert_eq!(<Ds18b20>::THRESHOLDS, 1);
    }

    #[test]
    fn one_section() {
        let mut packet = Packet::new(100);
        packet.push(&Fill::<0xF0>(2, 0xAB)).unwrap();
        assert_eq!(packet.as_bytes(), [100, 0xF0, 0xAB, 0xAB]);
    }

    #[test]
    fn two_sections() {
        let mut packet = Packet::new(100);
        packet.push(&Fill::<0xF0>(1, 0x11)).unwrap();
        packet.push(&Fill::<0xF1>(2, 0x22)).unwrap();
        assert_eq!(packet.as_bytes(), [100, 0xF0, 0x11, 0xF1, 0x22, 0x22]);
    }

    #[test]
    fn fills_up_to_255_bytes() {
        let mut packet = Packet::new(100);
        // node_id + kind + 253 bytes of body = 255 bytes.
        packet.push(&Fill::<0xF0>(253, 0)).unwrap();
        assert_eq!(packet.as_bytes().len(), 255);

        // Not even the kind byte fits now.
        assert_eq!(packet.push(&Fill::<0xF1>(0, 0)), Err(TooLong));
        assert_eq!(packet.as_bytes().len(), 255);
    }

    #[test]
    fn too_long_section_leaves_packet_unchanged() {
        let mut packet = Packet::new(100);
        packet.push(&Fill::<0xF0>(1, 0x11)).unwrap();
        assert_eq!(packet.push(&Fill::<0xF1>(253, 0x22)), Err(TooLong));
        assert_eq!(packet.as_bytes(), [100, 0xF0, 0x11]);
    }
}
