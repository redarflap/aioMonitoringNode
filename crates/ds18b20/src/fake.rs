//! A fake 1-Wire bus with DS18B20s on it, for host tests: this crate's own,
//! and those of crates on top (`lp-shared`) through the `fake` feature.

use std::collections::VecDeque;
use std::vec::Vec;

use onewire::{Bus, crc8};

use crate::{FAMILY, POWER_ON_TEMP};

/// A scratchpad as a DS18B20 sends it at 12-bit resolution, with the
/// temperature word `temp` (least significant byte first) and its CRC.
pub fn scratchpad(temp: [u8; 2]) -> [u8; 9] {
    let mut bytes = [temp[0], temp[1], 0x4B, 0x46, 0x7F, 0xFF, 0x0C, 0x10, 0];
    bytes[8] = crc8(&bytes[..8]);
    bytes
}

/// A DS18B20's ROM code with this serial number, with a valid CRC.
pub fn rom(serial: [u8; 6]) -> [u8; 8] {
    let mut rom = [FAMILY, 0, 0, 0, 0, 0, 0, 0];
    rom[1..7].copy_from_slice(&serial);
    rom[7] = crc8(&rom[..7]);
    rom
}

/// One DS18B20 on the fake bus.
pub struct FakeSensor {
    pub rom: [u8; 8],
    /// What it measures, in 1/16 °C. A Convert-T copies it into the
    /// scratchpad.
    pub temp: i16,
    pub scratchpad: [u8; 9],
}

impl FakeSensor {
    /// A sensor that has just been powered up: its scratchpad holds 85.0 °C
    /// until the first Convert-T.
    pub fn new(rom: [u8; 8], temp: i16) -> Self {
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
pub struct FakeBus {
    pub sensors: Vec<FakeSensor>,
    /// The line is stuck low.
    pub shorted: bool,
    /// One entry per reset: the bytes written after it.
    pub written: Vec<Vec<u8>>,
    /// The bits of the byte being written.
    pub bits: Vec<bool>,
    /// The scratchpad bits the selected sensor still has to send.
    pub to_read: VecDeque<bool>,
}

impl FakeBus {
    pub fn new(sensors: Vec<FakeSensor>) -> Self {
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
