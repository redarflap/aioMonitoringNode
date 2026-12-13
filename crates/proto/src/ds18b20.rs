//! Kind 1: DS18B20 temperatures, one entry per sensor.

use heapless::{CapacityError, Vec};

use crate::{Bytes, Field, Group, MAX_PACKET_LEN, Section, Type};

/// One sensor's temperature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// See `ds18b20::sensor_id`.
    pub sensor_id: u16,
    /// Raw, in 1/16 °C, as the sensor reports it.
    pub temp: i16,
}

/// Why [`Ds18b20::insert`] didn't take a reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertError {
    /// A reading with this `sensor_id` is already in. It stays, the new one
    /// is dropped.
    Duplicate,
    /// No room left: more readings than the section has room for.
    Full,
}

/// The most readings a packet can carry: node ID and kind take 2 of its 255
/// bytes, each reading 4.
const FULL_PACKET: usize = (MAX_PACKET_LEN - 2) / 4;

/// The temperatures of every sensor that gave a valid reading, sorted by
/// `sensor_id`, each `sensor_id` once. Sensors without a valid reading are
/// left out.
///
/// It has room for `N` readings: by default as many as a packet can carry.
/// A node with fewer sensors picks a smaller `N`, so that each copy is small.
/// Plain `Ds18b20` is the default; write `<Ds18b20>::KIND` for its constants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ds18b20<const N: usize = FULL_PACKET> {
    readings: Vec<Reading, N>,
}

impl<const N: usize> Ds18b20<N> {
    /// How many readings it has room for. `<Ds18b20>::CAPACITY` is the most a
    /// packet can carry.
    pub const CAPACITY: usize = N;

    /// No readings yet.
    pub const fn new() -> Self {
        Self {
            readings: Vec::new(),
        }
    }

    /// Adds a reading at its sorted place. A second reading with the same
    /// `sensor_id` is dropped, so the first one wins.
    pub fn insert(&mut self, sensor_id: u16, temp: i16) -> Result<(), InsertError> {
        match self
            .readings
            .binary_search_by_key(&sensor_id, |reading| reading.sensor_id)
        {
            Ok(_) => Err(InsertError::Duplicate),
            Err(at) => self
                .readings
                .insert(at, Reading { sensor_id, temp })
                .map_err(|_| InsertError::Full),
        }
    }

    /// The readings, sorted by `sensor_id`.
    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }
}

impl<const N: usize> Section for Ds18b20<N> {
    const KIND: u8 = 1;

    /// Only the repeated group.
    const FIELDS: &'static [Field] = &[];

    /// The raw value is 1/16 °C. The default threshold 7 means "at least
    /// 8/16 = 0.5 °C", like the legacy `MIN_CHANGE` of 8.
    const GROUP: Option<Group> = Some(Group {
        key: "sensor_id",
        key_ty: Type::U16,
        fields: &[Field {
            key: "temp",
            ty: Type::I16,
            divisor: 16,
            unit: Some("°C"),
            device_class: Some("temperature"),
            state_class: Some("measurement"),
            threshold: Some(7),
            bits: &[],
        }],
    });

    fn encode(&self, out: &mut Bytes) -> Result<(), CapacityError> {
        for reading in &self.readings {
            out.extend_from_slice(&reading.sensor_id.to_le_bytes())?;
            out.extend_from_slice(&reading.temp.to_le_bytes())?;
        }
        Ok(())
    }

    /// A sensor that appears or disappears is always a change. Otherwise each
    /// `temp` is compared with its threshold.
    fn changed(&self, last: &Self, thresholds: &[Option<u32>]) -> bool {
        // Both lists are sorted and have each `sensor_id` once. So they hold
        // the same sensors exactly when they match entry by entry.
        if self.readings.len() != last.readings.len() {
            return true;
        }
        self.readings.iter().zip(&last.readings).any(|(now, last)| {
            now.sensor_id != last.sensor_id
                || policy::changed(
                    Some(i64::from(last.temp)),
                    Some(i64::from(now.temp)),
                    thresholds[0],
                )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Battery, Packet};

    /// A section with these `(sensor_id, temp)` readings, inserted in this
    /// order.
    fn ds(readings: &[(u16, i16)]) -> Ds18b20 {
        let mut section = Ds18b20::new();
        for &(sensor_id, temp) in readings {
            section.insert(sensor_id, temp).unwrap();
        }
        section
    }

    /// The body bytes of `section`.
    fn body(section: &Ds18b20) -> Bytes {
        let mut out = Bytes::new();
        section.encode(&mut out).unwrap();
        out
    }

    const DEFAULT: [Option<u32>; 1] = [Some(7)];

    #[test]
    fn golden_bytes() {
        // 21.5 °C = 344/16 = 0x0158; −10.125 °C = −162/16 = 0xFF5E.
        let section = ds(&[(0x3FA2, 344), (0x0001, -162)]);
        assert_eq!(
            body(&section),
            [
                0x01, 0x00, 0x5E, 0xFF, // sensor 0001: −10.125 °C
                0xA2, 0x3F, 0x58, 0x01, // sensor 3fa2: 21.5 °C
            ]
        );
    }

    #[test]
    fn no_readings_is_an_empty_body() {
        assert_eq!(body(&Ds18b20::new()), []);
    }

    #[test]
    fn schema() {
        assert_eq!(<Ds18b20>::KIND, 1);
        assert!(<Ds18b20>::FIELDS.is_empty());
        let group = <Ds18b20>::GROUP.unwrap();
        assert_eq!(group.key, "sensor_id");
        assert_eq!(group.key_ty, Type::U16);
        assert_eq!(group.fields.len(), 1);
        let temp = group.fields[0];
        assert_eq!(temp.key, "temp");
        assert_eq!(temp.ty, Type::I16);
        assert_eq!(temp.divisor, 16);
        assert_eq!(temp.unit, Some("°C"));
        assert_eq!(temp.threshold, Some(7));
    }

    #[test]
    fn body_matches_group() {
        // So the schema and the encoder can't drift apart.
        let group = <Ds18b20>::GROUP.unwrap();
        let entry: usize =
            group.key_ty.size() + group.fields.iter().map(|f| f.ty.size()).sum::<usize>();
        let section = ds(&[(1, 0), (2, 0), (3, 0)]);
        assert_eq!(body(&section).len(), 3 * entry);
    }

    #[test]
    fn sorted_by_sensor_id() {
        let section = ds(&[(0x3000, 1), (0x0100, 2), (0xFFFF, 3), (0x0000, 4)]);
        let ids: std::vec::Vec<u16> = section.readings().iter().map(|r| r.sensor_id).collect();
        assert_eq!(ids, [0x0000, 0x0100, 0x3000, 0xFFFF]);
    }

    #[test]
    fn first_of_a_duplicate_wins() {
        let mut section = ds(&[(0x3FA2, 344)]);
        assert_eq!(section.insert(0x3FA2, 400), Err(InsertError::Duplicate));
        assert_eq!(
            section.readings(),
            [Reading {
                sensor_id: 0x3FA2,
                temp: 344
            }]
        );
    }

    #[test]
    fn full_packet() {
        let mut section: Ds18b20 = Ds18b20::new();
        for id in 0..<Ds18b20>::CAPACITY as u16 {
            section.insert(id, 0).unwrap();
        }
        assert_eq!(section.insert(0xFFFF, 0), Err(InsertError::Full));

        // Exactly fills a packet on its own.
        let mut packet = Packet::new(100);
        packet.push(&section).unwrap();
        assert_eq!(packet.as_bytes().len(), 2 + 4 * <Ds18b20>::CAPACITY);
    }

    #[test]
    fn smaller_capacity() {
        let mut small = Ds18b20::<2>::new();
        small.insert(0x3FA2, 344).unwrap();
        small.insert(0x0001, -162).unwrap();
        assert_eq!(small.insert(0x0002, 0), Err(InsertError::Full));
        // The same bytes and policy as the full-size section.
        let full = ds(&[(0x3FA2, 344), (0x0001, -162)]);
        let mut out = Bytes::new();
        small.encode(&mut out).unwrap();
        assert_eq!(out, body(&full));
        assert!(!small.changed(&small.clone(), &DEFAULT));
        assert_eq!(Ds18b20::<2>::CAPACITY, 2);
        assert_eq!(<Ds18b20>::CAPACITY, 63);
    }

    #[test]
    fn after_battery_in_a_packet() {
        let mut packet = Packet::new(100);
        packet.push(&Battery::from_millivolts(3700)).unwrap();
        packet.push(&ds(&[(0x3FA2, 344)])).unwrap();
        assert_eq!(
            packet.as_bytes(),
            [
                0x64, // node 100
                0x04, 0xB9, // battery: 3.7 V
                0x01, 0xA2, 0x3F, 0x58, 0x01, // ds18b20: sensor 3fa2, 21.5 °C
            ]
        );
    }

    #[test]
    fn same_readings_are_no_change() {
        let section = ds(&[(1, 344), (2, -162)]);
        assert!(!section.changed(&section.clone(), &DEFAULT));
        let empty: Ds18b20 = Ds18b20::new();
        assert!(!empty.changed(&empty.clone(), &DEFAULT));
    }

    #[test]
    fn temp_change_above_threshold() {
        let last = ds(&[(1, 344), (2, 100)]);
        // 7/16 °C is not more than the threshold, up or down.
        assert!(!ds(&[(1, 351), (2, 93)]).changed(&last, &DEFAULT));
        // 8/16 °C on one sensor is.
        assert!(ds(&[(1, 344), (2, 108)]).changed(&last, &DEFAULT));
        assert!(ds(&[(1, 336), (2, 100)]).changed(&last, &DEFAULT));
    }

    #[test]
    fn threshold_override() {
        let last = ds(&[(1, 344)]);
        assert!(ds(&[(1, 345)]).changed(&last, &[Some(0)]));
        assert!(!ds(&[(1, 350)]).changed(&last, &[Some(20)]));
    }

    #[test]
    fn sensor_appearing_or_disappearing_is_a_change() {
        let one = ds(&[(1, 344)]);
        let two = ds(&[(1, 344), (2, 344)]);
        assert!(two.changed(&one, &DEFAULT)); // appears
        assert!(one.changed(&two, &DEFAULT)); // disappears
        assert!(Ds18b20::new().changed(&one, &DEFAULT)); // the last one goes
        // Same count, but another sensor.
        assert!(ds(&[(1, 344), (3, 344)]).changed(&two, &DEFAULT));
        // Even when temps alone could never trigger a packet.
        assert!(two.changed(&one, &[None]));
    }

    #[test]
    fn no_threshold_temps_never_change() {
        let last = ds(&[(1, 0)]);
        assert!(!ds(&[(1, 2000)]).changed(&last, &[None]));
    }
}
