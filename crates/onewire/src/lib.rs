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
/// Starts a ROM search pass.
const SEARCH_ROM: u8 = 0xF0;

/// How long the devices get between switching their power on and the first
/// reset pulse, on boards that can switch it. The DS18B20's datasheet gives
/// no time; this leaves plenty for the regulator and long cables.
pub const POWER_UP_MS: u32 = 10;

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

/// Lists the devices on the bus with Search-ROM (Maxim AN187), one per call
/// of `next()`, so the caller can skip families it doesn't want and stop
/// once it has enough. Each call costs one reset, the command byte and 64
/// rounds of read, read, write: about 15 ms.
///
/// The devices come in a fixed order, sorted by their ROM bits as sent on
/// the wire, the first bit first. The search ends after the last device, on
/// a bus without devices, or after the first error; the ROMs found before an
/// error are still good.
pub fn search<B: Bus>(bus: &mut B) -> Search<'_, B> {
    Search {
        bus,
        previous: 0,
        last_zero: None,
        done: false,
    }
}

/// A ROM search in progress; see [`search`].
///
/// One pass walks the ROM code bit by bit. At each bit, every device still
/// in the pass sends its bit, then the bit's complement, and the master
/// writes the bit it picks; devices with the other bit drop out until the
/// next reset. If the master reads 0 twice, devices differ at that bit: a
/// fork. The search takes the 0 side first and comes back for the 1 side in
/// a later pass.
pub struct Search<'a, B> {
    bus: &'a mut B,
    /// The ROM code found last, as a number: bit `i` is the `i`-th bit sent.
    previous: u64,
    /// The last fork where the last pass took the 0 side; the next pass
    /// takes the 1 side there. `None` before the first pass.
    last_zero: Option<u32>,
    done: bool,
}

/// Why a ROM search ended early.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum SearchError {
    /// No device sent a bit: one left the bus during the search, or noise
    /// looked like a presence pulse.
    NoAnswer,
    /// The ROM code has a bad CRC or family code: a bit was misread, or the
    /// bus is shorted to ground.
    BadRom,
}

impl<B: Bus> Iterator for Search<'_, B> {
    type Item = Result<Rom, SearchError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        if !self.bus.reset() {
            // No device on the bus.
            self.done = true;
            return None;
        }
        self.bus.write_byte(SEARCH_ROM);

        let mut rom = 0;
        let mut last_zero = None;
        for i in 0..64 {
            let bit = self.bus.read_bit();
            let complement = self.bus.read_bit();
            let picked = match (bit, complement) {
                (true, true) => {
                    self.done = true;
                    return Some(Err(SearchError::NoAnswer));
                }
                // A fork. Up to the last pass's last 0 side, go the same
                // way as that pass; there, take the 1 side; after it, take
                // the 0 side of every fork.
                (false, false) => {
                    let picked = match self.last_zero {
                        Some(last) if i < last => self.previous >> i & 1 == 1,
                        Some(last) => i == last,
                        None => false,
                    };
                    if !picked {
                        last_zero = Some(i);
                    }
                    picked
                }
                // All devices still in have the same bit here.
                _ => bit,
            };
            self.bus.write_bit(picked);
            rom |= u64::from(picked) << i;
        }

        let Some(found) = Rom::new(rom.to_le_bytes()) else {
            self.done = true;
            return Some(Err(SearchError::BadRom));
        };
        self.previous = rom;
        self.last_zero = last_zero;
        // No 0 side taken in this pass: no 1 side left to come back for.
        self.done = last_zero.is_none();
        Some(Ok(found))
    }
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

    // ROM search

    /// Devices that answer a ROM search bit by bit, like real ones. Checks
    /// the master's side of the protocol as it goes.
    struct Network {
        roms: Vec<[u8; 8]>,
        resets: usize,
        /// The bits written since the last reset.
        written: Vec<bool>,
        /// How many bits were read since the last reset.
        reads: usize,
    }

    impl Network {
        fn new(roms: &[[u8; 8]]) -> Self {
            Self {
                roms: roms.to_vec(),
                resets: 0,
                written: Vec::new(),
                reads: 0,
            }
        }
    }

    impl Bus for Network {
        fn reset(&mut self) -> bool {
            self.resets += 1;
            self.written.clear();
            self.reads = 0;
            !self.roms.is_empty()
        }

        fn write_bit(&mut self, bit: bool) {
            self.written.push(bit);
        }

        fn read_bit(&mut self) -> bool {
            assert!(self.written.len() >= 8, "read before the command");
            let (command_bits, picked) = self.written.split_at(8);
            let command: u8 = (0..8).filter(|&i| command_bits[i]).map(|i| 1 << i).sum();
            assert_eq!(command, SEARCH_ROM, "devices answer only a search");
            // Bit i, then its complement, then the master writes the bit it
            // picks.
            let i = self.reads / 2;
            let complement = self.reads % 2 == 1;
            assert_eq!(picked.len(), i, "read out of turn");
            self.reads += 1;

            let bit = |rom: &[u8; 8], i: usize| u64::from_le_bytes(*rom) >> i & 1 == 1;
            // Devices still in have every bit the master picked so far. Each
            // sends its bit (or the complement); a 0 pulls the line low.
            self.roms
                .iter()
                .filter(|rom| picked.iter().enumerate().all(|(j, &p)| bit(rom, j) == p))
                .all(|rom| bit(rom, i) != complement)
        }
    }

    /// A ROM code with a valid CRC.
    fn rom(family: u8, serial: [u8; 6]) -> [u8; 8] {
        let mut rom = [family, 0, 0, 0, 0, 0, 0, 0];
        rom[1..7].copy_from_slice(&serial);
        rom[7] = crc8(&rom[..7]);
        rom
    }

    /// Runs a search to its end.
    fn search_all(bus: &mut impl Bus) -> Vec<Result<[u8; 8], SearchError>> {
        search(bus)
            .map(|found| found.map(|rom| rom.bytes()))
            .collect()
    }

    /// What a search should find: every ROM, sorted by its bits as sent,
    /// the first bit first, 0 before 1.
    fn in_search_order(roms: &[[u8; 8]]) -> Vec<Result<[u8; 8], SearchError>> {
        let mut sorted = roms.to_vec();
        sorted.sort_by_key(|rom| u64::from_le_bytes(*rom).reverse_bits());
        sorted.into_iter().map(Ok).collect()
    }

    const SERIAL: [u8; 6] = [0x6B, 0x13, 0x9D, 0x07, 0x00, 0x00];

    #[test]
    fn search_on_an_empty_bus_finds_nothing() {
        let mut bus = Network::new(&[]);
        assert_eq!(search_all(&mut bus), []);
        assert_eq!(bus.resets, 1);
    }

    #[test]
    fn search_finds_one_device() {
        let sensor = rom(0x28, SERIAL);
        let mut bus = Network::new(&[sensor]);
        assert_eq!(search_all(&mut bus), [Ok(sensor)]);
        // No fork, so the search knows there is no other device.
        assert_eq!(bus.resets, 1);
    }

    #[test]
    fn search_finds_several_devices_in_order() {
        let roms = [
            rom(0x28, SERIAL),
            rom(0x28, [0x3F, 0xA2, 0x51, 0x0C, 0x00, 0x00]),
            rom(0x10, [0xC4, 0x2E, 0x8A, 0x02, 0x08, 0x00]), // a DS18S20
            rom(0x28, [0x01, 0x02, 0x03, 0x04, 0x05, 0x06]),
            rom(0x28, [0xFF; 6]),
        ];
        let mut bus = Network::new(&roms);
        assert_eq!(search_all(&mut bus), in_search_order(&roms));
        assert_eq!(bus.resets, roms.len());
    }

    #[test]
    fn search_finds_many_devices() {
        // Made-up serials with spread bits: forks at many depths.
        let roms: Vec<_> = (0..64u32)
            .map(|n| {
                let s = n.wrapping_mul(0x9E37_79B9).to_le_bytes();
                rom(0x28, [s[0], s[1], s[2], s[3], 0x00, 0x00])
            })
            .collect();
        let mut bus = Network::new(&roms);
        assert_eq!(search_all(&mut bus), in_search_order(&roms));
        assert_eq!(bus.resets, roms.len());
    }

    #[test]
    fn search_forks_at_the_first_bit() {
        // Families 0x28 (DS18B20) and 0x29 (DS2408) differ only in the
        // first bit sent.
        let ds18b20 = rom(0x28, SERIAL);
        let ds2408 = rom(0x29, SERIAL);
        let mut bus = Network::new(&[ds2408, ds18b20]);
        assert_eq!(search_all(&mut bus), [Ok(ds18b20), Ok(ds2408)]);
    }

    #[test]
    fn search_forks_at_the_last_serial_bit() {
        // The latest bit where two valid ROM codes can part: after it, their
        // CRCs differ too.
        let low = rom(0x28, SERIAL);
        let mut serial = SERIAL;
        serial[5] ^= 0x80;
        let high = rom(0x28, serial);
        let mut bus = Network::new(&[high, low]);
        assert_eq!(search_all(&mut bus), [Ok(low), Ok(high)]);
    }

    #[test]
    fn search_forks_at_the_last_bit() {
        // Two valid ROM codes can't differ only in the last bit, the top bit
        // of the CRC. So the twin here has a bad CRC: the search still takes
        // that fork, reports the bad ROM, and stops.
        let sensor = rom(0x28, SERIAL);
        assert_eq!(sensor[7] & 0x80, 0, "the sensor must be on the 0 side");
        let mut twin = sensor;
        twin[7] ^= 0x80;
        let mut bus = Network::new(&[twin, sensor]);
        assert_eq!(search_all(&mut bus), [Ok(sensor), Err(SearchError::BadRom)]);
        assert_eq!(bus.resets, 2);
    }

    #[test]
    fn search_stops_when_the_caller_does() {
        // The DS18S20 comes first (family 0x10 has a 0 where 0x28 has the
        // first 1), then the DS18B20 with the lower first serial bit.
        let ds18s20 = rom(0x10, [0xC4, 0x2E, 0x8A, 0x02, 0x08, 0x00]);
        let first = rom(0x28, [0x6A, 0x13, 0x9D, 0x07, 0x00, 0x00]);
        let second = rom(0x28, SERIAL);
        let mut bus = Network::new(&[second, ds18s20, first]);
        let found = search(&mut bus).find(|found| found.is_ok_and(|rom| rom.family() == 0x28));
        assert_eq!(found, Some(Ok(Rom::new(first).unwrap())));
        // Two passes, one per ROM: the second DS18B20 was never searched.
        assert_eq!(bus.resets, 2);
    }

    #[test]
    fn search_without_answers_is_an_error() {
        // A presence pulse, but then no device sends its bits: all 1s.
        let mut bus = Recorder::present();
        assert_eq!(search_all(&mut bus), [Err(SearchError::NoAnswer)]);
    }

    #[test]
    fn search_on_a_shorted_bus_is_an_error() {
        // A bus shorted to ground reads as a fork at every bit, and its ROM
        // code of all 00 passes the CRC.
        let mut bus = Recorder::present();
        bus.to_read = [false; 128].into();
        assert_eq!(search_all(&mut bus), [Err(SearchError::BadRom)]);
    }
}
