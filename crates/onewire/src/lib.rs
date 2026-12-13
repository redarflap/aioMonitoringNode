//! The 1-Wire bus: bits, bytes, CRC8, ROM codes and the ROM commands.
//!
//! Knows nothing about the devices on the bus: each device type gets its own
//! crate on top (`ds18b20`). No alloc, no floats and no `core::fmt`, so it
//! also runs on the LP core.
#![cfg_attr(not(test), no_std)]

/// Selects one device by its ROM code.
const MATCH_ROM: u8 = 0x55;
/// Selects every device on the bus.
const SKIP_ROM: u8 = 0xCC;

/// A 1-Wire bus master at standard speed. The implementation owns the timing;
/// everything above it works with these three calls.
///
/// Maxim AN126's recommended timings, in µs:
/// - reset: low 480, release, sample presence at 70, wait 410 more;
/// - write 1: low 6, release for 64; write 0: low 60, release for 10;
/// - read: low 6, release, sample at 9 after the release, wait 55 more.
///
/// Every slot must keep its timing, so an implementation that can be
/// interrupted runs each slot inside a critical section.
pub trait Bus {
    /// Sends a reset pulse. Returns whether any device answered with a
    /// presence pulse.
    fn reset(&mut self) -> bool;

    /// Writes one bit.
    fn write_bit(&mut self, bit: bool);

    /// Reads one bit. A bus without devices reads 1, through its pull-up.
    fn read_bit(&mut self) -> bool;

    /// Writes one byte, least significant bit first.
    fn write_byte(&mut self, byte: u8) {
        for i in 0..8 {
            self.write_bit(byte >> i & 1 == 1);
        }
    }

    /// Reads one byte, least significant bit first.
    fn read_byte(&mut self) -> u8 {
        let mut byte = 0;
        for i in 0..8 {
            if self.read_bit() {
                byte |= 1 << i;
            }
        }
        byte
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_byte(byte);
        }
    }

    fn read_bytes(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            *byte = self.read_byte();
        }
    }
}

/// Maxim's 1-Wire CRC8 (x⁸ + x⁵ + x⁴ + 1, as in AN27), bit by bit: slower
/// than a table, but 256 bytes smaller, which matters on the LP core.
///
/// Over data that ends with its own CRC, the result is 0.
pub fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0;
    for &byte in bytes {
        let mut byte = byte;
        for _ in 0..8 {
            let mix = (crc ^ byte) & 1;
            crc >>= 1;
            if mix == 1 {
                crc ^= 0x8C; // the polynomial, bit-reversed
            }
            byte >>= 1;
        }
    }
    crc
}

/// A device's 64-bit ROM code: family code, 48-bit serial number, CRC8.
/// Stored in wire order, family code first.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Rom([u8; 8]);

impl Rom {
    /// Checks the ROM code as read from the bus: its CRC must match, and the
    /// family code can't be 0x00 or 0xFF. No device has those, but a shorted
    /// or empty bus reads them (all `00` even has a valid CRC).
    pub fn new(bytes: [u8; 8]) -> Option<Self> {
        let family = bytes[0];
        let valid = crc8(&bytes) == 0 && family != 0x00 && family != 0xFF;
        valid.then_some(Self(bytes))
    }

    /// The ROM code in wire order, family code first.
    pub fn bytes(&self) -> [u8; 8] {
        self.0
    }

    /// The device type, for example 0x28 for a DS18B20.
    pub fn family(&self) -> u8 {
        self.0[0]
    }

    /// The 48-bit serial number, least significant byte first.
    pub fn serial(&self) -> [u8; 6] {
        let mut serial = [0; 6];
        serial.copy_from_slice(&self.0[1..7]);
        serial
    }
}

/// No device answered the reset pulse.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct NoPresence;

/// Reset, then Skip-ROM: the next function command goes to every device on
/// the bus. Don't use it before a command that makes devices answer: their
/// answers would collide.
pub fn skip_rom(bus: &mut impl Bus) -> Result<(), NoPresence> {
    if !bus.reset() {
        return Err(NoPresence);
    }
    bus.write_byte(SKIP_ROM);
    Ok(())
}

/// Reset, then Match-ROM: the next function command goes only to the device
/// with `rom`. If that device is gone but others are present, this still
/// succeeds, and reads return all 1s: check what you read.
pub fn match_rom(bus: &mut impl Bus, rom: &Rom) -> Result<(), NoPresence> {
    if !bus.reset() {
        return Err(NoPresence);
    }
    bus.write_byte(MATCH_ROM);
    bus.write_bytes(&rom.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Logs what the master does, and plays back queued bits on reads.
    #[derive(Default)]
    struct Recorder {
        present: bool,
        /// One entry per reset: the bits written after it.
        written: Vec<Vec<bool>>,
        to_read: VecDeque<bool>,
    }

    impl Bus for Recorder {
        fn reset(&mut self) -> bool {
            self.written.push(Vec::new());
            self.present
        }

        fn write_bit(&mut self, bit: bool) {
            self.written
                .last_mut()
                .expect("write before reset")
                .push(bit);
        }

        fn read_bit(&mut self) -> bool {
            // An empty queue reads like a bus without devices.
            self.to_read.pop_front().unwrap_or(true)
        }
    }

    impl Recorder {
        fn present() -> Self {
            Self {
                present: true,
                ..Self::default()
            }
        }

        /// Queues `bytes` to be read, least significant bit first.
        fn queue(&mut self, bytes: &[u8]) {
            for &byte in bytes {
                for i in 0..8 {
                    self.to_read.push_back(byte >> i & 1 == 1);
                }
            }
        }

        /// The bytes written after each reset.
        fn written_bytes(&self) -> Vec<Vec<u8>> {
            let to_bytes = |bits: &Vec<bool>| {
                assert_eq!(bits.len() % 8, 0, "not whole bytes");
                bits.chunks(8)
                    .map(|bits| (0..8).filter(|&i| bits[i]).map(|i| 1 << i).sum())
                    .collect()
            };
            self.written.iter().map(to_bytes).collect()
        }
    }

    /// Maxim AN27's example ROM code: family 0x02, serial 0x00000001B81C,
    /// CRC 0xA2.
    const AN27_ROM: [u8; 8] = [0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA2];

    // Bytes

    /// 0xA1 = 0b1010_0001, least significant bit first.
    const A1_BITS: [u8; 8] = [1, 0, 0, 0, 0, 1, 0, 1];

    #[test]
    fn writes_lsb_first() {
        let mut bus = Recorder::present();
        bus.reset();
        bus.write_byte(0xA1);
        let bits: Vec<u8> = bus.written[0].iter().map(|&bit| bit as u8).collect();
        assert_eq!(bits, A1_BITS);
    }

    #[test]
    fn reads_lsb_first() {
        let mut bus = Recorder::present();
        bus.to_read = A1_BITS.iter().map(|&bit| bit == 1).collect();
        assert_eq!(bus.read_byte(), 0xA1);
    }

    #[test]
    fn bytes_round_trip() {
        let mut bus = Recorder::present();
        bus.queue(&AN27_ROM);
        let mut read = [0; 8];
        bus.read_bytes(&mut read);
        assert_eq!(read, AN27_ROM);

        bus.reset();
        bus.write_bytes(&AN27_ROM);
        assert_eq!(bus.written_bytes(), [AN27_ROM.to_vec()]);
    }

    #[test]
    fn empty_bus_reads_ones() {
        let mut bus = Recorder::default();
        assert_eq!(bus.read_byte(), 0xFF);
    }

    // CRC8

    #[test]
    fn crc_of_an27_example() {
        assert_eq!(crc8(&AN27_ROM[..7]), 0xA2);
    }

    #[test]
    fn crc_of_ds18b20_scratchpads() {
        // A DS18B20's power-on scratchpad (85.0 °C), and one at 23.125 °C, as
        // read from real sensors. The last byte is their CRC.
        let power_on = [0x50, 0x05, 0x4B, 0x46, 0x7F, 0xFF, 0x0C, 0x10, 0x1C];
        let at_23 = [0x72, 0x01, 0x4B, 0x46, 0x7F, 0xFF, 0x0E, 0x10, 0x57];
        assert_eq!(crc8(&power_on[..8]), 0x1C);
        assert_eq!(crc8(&at_23[..8]), 0x57);
    }

    #[test]
    fn crc_over_data_and_crc_is_zero() {
        assert_eq!(crc8(&AN27_ROM), 0);
        assert_eq!(crc8(&[]), 0);
    }

    #[test]
    fn crc_catches_one_flipped_bit() {
        for byte in 0..8 {
            for bit in 0..8 {
                let mut rom = AN27_ROM;
                rom[byte] ^= 1 << bit;
                assert_ne!(crc8(&rom), 0, "byte {byte}, bit {bit}");
            }
        }
    }

    // Rom

    #[test]
    fn rom_parts() {
        let rom = Rom::new(AN27_ROM).unwrap();
        assert_eq!(rom.bytes(), AN27_ROM);
        assert_eq!(rom.family(), 0x02);
        assert_eq!(rom.serial(), [0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn rom_with_wrong_crc_is_rejected() {
        let mut bytes = AN27_ROM;
        bytes[7] ^= 0x01;
        assert_eq!(Rom::new(bytes), None);
    }

    #[test]
    fn shorted_or_empty_bus_is_no_rom() {
        // All 00 has a valid CRC, so the family code check must catch it.
        assert_eq!(crc8(&[0; 8]), 0);
        assert_eq!(Rom::new([0; 8]), None);
        assert_eq!(Rom::new([0xFF; 8]), None);
    }

    // ROM commands

    #[test]
    fn skip_rom_sends_cc() {
        let mut bus = Recorder::present();
        assert_eq!(skip_rom(&mut bus), Ok(()));
        assert_eq!(bus.written_bytes(), [vec![0xCC]]);
    }

    #[test]
    fn match_rom_sends_55_and_the_rom() {
        let mut bus = Recorder::present();
        let rom = Rom::new(AN27_ROM).unwrap();
        assert_eq!(match_rom(&mut bus, &rom), Ok(()));
        let mut expected = vec![0x55];
        expected.extend(AN27_ROM);
        assert_eq!(bus.written_bytes(), [expected]);
    }

    #[test]
    fn without_presence_nothing_is_sent() {
        let mut bus = Recorder::default();
        let rom = Rom::new(AN27_ROM).unwrap();
        assert_eq!(skip_rom(&mut bus), Err(NoPresence));
        assert_eq!(match_rom(&mut bus, &rom), Err(NoPresence));
        // Two resets, and no bits after either.
        assert_eq!(bus.written_bytes(), [vec![], vec![]]);
    }
}
