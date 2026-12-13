//! Eder MultiControl UART telegram parser.
//!
//! The MultiControl sends a 192-byte telegram over its UART every now and
//! then, on its own. [`Framer`] cuts the byte stream into telegrams at the
//! gaps where the line goes quiet, and [`parse`] turns a telegram into
//! kind 2's section.
#![cfg_attr(not(test), no_std)]

use proto::Eder;

/// The UART runs at 38400 baud, 8N1.
pub const BAUD: u32 = 38_400;

/// Every telegram has exactly this many bytes.
pub const TELEGRAM_LEN: usize = 192;

/// After this many ms without a byte, the line counts as quiet: a telegram
/// has ended. A telegram takes 50 ms, with its bytes back to back. The
/// legacy UART driver delivered each one as 120 + 72 bytes, splitting only
/// at a 10-byte (2.6 ms) pause, so inside a telegram the line never pauses
/// that long, and between two it does.
pub const GAP_MS: u64 = 5;

/// A telegram older than this many seconds is sent as missing, so a cut
/// cable shows up in HA as unknown values, not as old ones.
pub const STALE_S: u64 = 300;

/// Cuts the UART's bytes into telegrams: the bytes between two gaps count
/// as a telegram if there are exactly [`TELEGRAM_LEN`] of them. Anything
/// else is dropped, which also brings it back in step after it started
/// listening in the middle of a telegram.
pub struct Framer {
    buf: [u8; TELEGRAM_LEN],
    /// Bytes since the last gap, also those that no longer fit into `buf`.
    len: usize,
    /// The UART reported an error since the last gap, so a byte may be
    /// wrong or lost.
    spoiled: bool,
}

/// What [`Framer::gap`] found since the gap before.
#[derive(Debug, PartialEq, Eq)]
pub enum Burst<'a> {
    /// No bytes.
    Empty,
    /// A whole telegram.
    Telegram(&'a [u8; TELEGRAM_LEN]),
    /// This many bytes, but a telegram has `TELEGRAM_LEN`: dropped.
    Dropped(usize),
    /// A UART error came in between: dropped, whatever its length.
    Spoiled(usize),
}

impl Framer {
    pub const fn new() -> Self {
        Self {
            buf: [0; TELEGRAM_LEN],
            len: 0,
            spoiled: false,
        }
    }

    /// Whether nothing came since the last gap: no bytes, no error.
    pub fn is_empty(&self) -> bool {
        self.len == 0 && !self.spoiled
    }

    /// The UART reported an error (framing, parity, overflow): the burst
    /// is dropped at the next gap.
    pub fn error(&mut self) {
        self.spoiled = true;
    }

    /// Takes bytes as the UART hands them over, in chunks of any size.
    pub fn push(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if let Some(slot) = self.buf.get_mut(self.len) {
                *slot = byte;
            }
            self.len = self.len.saturating_add(1);
        }
    }

    /// The line went quiet: returns what came since the last gap, and starts
    /// over.
    pub fn gap(&mut self) -> Burst<'_> {
        let len = core::mem::take(&mut self.len);
        if core::mem::take(&mut self.spoiled) {
            return Burst::Spoiled(len);
        }
        match len {
            0 => Burst::Empty,
            TELEGRAM_LEN => Burst::Telegram(&self.buf),
            _ => Burst::Dropped(len),
        }
    }
}

impl Default for Framer {
    fn default() -> Self {
        Self::new()
    }
}

/// Turns a telegram into kind 2's section. The fields sit at fixed offsets,
/// big-endian, as in the legacy `ederbuffer.h`.
///
/// The flags are byte 0's bits 0, 1, 2, 3 and 5, read with `1 << bit`. The
/// legacy code read them with `bit` as a mask, so its warning was always off
/// and the others shifted; the HA history still holds those values.
pub fn parse(telegram: &[u8; TELEGRAM_LEN]) -> Eder {
    let t = telegram;
    Eder {
        flags: t[0] & Eder::FLAG_MASK,
        refill_mode: t[63],
        degassing_status: t[64],
        level: percent(i16_at(t, 4)),
        refill_start: percent(i16_at(t, 66)),
        refill_stop: percent(i16_at(t, 68)),
        pressure: i16_at(t, 6),
        pressure_target_min: i16_at(t, 8),
        pressure_target_max: i16_at(t, 10),
        pump1_speed: i16_at(t, 16),
        temperature: i16_at(t, 12),
        pressure_bottom: i16_at(t, 28),
        pressure_top: i16_at(t, 30),
        pcb_temperature: i16_at(t, 36),
        refill_rest: i16_at(t, 74),
        pump1_seconds: u32_at(t, 46),
        refill_total: u32_at(t, 70),
        degassing_seconds: u32_at(t, 88),
    }
}

/// The device sends percentages as `i16`; the wire has a `u8`. Anything
/// outside 0..=254 is missing (0xFF); 255 itself already is.
fn percent(value: i16) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

fn i16_at(t: &[u8; TELEGRAM_LEN], at: usize) -> i16 {
    i16::from_be_bytes([t[at], t[at + 1]])
}

fn u32_at(t: &[u8; TELEGRAM_LEN], at: usize) -> u32 {
    u32::from_be_bytes([t[at], t[at + 1], t[at + 2], t[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values like the legacy HA sensors show, with warning and pump 1 on.
    const SAMPLE: Eder = Eder {
        flags: 0x09,
        refill_mode: 1,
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

    /// A telegram that holds `SAMPLE`. The bytes `parse` doesn't read are
    /// 0xAA, so reading a wrong offset shows up.
    fn telegram() -> [u8; TELEGRAM_LEN] {
        let mut t = [0xAA; TELEGRAM_LEN];
        let mut put = |at: usize, bytes: &[u8]| t[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &[0x09]);
        put(4, &39i16.to_be_bytes());
        put(6, &200i16.to_be_bytes());
        put(8, &188i16.to_be_bytes());
        put(10, &248i16.to_be_bytes());
        put(12, &192i16.to_be_bytes());
        put(16, &5000i16.to_be_bytes());
        put(28, &(-12i16).to_be_bytes());
        put(30, &1013i16.to_be_bytes());
        put(36, &3125i16.to_be_bytes());
        put(46, &123_456u32.to_be_bytes());
        put(63, &[1, 2]);
        put(66, &20i16.to_be_bytes());
        put(68, &30i16.to_be_bytes());
        put(70, &789u32.to_be_bytes());
        put(74, &43i16.to_be_bytes());
        put(88, &0x0102_0304u32.to_be_bytes());
        t
    }

    #[test]
    fn parses_every_field() {
        assert_eq!(parse(&telegram()), SAMPLE);
    }

    #[test]
    fn big_endian() {
        let mut t = telegram();
        t[6] = 0x01; // pressure 0x0102 = 258
        t[7] = 0x02;
        assert_eq!(parse(&t).pressure, 258);
    }

    #[test]
    fn flags_by_bit_number() {
        let flags = |byte: u8| {
            let mut t = telegram();
            t[0] = byte;
            parse(&t).flags
        };
        // Bit 0 is the warning. The legacy code read it as the error.
        assert_eq!(flags(0x01), 0x01);
        assert_eq!(flags(0x02), 0x02); // error
        assert_eq!(flags(0x20), 0x20); // rapid degassing
        // Unknown bits are dropped, so the flags are never 0xFF (missing).
        assert_eq!(flags(0xFF), 0x2F);
        assert_eq!(flags(0xD0), 0x00);
    }

    #[test]
    fn percentages_outside_0_to_254_are_missing() {
        let level = |value: i16| {
            let mut t = telegram();
            t[4..6].copy_from_slice(&value.to_be_bytes());
            parse(&t).level
        };
        assert_eq!(level(0), 0);
        assert_eq!(level(100), 100);
        assert_eq!(level(254), 254);
        assert_eq!(level(255), 0xFF);
        assert_eq!(level(300), 0xFF);
        assert_eq!(level(-1), 0xFF);
    }

    #[test]
    fn a_telegram_in_one_chunk() {
        let mut framer = Framer::new();
        framer.push(&telegram());
        assert_eq!(framer.gap(), Burst::Telegram(&telegram()));
        assert_eq!(framer.gap(), Burst::Empty);
    }

    #[test]
    fn a_telegram_as_120_and_72_bytes() {
        // As the legacy UART driver delivered it.
        let t = telegram();
        let mut framer = Framer::new();
        framer.push(&t[..120]);
        framer.push(&t[120..]);
        assert_eq!(framer.gap(), Burst::Telegram(&t));
    }

    #[test]
    fn a_telegram_byte_by_byte() {
        let t = telegram();
        let mut framer = Framer::new();
        for byte in t {
            framer.push(&[byte]);
        }
        assert_eq!(framer.gap(), Burst::Telegram(&t));
    }

    #[test]
    fn a_lone_tail_is_dropped_and_the_next_telegram_counts() {
        // Listening started in the middle of a telegram.
        let t = telegram();
        let mut framer = Framer::new();
        framer.push(&t[120..]);
        assert_eq!(framer.gap(), Burst::Dropped(72));
        framer.push(&t);
        assert_eq!(framer.gap(), Burst::Telegram(&t));
    }

    #[test]
    fn wrong_lengths_are_dropped() {
        let t = telegram();
        let mut framer = Framer::new();
        framer.push(&t[..191]);
        assert_eq!(framer.gap(), Burst::Dropped(191));
        framer.push(&t);
        framer.push(&[0]);
        assert_eq!(framer.gap(), Burst::Dropped(193));
        // Two telegrams without a gap between them.
        framer.push(&t);
        framer.push(&t);
        assert_eq!(framer.gap(), Burst::Dropped(384));
        // The overlong bursts didn't spoil the next telegram.
        let mut other = t;
        other[6] = 0x7F;
        framer.push(&other);
        assert_eq!(framer.gap(), Burst::Telegram(&other));
    }

    #[test]
    fn nothing_between_gaps() {
        let mut framer = Framer::new();
        assert!(framer.is_empty());
        assert_eq!(framer.gap(), Burst::Empty);
        framer.push(&[1]);
        assert!(!framer.is_empty());
        framer.gap();
        assert!(framer.is_empty());
    }

    #[test]
    fn an_error_spoils_the_burst() {
        let t = telegram();
        let mut framer = Framer::new();
        framer.push(&t[..100]);
        framer.error();
        // The UART dropped the bad byte, the rest still came.
        framer.push(&t[101..]);
        assert_eq!(framer.gap(), Burst::Spoiled(191));
        // Even with the right length.
        framer.error();
        framer.push(&t);
        assert_eq!(framer.gap(), Burst::Spoiled(192));
        // An error alone isn't nothing.
        framer.error();
        assert!(!framer.is_empty());
        assert_eq!(framer.gap(), Burst::Spoiled(0));
        // The next telegram counts again.
        framer.push(&t);
        assert_eq!(framer.gap(), Burst::Telegram(&t));
    }
}
