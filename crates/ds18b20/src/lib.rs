//! The DS18B20 temperature sensor, on top of `onewire`.
//!
//! One poll: [`start_conversion`] on every bus, wait [`CONVERSION_MS`], then
//! [`Sensor::read`] for each known sensor. No alloc, no floats and no
//! `core::fmt`, so it also runs on the LP core.
//!
//! The sensors need their VDD pin wired (3 wires). Parasite power would need
//! a strong pull-up during the conversion, which the bus doesn't drive.
#![cfg_attr(not(test), no_std)]

use onewire::{Bus, NoPresence, Rom};

/// The family code of a DS18B20.
pub const FAMILY: u8 = 0x28;

/// How long a conversion takes at 12-bit resolution, the factory setting.
pub const CONVERSION_MS: u32 = 750;

/// Starts a temperature conversion.
const CONVERT_T: u8 = 0x44;
/// Reads the 9 scratchpad bytes: temperature (2), alarm limits (2),
/// configuration, 3 reserved, CRC8.
const READ_SCRATCHPAD: u8 = 0xBE;

/// Temperatures are in 1/16 °C. The sensor's range is −55..125 °C.
const MIN_TEMP: i16 = -55 * 16;
const MAX_TEMP: i16 = 125 * 16;
/// What the scratchpad holds after power-on, before the first conversion:
/// 85.0 °C.
const POWER_ON_TEMP: i16 = 85 * 16;

/// The sensor's ID in packets, logs and HA: its 48-bit serial number folded
/// to 16 bits, the XOR of its three little-endian `u16`s.
pub fn sensor_id(rom: &Rom) -> u16 {
    let s = rom.serial();
    u16::from_le_bytes([s[0], s[1]])
        ^ u16::from_le_bytes([s[2], s[3]])
        ^ u16::from_le_bytes([s[4], s[5]])
}

/// Starts a conversion on every sensor of the bus at once: Skip-ROM, then
/// Convert-T. Read them after [`CONVERSION_MS`]. Other device types on the
/// bus get the Convert-T too.
pub fn start_conversion(bus: &mut impl Bus) -> Result<(), NoPresence> {
    onewire::skip_rom(bus)?;
    bus.write_byte(CONVERT_T);
    Ok(())
}

/// Why a sensor gave no temperature.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum ReadError {
    /// No device answered the reset pulse: the bus is empty or broken.
    NoPresence,
    /// The scratchpad read all 1s: the sensor didn't answer. It's unplugged,
    /// while other devices are still on the bus.
    NoAnswer,
    /// The scratchpad read all 0s, which passes the CRC: the line is stuck
    /// low, for example shorted to ground.
    Shorted,
    /// The CRC doesn't match: a bit was misread.
    BadCrc,
    /// The temperature is outside −55..125 °C.
    OutOfRange,
    /// 85.0 °C right after a failed read: the power-on value of a sensor
    /// that was plugged back in after the conversion started. Skipped once.
    PowerOn,
}

impl From<NoPresence> for ReadError {
    fn from(_: NoPresence) -> Self {
        Self::NoPresence
    }
}

/// A DS18B20 found by the ROM search, and whether its last read worked.
#[derive(Clone, Copy)]
pub struct Sensor {
    rom: Rom,
    /// Whether the last read gave a temperature (or was skipped as
    /// [`ReadError::PowerOn`]).
    answered: bool,
}

impl Sensor {
    /// The sensor with this ROM code, or `None` if it isn't a DS18B20.
    pub fn new(rom: Rom) -> Option<Self> {
        // The search just found it, so it counts as having answered.
        (rom.family() == FAMILY).then_some(Self {
            rom,
            answered: true,
        })
    }

    pub fn rom(&self) -> &Rom {
        &self.rom
    }

    /// See [`sensor_id`].
    pub fn id(&self) -> u16 {
        sensor_id(&self.rom)
    }

    /// Reads the result of the last conversion, in 1/16 °C: Match-ROM, then
    /// Read-Scratchpad. A temperature counts only if the CRC is OK and it's
    /// within −55..125 °C.
    pub fn read(&mut self, bus: &mut impl Bus) -> Result<i16, ReadError> {
        let result = match read_scratchpad(bus, &self.rom) {
            // A sensor that just came back may have missed the Convert-T.
            // A real 85.0 °C only goes out one poll later.
            Ok(POWER_ON_TEMP) if !self.answered => Err(ReadError::PowerOn),
            other => other,
        };
        self.answered = matches!(result, Ok(_) | Err(ReadError::PowerOn));
        result
    }
}

/// Reads and checks the scratchpad, without the power-on rule.
fn read_scratchpad(bus: &mut impl Bus, rom: &Rom) -> Result<i16, ReadError> {
    onewire::match_rom(bus, rom)?;
    bus.write_byte(READ_SCRATCHPAD);
    let mut scratchpad = [0; 9];
    bus.read_bytes(&mut scratchpad);

    if scratchpad == [0xFF; 9] {
        return Err(ReadError::NoAnswer);
    }
    if scratchpad == [0x00; 9] {
        return Err(ReadError::Shorted);
    }
    if onewire::crc8(&scratchpad) != 0 {
        return Err(ReadError::BadCrc);
    }
    let temp = i16::from_le_bytes([scratchpad[0], scratchpad[1]]);
    if !(MIN_TEMP..=MAX_TEMP).contains(&temp) {
        return Err(ReadError::OutOfRange);
    }
    Ok(temp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use onewire::crc8;
    use std::collections::VecDeque;

    /// A scratchpad as a DS18B20 sends it at 12-bit resolution, with the
    /// temperature word `temp` (least significant byte first) and its CRC.
    fn scratchpad(temp: [u8; 2]) -> [u8; 9] {
        let mut bytes = [temp[0], temp[1], 0x4B, 0x46, 0x7F, 0xFF, 0x0C, 0x10, 0];
        bytes[8] = crc8(&bytes[..8]);
        bytes
    }

    /// One DS18B20 on the fake bus.
    struct FakeSensor {
        rom: [u8; 8],
        /// What it measures, in 1/16 °C. A Convert-T copies it into the
        /// scratchpad.
        temp: i16,
        scratchpad: [u8; 9],
    }

    impl FakeSensor {
        /// A sensor that has just been powered up: its scratchpad holds
        /// 85.0 °C until the first Convert-T.
        fn new(rom: [u8; 8], temp: i16) -> Self {
            Self {
                rom,
                temp,
                scratchpad: scratchpad(POWER_ON_TEMP.to_le_bytes()),
            }
        }
    }

    /// DS18B20s on one bus, acting on the master's commands like real ones.
    /// Logs what the master writes.
    #[derive(Default)]
    struct FakeBus {
        sensors: Vec<FakeSensor>,
        /// The line is stuck low.
        shorted: bool,
        /// One entry per reset: the bytes written after it.
        written: Vec<Vec<u8>>,
        /// The bits of the byte being written.
        bits: Vec<bool>,
        /// The scratchpad bits the selected sensor still has to send.
        to_read: VecDeque<bool>,
    }

    impl FakeBus {
        fn new(sensors: Vec<FakeSensor>) -> Self {
            Self {
                sensors,
                ..Self::default()
            }
        }

        /// Acts on the bytes written since the last reset, once they form a
        /// command.
        fn act(&mut self) {
            match self.written.last().unwrap().as_slice() {
                [0xCC, 0x44] => {
                    for sensor in &mut self.sensors {
                        sensor.scratchpad = scratchpad(sensor.temp.to_le_bytes());
                    }
                }
                [0x55, rom @ .., 0xBE] if rom.len() == 8 => {
                    // No match: nobody sends, and the master reads 1s.
                    if let Some(sensor) = self.sensors.iter().find(|s| s.rom == rom) {
                        self.to_read = sensor
                            .scratchpad
                            .iter()
                            .flat_map(|byte| (0..8).map(move |i| byte >> i & 1 == 1))
                            .collect();
                    }
                }
                _ => {}
            }
        }
    }

    impl Bus for FakeBus {
        fn reset(&mut self) -> bool {
            self.written.push(Vec::new());
            self.bits.clear();
            self.to_read.clear();
            // A line stuck low looks like a presence pulse.
            self.shorted || !self.sensors.is_empty()
        }

        fn write_bit(&mut self, bit: bool) {
            self.bits.push(bit);
            if self.bits.len() == 8 {
                let byte = (0..8).filter(|&i| self.bits[i]).map(|i| 1 << i).sum();
                self.bits.clear();
                self.written
                    .last_mut()
                    .expect("write before reset")
                    .push(byte);
                self.act();
            }
        }

        fn read_bit(&mut self) -> bool {
            // Without a sensor sending, the pull-up reads 1.
            !self.shorted && self.to_read.pop_front().unwrap_or(true)
        }
    }

    /// A DS18B20's ROM code, with a valid CRC.
    fn rom(serial: [u8; 6]) -> [u8; 8] {
        let mut rom = [FAMILY, 0, 0, 0, 0, 0, 0, 0];
        rom[1..7].copy_from_slice(&serial);
        rom[7] = crc8(&rom[..7]);
        rom
    }

    fn sensor(rom: [u8; 8]) -> Sensor {
        Sensor::new(Rom::new(rom).unwrap()).unwrap()
    }

    /// One poll, like the firmware does it.
    fn poll(bus: &mut FakeBus, sensors: &mut [Sensor]) -> Vec<Result<i16, ReadError>> {
        let _ = start_conversion(bus);
        sensors.iter_mut().map(|sensor| sensor.read(bus)).collect()
    }

    const A: [u8; 6] = [0x6B, 0x13, 0x9D, 0x07, 0x00, 0x00];
    const B: [u8; 6] = [0x3F, 0xA2, 0x51, 0x0C, 0x00, 0x00];

    // sensor_id

    #[test]
    fn sensor_id_folds_the_serial() {
        let id = |serial| sensor_id(&Rom::new(rom(serial)).unwrap());
        // 0x136B ^ 0x079D ^ 0x0000
        assert_eq!(id(A), 0x14F6);
        // 0x3412 ^ 0x7856 ^ 0xBC9A
        assert_eq!(id([0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC]), 0xF0DE);
    }

    #[test]
    fn every_serial_bit_changes_the_id() {
        let id = sensor_id(&Rom::new(rom(A)).unwrap());
        for byte in 0..6 {
            for bit in 0..8 {
                let mut serial = A;
                serial[byte] ^= 1 << bit;
                let other = sensor_id(&Rom::new(rom(serial)).unwrap());
                assert_ne!(other, id, "byte {byte}, bit {bit}");
            }
        }
    }

    #[test]
    fn only_ds18b20s_become_sensors() {
        let mut ds18s20 = rom(A);
        ds18s20[0] = 0x10;
        ds18s20[7] = crc8(&ds18s20[..7]);
        assert!(Sensor::new(Rom::new(ds18s20).unwrap()).is_none());
        assert_eq!(sensor(rom(A)).id(), 0x14F6);
    }

    // Commands

    #[test]
    fn start_conversion_sends_skip_rom_and_convert_t() {
        let mut bus = FakeBus::new(vec![FakeSensor::new(rom(A), 0)]);
        assert!(start_conversion(&mut bus).is_ok());
        assert_eq!(bus.written, [vec![0xCC, 0x44]]);
    }

    #[test]
    fn read_sends_match_rom_and_read_scratchpad() {
        let mut bus = FakeBus::new(vec![FakeSensor::new(rom(A), 0)]);
        let _ = sensor(rom(A)).read(&mut bus);
        let mut expected = vec![0x55];
        expected.extend(rom(A));
        expected.push(0xBE);
        assert_eq!(bus.written, [expected]);
    }

    #[test]
    fn without_presence_nothing_is_sent() {
        let mut bus = FakeBus::default();
        assert!(start_conversion(&mut bus) == Err(NoPresence));
        assert_eq!(sensor(rom(A)).read(&mut bus), Err(ReadError::NoPresence));
        assert_eq!(bus.written, [vec![], vec![]]);
    }

    // Reading

    #[test]
    fn fake_matches_a_real_power_on_scratchpad() {
        let real = [0x50, 0x05, 0x4B, 0x46, 0x7F, 0xFF, 0x0C, 0x10, 0x1C];
        assert_eq!(FakeSensor::new(rom(A), 0).scratchpad, real);
    }

    #[test]
    fn reads_a_real_scratchpad() {
        // Read from a real sensor at 23.125 °C.
        let mut fake = FakeSensor::new(rom(A), 0);
        fake.scratchpad = [0x72, 0x01, 0x4B, 0x46, 0x7F, 0xFF, 0x0E, 0x10, 0x57];
        let mut bus = FakeBus::new(vec![fake]);
        assert_eq!(sensor(rom(A)).read(&mut bus), Ok(370));
    }

    #[test]
    fn reads_the_datasheet_table() {
        // The temperature words from the DS18B20 datasheet, in 1/16 °C.
        let table: [(u16, i16); 10] = [
            (0x07D0, 2000), // +125 °C
            (0x0550, 1360), // +85 °C
            (0x0191, 401),  // +25.0625 °C
            (0x00A2, 162),  // +10.125 °C
            (0x0008, 8),    // +0.5 °C
            (0x0000, 0),    // 0 °C
            (0xFFF8, -8),   // −0.5 °C
            (0xFF5E, -162), // −10.125 °C
            (0xFE6F, -401), // −25.0625 °C
            (0xFC90, -880), // −55 °C
        ];
        for (word, temp) in table {
            let mut fake = FakeSensor::new(rom(A), 0);
            fake.scratchpad = scratchpad(word.to_le_bytes());
            let mut bus = FakeBus::new(vec![fake]);
            assert_eq!(sensor(rom(A)).read(&mut bus), Ok(temp), "{word:#06X}");
        }
    }

    #[test]
    fn reads_each_sensor_after_one_conversion() {
        let mut bus = FakeBus::new(vec![
            FakeSensor::new(rom(A), 344),  // 21.5 °C
            FakeSensor::new(rom(B), -162), // −10.125 °C
        ]);
        let mut sensors = [sensor(rom(A)), sensor(rom(B))];
        assert_eq!(poll(&mut bus, &mut sensors), [Ok(344), Ok(-162)]);
    }

    #[test]
    fn range_is_minus_55_to_125() {
        let read = |temp| {
            let mut bus = FakeBus::new(vec![FakeSensor::new(rom(A), temp)]);
            poll(&mut bus, &mut [sensor(rom(A))])[0]
        };
        assert_eq!(read(-881), Err(ReadError::OutOfRange));
        assert_eq!(read(-880), Ok(-880));
        assert_eq!(read(2000), Ok(2000));
        assert_eq!(read(2001), Err(ReadError::OutOfRange));
        assert_eq!(read(i16::MAX), Err(ReadError::OutOfRange));
    }

    #[test]
    fn unplugged_sensor_is_no_answer() {
        // B is still on the bus, so there is a presence pulse.
        let mut bus = FakeBus::new(vec![FakeSensor::new(rom(B), 0)]);
        assert_eq!(sensor(rom(A)).read(&mut bus), Err(ReadError::NoAnswer));
    }

    #[test]
    fn stuck_low_line_is_shorted() {
        // All 0s passes the CRC, so it needs its own check.
        assert_eq!(crc8(&[0; 9]), 0);
        let mut bus = FakeBus {
            shorted: true,
            ..FakeBus::default()
        };
        assert_eq!(sensor(rom(A)).read(&mut bus), Err(ReadError::Shorted));
    }

    #[test]
    fn misread_bit_is_a_bad_crc() {
        for byte in 0..9 {
            let mut bus = FakeBus::new(vec![FakeSensor::new(rom(A), 344)]);
            let _ = start_conversion(&mut bus);
            bus.sensors[0].scratchpad[byte] ^= 0x04;
            let read = sensor(rom(A)).read(&mut bus);
            assert_eq!(read, Err(ReadError::BadCrc), "byte {byte}");
        }
    }

    // The power-on value

    #[test]
    fn sensor_plugged_back_in_during_a_poll_is_skipped_once() {
        let mut bus = FakeBus::new(vec![
            FakeSensor::new(rom(A), 344), // 21.5 °C
            FakeSensor::new(rom(B), 480), // 30.0 °C
        ]);
        let mut sensors = [sensor(rom(A)), sensor(rom(B))];
        assert_eq!(poll(&mut bus, &mut sensors), [Ok(344), Ok(480)]);

        // B is unplugged.
        let b = bus.sensors.pop().unwrap();
        assert_eq!(
            poll(&mut bus, &mut sensors),
            [Ok(344), Err(ReadError::NoAnswer)]
        );

        // B comes back after the Convert-T, so it reads its power-on value.
        let _ = start_conversion(&mut bus);
        bus.sensors.push(FakeSensor::new(b.rom, b.temp));
        assert_eq!(sensors[0].read(&mut bus), Ok(344));
        assert_eq!(sensors[1].read(&mut bus), Err(ReadError::PowerOn));

        // The next poll converts it.
        assert_eq!(poll(&mut bus, &mut sensors), [Ok(344), Ok(480)]);
    }

    #[test]
    fn real_85_after_a_failed_read_is_one_poll_late() {
        let mut bus = FakeBus::new(vec![FakeSensor::new(rom(A), POWER_ON_TEMP)]);
        let mut sensors = [sensor(rom(A))];
        // Right after the search, 85.0 °C counts.
        assert_eq!(poll(&mut bus, &mut sensors), [Ok(1360)]);

        // One misread bit is enough to miss a poll.
        let _ = start_conversion(&mut bus);
        bus.sensors[0].scratchpad[1] ^= 0x01;
        assert_eq!(sensors[0].read(&mut bus), Err(ReadError::BadCrc));

        assert_eq!(poll(&mut bus, &mut sensors), [Err(ReadError::PowerOn)]);
        assert_eq!(poll(&mut bus, &mut sensors), [Ok(1360)]);
    }

    #[test]
    fn only_exactly_85_is_skipped() {
        let mut bus = FakeBus::new(vec![FakeSensor::new(rom(B), 0)]);
        let mut sensors = [sensor(rom(A))];
        assert_eq!(poll(&mut bus, &mut sensors), [Err(ReadError::NoAnswer)]);

        // A comes back at 85.0625 °C.
        bus.sensors.push(FakeSensor::new(rom(A), POWER_ON_TEMP + 1));
        assert_eq!(poll(&mut bus, &mut sensors), [Ok(1361)]);
    }
}
