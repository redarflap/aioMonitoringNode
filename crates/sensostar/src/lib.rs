//! The Engelmann SensoStar U heat meter, read through the UART of its
//! module slot: the requests to the meter, and its reply.
//!
//! The node takes a communication module's place on the meter's internal
//! connector. There the meter speaks M-Bus frames (EN 13757-2 and -3) at
//! 2400 baud 8E1, but it wants Engelmann's own requests: the [`SETUP`]
//! frames once, then [`POLL`] for each reading. They are the bytes
//! [esphome-sensostar](https://github.com/STB3/esphome-sensostar) (MIT)
//! recorded from an original module; what they mean isn't known. [`Reply`]
//! collects an answer's bytes, and [`parse`] turns the answer to [`POLL`]
//! into kind 5's section.
//!
//! [`parse`] picks the meter's current values from the standard data
//! records, so it reads them in whatever units the meter is set up for.
//!
//! [`Schedule`] chooses when to poll next: less often without flow.
#![cfg_attr(not(test), no_std)]

mod schedule;

use proto::Heatmeter;

pub use schedule::{Intervals, Schedule};

/// The meter's UART runs at 2400 baud, 8 data bits, even parity, 1 stop bit
/// (8E1).
pub const BAUD: u32 = 2400;

/// One way the meter answers a setup frame: this one byte. The other is a
/// frame.
pub const ACK: u8 = 0xE5;

/// The longest frame: `68 L L 68`, L bytes (C, A, CI and the data, at most
/// 255), the checksum and `16`.
pub const MAX_FRAME_LEN: usize = 255 + 6;

/// How long to wait for an answer, counted from the end of the request:
/// esphome-sensostar allows 500 ms before it starts, then it takes 11 bits
/// per byte, which is 1.2 s for the longest frame. 2 s leaves room for
/// short pauses between bytes.
pub const REPLY_TIMEOUT_MS: u64 = 2000;

/// The pause after an answer, or after giving up on one, before the next
/// request. esphome-sensostar waits 20 ms after the last byte it received.
pub const GAP_MS: u64 = 20;

/// The start byte of a long frame. It comes twice.
const LONG_START: u8 = 0x68;
/// The last byte of every frame.
const STOP: u8 = 0x16;

/// The address in every request: FE, which a meter answers whatever its
/// own address.
const ADDRESS: u8 = 0xFE;
/// C field SND_UD, data to the meter, as the recorded requests have it: 53
/// (FCV set, FCB clear) in all but one setup frame, which has 73 (FCB set).
/// The poll never toggles FCB, yet esphome-sensostar gets current values
/// every time.
const C_SND_UD: u8 = 0x53;
const C_SND_UD_FCB: u8 = 0x73;
/// CI field 51: data to the meter, here Engelmann's own (DIF 0F, then
/// manufacturer data).
const CI_SEND: u8 = 0x51;
/// C field RSP_UD, the meter's data. A meter may also set its ACD and DFC
/// bits, so these are masked off before comparing.
const C_RSP_UD: u8 = 0x08;
const C_RSP_UD_MASK: u8 = 0xCF;
/// CI field: variable data with the 12-byte header, values LSB first.
const CI_VARIABLE: u8 = 0x72;

/// The header after CI: ident (4), manufacturer (2), version, medium,
/// access number, status, signature (2). Nothing in it goes into kind 5.
const HEADER_LEN: usize = 12;

/// Bit 7 of a DIF, DIFE, VIF or VIFE: another extension byte follows.
const EXTENSION: u8 = 0x80;
/// DIF bits 5..4 are the function (00 = instantaneous), bit 6 is the lowest
/// bit of the storage number (0 = now). A current value has all three 0.
const DIF_NOT_CURRENT: u8 = 0x70;
/// A DIF that only fills space: no VIF, no data.
const DIF_IDLE_FILLER: u8 = 0x2F;
/// A DIF whose data field is F: manufacturer data (0F, 1F) or another
/// special function. What follows isn't records.
const DIF_SPECIAL: u8 = 0x0F;
/// The VIF of a unit in plain text (7C, or FC with VIFEs).
const VIF_PLAIN_TEXT: u8 = 0x7C;
/// A VIF that says: the true unit is in the next byte, from the second
/// table of the standard. Energy in MWh lives there.
const VIF_EXTENSION_FB: u8 = 0xFB;
/// The same for the third table, which has the error flags.
const VIF_EXTENSION_FD: u8 = 0xFD;
/// FD 17: the meter's error flags, a bit field.
const VIFE_ERROR_FLAGS: u8 = 0x17;
/// The standard allows at most 10 DIFEs and 10 VIFEs per record.
const MAX_EXTENSIONS: usize = 10;

/// The setup frames, in order: send one, wait for its answer ([`ACK`] or a
/// frame) and [`GAP_MS`], then send the next. Then the meter answers
/// [`POLL`].
pub const SETUP: [&[u8]; 5] = [&SETUP_1, &SETUP_2, &SETUP_3, &SETUP_4, &SETUP_5];

const SETUP_1: [u8; 14] = request(C_SND_UD, &[0x0F, 0x00, 0x00, 0x04, 0x5C]);
const SETUP_2: [u8; 15] = request(C_SND_UD, &[0x0F, 0x00, 0x00, 0x00, 0x59, 0x2D]);
const SETUP_3: [u8; 14] = request(C_SND_UD_FCB, &[0x0F, 0x00, 0x00, 0x00, 0x5D]);
/// 112 data bytes, the last 98 of them zero, as recorded.
const SETUP_4: [u8; 121] = request(
    C_SND_UD,
    &padded::<112>(&[
        0x0F, 0x00, 0x00, 0x06, 0x5C, 0x09, 0x02, 0x00, 0x00, 0x8F, 0xAD, 0xCE, 0xE5, 0xC7,
    ]),
);
const SETUP_5: [u8; 15] = request(C_SND_UD, &[0x0F, 0x00, 0x00, 0x00, 0x59, 0x0C]);

/// Asks for the meter's current values. The meter answers with RSP_UD,
/// which [`parse`] reads.
pub const POLL: [u8; 23] = request(
    C_SND_UD,
    &[
        0x0F, 0x00, 0x00, 0x01, 0x59, 0x02, 0x03, 0x04, 0x06, 0x05, 0x07, 0x08, 0x09, 0x0B,
    ],
);

/// A long frame to the meter: `68 L L 68`, `c`, [`ADDRESS`], [`CI_SEND`],
/// `data`, the checksum (the sum from C on) and `16`. `N` is `data`'s
/// length + 9; anything else fails the build.
const fn request<const N: usize>(c: u8, data: &[u8]) -> [u8; N] {
    assert!(N == data.len() + 9 && data.len() + 3 <= 255);
    let l = (data.len() + 3) as u8;
    let mut frame = [0; N];
    frame[0] = LONG_START;
    frame[1] = l;
    frame[2] = l;
    frame[3] = LONG_START;
    frame[4] = c;
    frame[5] = ADDRESS;
    frame[6] = CI_SEND;
    let mut i = 0;
    while i < data.len() {
        frame[7 + i] = data[i];
        i += 1;
    }
    let mut checksum: u8 = 0;
    let mut i = 4;
    while i < N - 2 {
        checksum = checksum.wrapping_add(frame[i]);
        i += 1;
    }
    frame[N - 2] = checksum;
    frame[N - 1] = STOP;
    frame
}

/// `head`, then zeros up to `N` bytes.
const fn padded<const N: usize>(head: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < head.len() {
        out[i] = head[i];
        i += 1;
    }
    out
}

/// Collects the bytes of the meter's answer until its long frame is
/// complete. Bytes before the frame's first `68` are skipped, but an
/// [`ACK`] among them is noted: it answers a setup frame. A header that
/// can't be right (the two L differ, L < 3, no second `68`) starts over at
/// the next `68`.
pub struct Reply {
    buf: [u8; MAX_FRAME_LEN],
    /// Bytes kept so far.
    len: usize,
    /// An [`ACK`] came before any frame.
    acked: bool,
}

impl Reply {
    pub const fn new() -> Self {
        Self {
            buf: [0; MAX_FRAME_LEN],
            len: 0,
            acked: false,
        }
    }

    /// Takes bytes as the UART hands them over, in chunks of any size.
    /// Returns whether the frame is complete; bytes after it are ignored.
    pub fn push(&mut self, bytes: &[u8]) -> bool {
        for &byte in bytes {
            if self.frame().is_some() {
                break;
            }
            if self.len == 0 && byte != LONG_START {
                self.acked |= byte == ACK;
                continue;
            }
            // Can't overflow: a valid header limits the frame to L + 6 bytes,
            // at most MAX_FRAME_LEN, and the frame stops taking bytes then.
            self.buf[self.len] = byte;
            self.len += 1;
            if self.len == 4 && !header_ok(&self.buf[..4]) {
                self.resync();
            }
        }
        self.frame().is_some()
    }

    /// The whole frame, once it's in; for [`parse`].
    pub fn frame(&self) -> Option<&[u8]> {
        // From 4 bytes on, the header has been checked.
        (self.len >= 4 && self.len == usize::from(self.buf[1]) + 6).then(|| &self.buf[..self.len])
    }

    /// Whether a setup frame got its answer: an [`ACK`] or a whole frame.
    pub fn answered(&self) -> bool {
        self.acked || self.frame().is_some()
    }

    /// How many bytes of a frame it kept so far, for the log when no frame
    /// came.
    pub fn received(&self) -> usize {
        self.len
    }

    /// The header was wrong: starts over at the next `68` among the bytes
    /// kept, or empty if there is none.
    fn resync(&mut self) {
        match self.buf[1..self.len].iter().position(|&b| b == LONG_START) {
            Some(i) => {
                self.buf.copy_within(i + 1..self.len, 0);
                self.len -= i + 1;
            }
            None => self.len = 0,
        }
    }
}

impl Default for Reply {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `68 L L 68` can start a long frame: both L equal, and at least
/// C, A and CI.
fn header_ok(header: &[u8]) -> bool {
    matches!(*header, [LONG_START, l, l2, LONG_START] if l == l2 && l >= 3)
}

/// Why [`parse`] rejected a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// It doesn't start with `68 L L 68`, with both L equal.
    Start,
    /// L is under 3, or the frame isn't L + 6 bytes long.
    Length,
    /// The checksum doesn't match.
    Checksum,
    /// The last byte isn't `16`.
    Stop,
    /// The C field isn't RSP_UD: it's not the meter's data.
    NotData,
    /// The CI field isn't 72: not variable data with the long header, LSB
    /// first. Other layouts aren't supported.
    Ci,
    /// Too short for the 12-byte header.
    Header,
}

impl Error {
    /// For the log.
    pub fn reason(&self) -> &'static str {
        match self {
            Error::Start => "no long-frame start (68 L L 68)",
            Error::Length => "the length doesn't match L",
            Error::Checksum => "wrong checksum",
            Error::Stop => "no stop byte (16)",
            Error::NotData => "not a data reply (C isn't RSP_UD)",
            Error::Ci => "unsupported layout (CI isn't 72)",
            Error::Header => "too short for the data header",
        }
    }
}

/// Turns the meter's reply into kind 5's section: checks the frame, skips
/// the header, and takes each field from its first current record. A field
/// without one stays missing.
///
/// A current record has function "instantaneous", storage 0, tariff 0 and
/// subunit 0, and a primary VIF without VIFEs (energy in MWh also comes
/// with VIF FB + 00/01, the error flags with FD 17). Its value, an integer
/// or BCD, is scaled into the field's wire unit with integers and cut off
/// toward −∞, like a meter's display. A value that's no number for us (a
/// float, text), or doesn't fit the field's type, makes the field missing;
/// a later record doesn't fill it. The error flags are bits, not a number:
/// see [`flags`].
///
/// The walk through the records ends at manufacturer data, and at what it
/// can't skip safely: a unit in plain text (its text sits at different
/// places in different versions of the standard), a variable-length value
/// with an unknown length code, too many extension bytes, or a record that
/// runs past the end of the data. The fields found until then stay. The
/// frame's checksum was right, so such a record means a layout this parser
/// doesn't know, not a broken frame; ending there keeps every value it
/// reads correct.
///
/// Last, whole-degree temperatures are made more exact: see
/// [`refine_temperatures`].
pub fn parse(frame: &[u8]) -> Result<Heatmeter, Error> {
    let body = checked(frame)?;
    // `checked` makes sure there are C, A and CI.
    let (c, ci) = (body[0], body[2]);
    if c & C_RSP_UD_MASK != C_RSP_UD {
        return Err(Error::NotData);
    }
    if ci != CI_VARIABLE {
        return Err(Error::Ci);
    }
    let (_header, records) = body[3..]
        .split_at_checked(HEADER_LEN)
        .ok_or(Error::Header)?;
    let mut meter = Heatmeter::MISSING;
    pick(records, &mut meter);
    refine_temperatures(&mut meter);
    Ok(meter)
}

/// Estimates the two temperatures to 0.1 °C if the meter sent them in whole
/// degrees, as the SensoStar U does: it rounds them, but gives their
/// difference in 0.01 K. The estimate is the middle of what fits all three
/// values: flow = (flow + return + difference) / 2, and return the same with
/// − difference. It's at most 0.5 °C off, like the whole degrees, but a third
/// closer on average.
///
/// Leaves the temperatures alone if one of the three values is missing, if
/// one has decimals already, or if they don't fit together.
fn refine_temperatures(meter: &mut Heatmeter) {
    let values = [meter.temp_flow, meter.temp_return, meter.temp_diff];
    if values.contains(&i16::MIN) {
        return;
    }
    // i32, so the sums can't overflow. All in 0.01 °C.
    let [flow, ret, diff] = values.map(i32::from);
    let whole = flow % 100 == 0 && ret % 100 == 0;
    // Each is rounded by up to 0.5 °C, so together they're off by up to 1 °C.
    let fits = (flow - ret - diff).abs() <= 100;
    if !whole || !fits {
        return;
    }
    // Half of `sum`, rounded to 0.1 °C.
    let half = |sum: i32| (sum + 10).div_euclid(20) * 10;
    // Can't fail: the estimates are within 0.5 °C of values that fit an i16
    // with more room than that, because 327 °C is the last whole degree.
    if let (Ok(flow), Ok(ret)) = (
        i16::try_from(half(flow + ret + diff)),
        i16::try_from(half(flow + ret - diff)),
    ) {
        meter.temp_flow = flow;
        meter.temp_return = ret;
    }
}

/// Checks a long frame's start, length, checksum and stop byte. Returns its
/// L bytes from C on.
fn checked(frame: &[u8]) -> Result<&[u8], Error> {
    let &[LONG_START, l, l2, LONG_START, ..] = frame else {
        return Err(Error::Start);
    };
    if l != l2 {
        return Err(Error::Start);
    }
    let l = usize::from(l);
    if l < 3 || frame.len() != l + 6 {
        return Err(Error::Length);
    }
    let body = &frame[4..4 + l];
    let checksum = body.iter().fold(0u8, |sum, &byte| sum.wrapping_add(byte));
    if frame[4 + l] != checksum {
        return Err(Error::Checksum);
    }
    if frame[5 + l] != STOP {
        return Err(Error::Stop);
    }
    Ok(body)
}

/// The fields of kind 5.
#[derive(Clone, Copy)]
enum Field {
    Energy,
    Volume,
    Power,
    Flow,
    TempFlow,
    TempReturn,
    TempDiff,
    Errors,
}

const FIELD_COUNT: usize = 8;

/// Fills `meter`'s fields from the first current record of each.
fn pick(records: &[u8], meter: &mut Heatmeter) {
    // Which fields a record has decided already, by `Field as usize`.
    let mut decided = [false; FIELD_COUNT];
    for record in (Records { data: records }) {
        if !record.current {
            continue;
        }
        let Some(unit) = unit(record.vifs) else {
            continue;
        };
        if core::mem::replace(&mut decided[unit.field as usize], true) {
            continue;
        }
        let value = number(record.coding, record.value).map(|raw| unit.scale(raw));
        match unit.field {
            Field::Energy => meter.energy = fit(value, u32::MAX),
            Field::Volume => meter.volume = fit(value, u32::MAX),
            Field::Power => meter.power = fit(value, u16::MAX),
            Field::Flow => meter.flow = fit(value, u16::MAX),
            Field::TempFlow => meter.temp_flow = fit(value, i16::MIN),
            Field::TempReturn => meter.temp_return = fit(value, i16::MIN),
            Field::TempDiff => meter.temp_diff = fit(value, i16::MIN),
            Field::Errors => meter.errors = flags(record.coding, record.value),
        }
    }
}

/// The error flags as kind 5 carries them: the record's lowest byte, which
/// holds all 8 flags the SensoStar has. Missing unless the record is binary
/// (an integer coding).
fn flags(coding: Coding, bytes: &[u8]) -> u8 {
    match (coding, bytes.first()) {
        (Coding::Int(_), Some(&low)) => low,
        _ => u8::MAX,
    }
}

/// `value` as a field of type `T`, or `missing` if there's none, it doesn't
/// fit, or it is the missing value itself.
fn fit<T: TryFrom<i128> + PartialEq + Copy>(value: Option<i128>, missing: T) -> T {
    value
        .and_then(|value| T::try_from(value).ok())
        .filter(|&value| value != missing)
        .unwrap_or(missing)
}

/// How a record's value is stored, from the DIF's data field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coding {
    /// No data (0), or "selection for readout" (8), which only masters send.
    Empty,
    /// A signed integer of this many bytes, LSB first.
    Int(usize),
    /// A 32-bit float: no number for us, no floats here.
    Real,
    /// BCD in this many bytes, LSB first; a top nibble F means negative.
    Bcd(usize),
    /// Variable length: a length byte (LVAR) comes first. Text or other
    /// data, no number for us.
    Var,
}

impl Coding {
    /// The DIF's data field (bits 3..0). F (special functions) never gets
    /// here.
    fn of(dif: u8) -> Self {
        match dif & 0x0F {
            0x0 | 0x8 => Coding::Empty,
            0x5 => Coding::Real,
            0x6 => Coding::Int(6),
            0x7 => Coding::Int(8),
            0x9 => Coding::Bcd(1),
            0xA => Coding::Bcd(2),
            0xB => Coding::Bcd(3),
            0xC => Coding::Bcd(4),
            0xD => Coding::Var,
            0xE => Coding::Bcd(6),
            // 1 to 4 bytes.
            n => Coding::Int(usize::from(n)),
        }
    }
}

/// How many data bytes follow a variable-length value's LVAR byte. `None`
/// for the codes from F0 on (floats and reserved ones), whose length this
/// parser doesn't know.
fn var_len(lvar: u8) -> Option<usize> {
    let len = match lvar {
        0x00..=0xBF => lvar,
        0xC0..=0xCF => lvar - 0xC0,
        0xD0..=0xDF => lvar - 0xD0,
        0xE0..=0xEF => lvar - 0xE0,
        _ => return None,
    };
    Some(usize::from(len))
}

/// A record's value as a number: integers and BCD. `None` for anything else,
/// and for BCD with a digit above 9.
fn number(coding: Coding, bytes: &[u8]) -> Option<i64> {
    match coding {
        Coding::Int(_) => Some(int(bytes)),
        Coding::Bcd(_) => bcd(bytes),
        Coding::Empty | Coding::Real | Coding::Var => None,
    }
}

/// A signed integer of 1 to 8 bytes, LSB first.
fn int(bytes: &[u8]) -> i64 {
    let raw = bytes
        .iter()
        .rev()
        .fold(0u64, |raw, &byte| (raw << 8) | u64::from(byte));
    // Moves the top bit to bit 63 and back, so it fills the bits above.
    let unused = 64 - 8 * bytes.len() as u32;
    ((raw << unused) as i64) >> unused
}

/// BCD, LSB first: two digits per byte, the high nibble first. A top
/// nibble F makes the rest negative, as in `02 00 F0` = −2.
fn bcd(bytes: &[u8]) -> Option<i64> {
    let mut value: i64 = 0;
    let mut negative = false;
    let nibbles = bytes
        .iter()
        .rev()
        .flat_map(|&byte| [byte >> 4, byte & 0x0F]);
    for (i, nibble) in nibbles.enumerate() {
        match nibble {
            0..=9 => value = value * 10 + i64::from(nibble),
            0xF if i == 0 => negative = true,
            _ => return None,
        }
    }
    Some(if negative { -value } else { value })
}

/// Which field a record's VIFs hold, and how to scale its raw value into
/// the field's wire unit: raw × `mul` × 10^`exp` / `div`.
struct Unit {
    field: Field,
    exp: i32,
    mul: i64,
    div: i64,
}

/// The field a record's VIF (and VIFEs) stands for, in the units of
/// EN 13757-3's tables. `None` for everything kind 5 doesn't carry.
fn unit(vifs: &[u8]) -> Option<Unit> {
    let unit = |field, exp, mul, div| {
        Some(Unit {
            field,
            exp,
            mul,
            div,
        })
    };
    match *vifs {
        [vif] => {
            // The last 3 bits are a power of 10 for most units, the last 2
            // for temperatures.
            let n = i32::from(vif & 0x07);
            let t = i32::from(vif & 0x03);
            match vif {
                // 10^(n−3) Wh = 10^(n−6) kWh.
                0x00..=0x07 => unit(Field::Energy, n - 6, 1, 1),
                // 10^n J; 1 kWh = 3.6 MJ.
                0x08..=0x0F => unit(Field::Energy, n, 1, 3_600_000),
                // 10^(n−6) m³ = 10^(n−3) l.
                0x10..=0x17 => unit(Field::Volume, n - 3, 1, 1),
                // 10^(n−3) W = 10^(n−4) × 10 W.
                0x28..=0x2F => unit(Field::Power, n - 4, 1, 1),
                // 10^n J/h; 10 W = 36 kJ/h.
                0x30..=0x37 => unit(Field::Power, n, 1, 36_000),
                // 10^(n−6) m³/h = 10^(n−3) l/h.
                0x38..=0x3F => unit(Field::Flow, n - 3, 1, 1),
                // 10^(n−7) m³/min = 60 × 10^(n−4) l/h.
                0x40..=0x47 => unit(Field::Flow, n - 4, 60, 1),
                // 10^(n−9) m³/s = 3600 × 10^(n−6) l/h.
                0x48..=0x4F => unit(Field::Flow, n - 6, 3600, 1),
                // 10^(t−3) °C = 10^(t−1) × 0.01 °C.
                0x58..=0x5B => unit(Field::TempFlow, t - 1, 1, 1),
                0x5C..=0x5F => unit(Field::TempReturn, t - 1, 1, 1),
                // 10^(t−3) K = 10^(t−1) × 0.01 K.
                0x60..=0x63 => unit(Field::TempDiff, t - 1, 1, 1),
                _ => None,
            }
        }
        // 10^(n−1) MWh = 10^(n+2) kWh.
        [VIF_EXTENSION_FB, vife @ (0x00 | 0x01)] => unit(Field::Energy, i32::from(vife) + 2, 1, 1),
        // No scale: `flags` takes the bits as they are.
        [VIF_EXTENSION_FD, VIFE_ERROR_FLAGS] => unit(Field::Errors, 0, 1, 1),
        _ => None,
    }
}

impl Unit {
    /// `raw` in the field's wire unit, cut off toward −∞. i128 holds every
    /// case: at most 2^63 × 3600 × 10^7.
    fn scale(&self, raw: i64) -> i128 {
        let pow = 10i128.pow(self.exp.unsigned_abs());
        let mut num = i128::from(raw) * i128::from(self.mul);
        let mut den = i128::from(self.div);
        if self.exp >= 0 {
            num *= pow;
        } else {
            den *= pow;
        }
        num.div_euclid(den)
    }
}

/// One data record.
struct Record<'a> {
    /// Function "instantaneous", storage 0, tariff 0, subunit 0.
    current: bool,
    /// The VIF and its VIFEs.
    vifs: &'a [u8],
    coding: Coding,
    /// The data bytes, without a variable-length value's LVAR byte.
    value: &'a [u8],
}

/// The data records after the header, one after the other. Ends at the end
/// of the data, and early where `parse` says.
struct Records<'a> {
    data: &'a [u8],
}

impl<'a> Iterator for Records<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Record<'a>> {
        let record = self.read();
        if record.is_none() {
            // Once it stops, it stays stopped.
            self.data = &[];
        }
        record
    }
}

impl<'a> Records<'a> {
    /// The next record, or `None` where the walk ends.
    fn read(&mut self) -> Option<Record<'a>> {
        let mut dif = self.byte()?;
        while dif == DIF_IDLE_FILLER {
            dif = self.byte()?;
        }
        if dif & DIF_SPECIAL == DIF_SPECIAL {
            return None;
        }
        // Each DIFE adds storage (bits 3..0), tariff (5..4) and subunit (6)
        // bits; a current value has none of them set.
        let mut current = dif & DIF_NOT_CURRENT == 0;
        let mut more = dif & EXTENSION != 0;
        for _ in 0..MAX_EXTENSIONS {
            if !more {
                break;
            }
            let dife = self.byte()?;
            current &= dife & !EXTENSION == 0;
            more = dife & EXTENSION != 0;
        }
        if more {
            return None;
        }

        // The VIF, then VIFEs while bit 7 is set. FB and FD have it set, so
        // their true code comes along as a VIFE.
        let vif_len = 1 + self
            .data
            .iter()
            .take(1 + MAX_EXTENSIONS)
            .position(|&byte| byte & EXTENSION == 0)?;
        let vifs = self.take(vif_len)?;
        if vifs[0] & !EXTENSION == VIF_PLAIN_TEXT {
            return None;
        }

        let coding = Coding::of(dif);
        let len = match coding {
            Coding::Empty => 0,
            Coding::Int(len) | Coding::Bcd(len) => len,
            Coding::Real => 4,
            Coding::Var => var_len(self.byte()?)?,
        };
        let value = self.take(len)?;
        Some(Record {
            current,
            vifs,
            coding,
            value,
        })
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    /// The next `n` bytes, or `None` if the data ends before.
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.data.split_at_checked(n)?;
        self.data = tail;
        Some(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes from hex like `68 F7 F7 68`.
    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    /// Wraps `records` into a valid RSP_UD frame.
    fn frame_with(records: &[u8]) -> Vec<u8> {
        let mut body = vec![0x08, 0x01, CI_VARIABLE];
        // Ident, manufacturer, version, medium (heat), access number, status
        // (a temporary error), signature.
        body.extend([0x78, 0x56, 0x34, 0x12, 0x2D, 0x2C, 0x01, 0x04, 0x05]);
        body.extend([0x10, 0x00, 0x00]);
        body.extend_from_slice(records);
        framed(&body)
    }

    /// `68 L L 68`, `body`, its checksum and `16`.
    fn framed(body: &[u8]) -> Vec<u8> {
        let l = u8::try_from(body.len()).unwrap();
        let checksum = body.iter().fold(0u8, |sum, &byte| sum.wrapping_add(byte));
        let mut frame = vec![LONG_START, l, l, LONG_START];
        frame.extend_from_slice(body);
        frame.extend([checksum, STOP]);
        frame
    }

    /// What `parse` makes of a frame with `records`.
    fn meter(records: &[u8]) -> Heatmeter {
        parse(&frame_with(records)).unwrap()
    }

    /// A 4-byte integer record: DIF 04, `vif`, `value`.
    fn int4(vif: u8, value: i32) -> Vec<u8> {
        let mut record = vec![0x04, vif];
        record.extend(value.to_le_bytes());
        record
    }

    /// Kamstrup Multical 601, from libmbus's test frames
    /// (test/test-frames/kamstrup_multical_601.hex).
    const KAMSTRUP_MULTICAL_601: &str = "68 F7 F7 68 08 11 72 17 58 85 06 2D 2C 08 04 04 00 00 00 \
        0C 78 17 58 85 06 04 06 E7 91 00 00 04 14 2C DB 00 00 04 22 D9 03 00 00 04 59 B9 27 00 00 \
        04 5D 08 12 00 00 04 61 B1 15 00 00 04 2D 5B 01 00 00 14 2D C0 01 00 00 04 3B 1F 02 00 00 \
        14 3B 74 02 00 00 84 10 06 00 00 00 00 84 20 06 00 00 00 00 84 40 14 00 00 00 00 84 80 40 \
        14 00 00 00 00 84 C0 40 06 00 00 00 00 04 6D 1A 2F 65 11 44 06 51 82 00 00 44 14 B2 C3 00 \
        00 54 2D 26 02 00 00 54 3B 03 04 00 00 C4 10 06 00 00 00 00 C4 20 06 00 00 00 00 C4 40 14 \
        00 00 00 00 C4 80 40 14 00 00 00 00 C4 C0 40 06 00 00 00 00 42 6C 5F 1C 0F 00 00 00 00 E7 \
        E4 00 00 63 66 00 00 00 00 00 00 00 00 00 00 00 00 00 00 5B C9 A5 02 34 53 00 00 E0 B2 03 \
        00 89 9C 68 00 00 00 00 00 01 00 01 07 07 09 01 03 00 00 00 00 00 98 16";

    /// Landis+Gyr Ultraheat T230, from libmbus's test frames
    /// (test/test-frames/landis+gyr_ultraheat_t230.hex). Its values are BCD.
    const LANDIS_GYR_ULTRAHEAT_T230: &str = "68 E2 E2 68 08 00 72 05 02 66 66 A7 32 07 04 01 10 00 \
        00 09 74 04 09 70 08 0C 06 00 00 00 00 0C 14 00 00 00 00 0B 2D 00 00 00 0B 3B 00 00 00 \
        0B 5A 95 01 00 0B 5E 97 01 00 0B 62 02 00 F0 0C 78 05 02 66 66 89 10 71 07 3C 22 69 37 00 \
        00 0C 22 69 37 00 00 0C 26 00 00 00 00 8C 90 10 06 00 00 00 00 9B 10 2D 00 00 00 9B 10 3B \
        00 00 00 9B 10 5A 07 03 00 9B 10 5E 07 05 00 94 10 AD 6F 00 00 00 00 94 10 BB 6F 00 00 00 \
        00 94 10 DA 6F 32 14 7A 18 94 10 DE 6F 2B 0B 69 18 4C 06 00 00 00 00 4C 14 00 00 00 00 7C \
        22 69 34 00 00 4C 26 00 00 00 00 CC 90 10 06 00 00 00 00 DB 10 2D 00 00 00 DB 10 3B 00 00 \
        00 DB 10 5A 07 03 00 DB 10 5E 07 05 00 84 8F 0F 6D 00 00 E1 F1 04 6D 04 0C 8D 11 0F 09 07 \
        00 66 01 7D 16";

    /// Our SensoStar U's first reply to `POLL` (2026-12-24). It has counted
    /// nothing yet, and both sensors are at 21 °C.
    const SENSOSTAR_U: &str = "68 37 37 68 08 00 72 15 68 65 63 C5 14 00 04 91 10 00 00 \
        04 06 00 00 00 00 04 13 00 00 00 00 04 2B 00 00 00 00 04 3B 00 00 00 00 \
        02 5B 15 00 02 5F 15 00 02 61 0E 00 01 FD 17 10 4A 16";

    /// Byte for byte as esphome-sensostar sends them
    /// (components/SensoStar_MBus/sensostar.cpp), with the checksums it
    /// computes at runtime for the 4th setup frame and the poll.
    #[test]
    fn requests() {
        assert_eq!(SETUP[0], hex("68 08 08 68 53 FE 51 0F 00 00 04 5C 11 16"));
        assert_eq!(
            SETUP[1],
            hex("68 09 09 68 53 FE 51 0F 00 00 00 59 2D 37 16")
        );
        assert_eq!(SETUP[2], hex("68 08 08 68 73 FE 51 0F 00 00 00 5D 2E 16"));
        assert_eq!(
            SETUP[3][..21],
            hex("68 73 73 68 53 FE 51 0F 00 00 06 5C 09 02 00 00 8F AD CE E5 C7")
        );
        assert_eq!(SETUP[3][21..119], [0; 98]);
        assert_eq!(SETUP[3][119..], hex("D4 16"));
        assert_eq!(
            SETUP[4],
            hex("68 09 09 68 53 FE 51 0F 00 00 00 59 0C 16 16")
        );
        assert_eq!(
            POLL,
            hex("68 11 11 68 53 FE 51 0F 00 00 01 59 02 03 04 06 05 07 08 09 0B 42 16")[..]
        );
    }

    #[test]
    fn reply_notes_an_ack() {
        let mut reply = Reply::new();
        assert!(!reply.answered());
        assert!(!reply.push(&[0x00, ACK]));
        assert!(reply.answered());
        assert_eq!(reply.frame(), None);
        // An E5 inside a frame is data, not an ack.
        let frame = frame_with(&[0x01, 0x59, ACK]);
        let mut reply = Reply::new();
        assert!(reply.push(&frame));
        assert!(reply.answered());
        assert!(!reply.acked);
        // A frame alone answers a setup frame, too.
        let mut reply = Reply::new();
        assert!(!reply.push(&frame[..10]));
        assert!(!reply.answered());
        assert!(reply.push(&frame[10..]));
        assert!(reply.answered());
    }

    #[test]
    fn longest_frame() {
        assert_eq!(MAX_FRAME_LEN, 261);
        // L = 255: 3 bytes C, A, CI, the header and idle fillers.
        let frame = frame_with(&[DIF_IDLE_FILLER; 255 - 3 - HEADER_LEN]);
        assert_eq!(frame.len(), MAX_FRAME_LEN);
        assert_eq!(parse(&frame), Ok(Heatmeter::MISSING));
        let mut reply = Reply::new();
        assert!(reply.push(&frame));
        assert_eq!(reply.frame(), Some(&frame[..]));
    }

    #[test]
    fn sensostar_u() {
        assert_eq!(
            parse(&hex(SENSOSTAR_U)),
            Ok(Heatmeter {
                energy: 0,         // 04 06: kWh
                volume: 0,         // 04 13: l
                power: 0,          // 04 2B: W
                flow: 0,           // 04 3B: l/h
                temp_flow: 2110,   // 02 5B: 21 °C, refined to 21.1 °C
                temp_return: 2090, // 02 5F: 21 °C, refined to 20.9 °C
                temp_diff: 14,     // 02 61: 0.14 K
                errors: 0x10,      // 01 FD 17: flow_error
            })
        );
    }

    #[test]
    fn kamstrup_multical_601() {
        assert_eq!(
            parse(&hex(KAMSTRUP_MULTICAL_601)),
            Ok(Heatmeter {
                energy: 37_351,    // 04 06: kWh
                volume: 561_080,   // 04 14: 561.08 m³
                power: 3470,       // 04 2D: 347 × 100 W
                flow: 543,         // 04 3B: l/h
                temp_flow: 10_169, // 04 59: 101.69 °C
                temp_return: 4616, // 04 5D: 46.16 °C
                temp_diff: 5553,   // 04 61: 55.53 K
                errors: u8::MAX,   // no error-flag record
            })
        );
    }

    #[test]
    fn landis_gyr_ultraheat_t230() {
        assert_eq!(
            parse(&hex(LANDIS_GYR_ULTRAHEAT_T230)),
            Ok(Heatmeter {
                energy: 0,
                volume: 0,
                power: 0,
                flow: 0,
                temp_flow: 1950,   // 0B 5A: BCD 195 × 0.1 °C
                temp_return: 1970, // 0B 5E: BCD 197 × 0.1 °C
                temp_diff: -20,    // 0B 62: BCD −2 × 0.1 K
                errors: u8::MAX,   // no error-flag record
            })
        );
    }

    #[test]
    fn energy_units() {
        let energy = |vif, raw| meter(&int4(vif, raw)).energy;
        assert_eq!(energy(0x03, 1_234_567), 1234); // Wh, cut off
        assert_eq!(energy(0x06, 37_351), 37_351); // kWh
        assert_eq!(energy(0x07, 5), 50); // 10 kWh
        assert_eq!(energy(0x0E, 3600), 1000); // MJ
        assert_eq!(energy(0x0B, 3_599_999), 999); // kJ, cut off
        // MWh through the FB table: 0.1 MWh and 1 MWh.
        let mwh = |vife, raw: i32| {
            let mut record = vec![0x04, VIF_EXTENSION_FB, vife];
            record.extend(raw.to_le_bytes());
            meter(&record).energy
        };
        assert_eq!(mwh(0x00, 12_345), 1_234_500);
        assert_eq!(mwh(0x01, 12), 12_000);
        // Other FB codes (here GJ) aren't energy for us.
        assert_eq!(mwh(0x08, 12), u32::MAX);
    }

    #[test]
    fn volume_units() {
        let volume = |vif, raw| meter(&int4(vif, raw)).volume;
        assert_eq!(volume(0x13, 561_080), 561_080); // l
        assert_eq!(volume(0x14, 56_108), 561_080); // 10 l
        assert_eq!(volume(0x16, 561), 561_000); // m³
        assert_eq!(volume(0x12, 5), 0); // 0.5 l, cut off
    }

    #[test]
    fn power_units() {
        let power = |vif, raw| meter(&int4(vif, raw)).power;
        assert_eq!(power(0x2B, 34_709), 3470); // W, cut off
        assert_eq!(power(0x2D, 347), 3470); // 100 W
        assert_eq!(power(0x2E, 35), 3500); // kW
        assert_eq!(power(0x33, 3600), 100); // kJ/h = 1 kW
        assert_eq!(power(0x30, 35_999), 0); // J/h, just under 10 W
    }

    #[test]
    fn flow_units() {
        let flow = |vif, raw| meter(&int4(vif, raw)).flow;
        assert_eq!(flow(0x3B, 543), 543); // l/h
        assert_eq!(flow(0x3E, 2), 2000); // m³/h
        assert_eq!(flow(0x43, 10), 60); // 0.1 l/min
        assert_eq!(flow(0x4B, 1000), 3600); // ml/s
        assert_eq!(flow(0x4E, 2), 7200); // l/s
    }

    #[test]
    fn temperature_units() {
        let temps = |vif, raw| {
            let meter = meter(&int4(vif, raw));
            (meter.temp_flow, meter.temp_return)
        };
        let diff = |vif, raw| meter(&int4(vif, raw)).temp_diff;
        assert_eq!(temps(0x59, 10_169), (10_169, i16::MIN)); // 0.01 °C
        assert_eq!(temps(0x5A, 195), (1950, i16::MIN)); // 0.1 °C
        assert_eq!(temps(0x58, 46_169), (4616, i16::MIN)); // 0.001 °C, cut off
        assert_eq!(temps(0x5B, 46), (4600, i16::MIN)); // °C
        assert_eq!(temps(0x5D, 4616), (i16::MIN, 4616));
        assert_eq!(temps(0x5E, 197), (i16::MIN, 1970));
        // Cut off toward −∞: −0.001 °C is −0.01 °C.
        assert_eq!(temps(0x58, -1), (-1, i16::MIN));
        assert_eq!(diff(0x60, 5539), 553); // 0.001 K, cut off
        assert_eq!(diff(0x61, 14), 14); // 0.01 K
        assert_eq!(diff(0x62, -2), -20); // 0.1 K
        assert_eq!(diff(0x63, 5), 500); // K
    }

    /// The temperatures `parse` gives for whole degrees and a difference in
    /// 0.01 K.
    fn refined(flow: i32, ret: i32, diff: i32) -> (i16, i16) {
        let meter = meter(&[int4(0x5B, flow), int4(0x5F, ret), int4(0x61, diff)].concat());
        assert_eq!(i32::from(meter.temp_diff), diff);
        (meter.temp_flow, meter.temp_return)
    }

    #[test]
    fn whole_degrees_are_refined() {
        // Read from our meter; its display showed 22.82 and 22.24 °C.
        assert_eq!(refined(23, 22, 57), (2280, 2220));
        // The difference says exactly what the whole degrees say.
        assert_eq!(refined(60, 40, 2000), (6000, 4000));
        // Colder flow than return, and below 0 °C.
        assert_eq!(refined(20, 21, -140), (1980, 2120));
        assert_eq!(refined(-1, -2, 60), (-120, -180));
        // The most that rounding can explain: 60.5 and 39.5 °C.
        assert_eq!(refined(60, 40, 2100), (6050, 3950));
    }

    #[test]
    fn refined_temperatures_are_never_worse_than_half_a_degree() {
        // Every pair of true temperatures in 0.01 °C steps over 2 °C, rounded
        // as the meter does it.
        let round = |value: i32| (value + 50).div_euclid(100);
        for flow in 5000..5200 {
            for ret in 4000..4200 {
                let mut meter = Heatmeter {
                    temp_flow: (round(flow) * 100) as i16,
                    temp_return: (round(ret) * 100) as i16,
                    temp_diff: (flow - ret) as i16,
                    ..Heatmeter::MISSING
                };
                refine_temperatures(&mut meter);
                // 0.5 °C, and 0.05 °C from rounding to 0.1 °C.
                assert!((i32::from(meter.temp_flow) - flow).abs() <= 55);
                assert!((i32::from(meter.temp_return) - ret).abs() <= 55);
            }
        }
    }

    #[test]
    fn other_temperatures_stay() {
        // They don't fit the difference: 1.01 °C apart.
        assert_eq!(refined(60, 40, 2101), (6000, 4000));
        // One has decimals already.
        let records = [int4(0x5A, 605), int4(0x5F, 40), int4(0x61, 2070)].concat();
        let decimals = meter(&records);
        assert_eq!((decimals.temp_flow, decimals.temp_return), (6050, 4000));
        // No difference, or no return temperature.
        let records = [int4(0x5B, 60), int4(0x5F, 40)].concat();
        assert_eq!(meter(&records).temp_flow, 6000);
        let records = [int4(0x5B, 60), int4(0x61, 2070)].concat();
        let missing = meter(&records);
        assert_eq!((missing.temp_flow, missing.temp_return), (6000, i16::MIN));
    }

    #[test]
    fn integer_sizes_and_signs() {
        // 1, 2, 3, 6 and 8 bytes, with the sign of the top byte.
        assert_eq!(meter(&[0x01, 0x59, 0xFF]).temp_flow, -1);
        assert_eq!(meter(&[0x02, 0x59, 0x18, 0xFC]).temp_flow, -1000);
        assert_eq!(meter(&[0x03, 0x59, 0xFF, 0xFF, 0xFF]).temp_flow, -1);
        assert_eq!(meter(&[0x03, 0x06, 0x00, 0x00, 0x80]).energy, u32::MAX);
        assert_eq!(
            meter(&[0x06, 0x06, 0x01, 0x02, 0x03, 0x00, 0x00, 0x00]).energy,
            0x03_0201
        );
        assert_eq!(
            meter(&[0x07, 0x13, 0x10, 0x27, 0, 0, 0, 0, 0, 0]).volume,
            10_000
        );
    }

    #[test]
    fn bcd_values() {
        // 8 digits: 37351 kWh.
        assert_eq!(meter(&[0x0C, 0x06, 0x51, 0x73, 0x03, 0x00]).energy, 37_351);
        // 12 digits.
        assert_eq!(
            meter(&[0x0E, 0x13, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00]).volume,
            1
        );
        // A top nibble F: −19.5 °C.
        assert_eq!(meter(&[0x0B, 0x5A, 0x95, 0x01, 0xF0]).temp_flow, -1950);
        // A digit above 9 is no number.
        assert_eq!(
            meter(&[0x0C, 0x06, 0x9A, 0x00, 0x00, 0x00]).energy,
            u32::MAX
        );
        // F only counts as the sign on top.
        assert_eq!(meter(&[0x0A, 0x59, 0xF1, 0x00]).temp_flow, i16::MIN);
    }

    #[test]
    fn values_that_dont_fit_are_missing() {
        assert_eq!(meter(&int4(0x2B, 655_340)).power, 65_534);
        // 65535 is the missing value itself.
        assert_eq!(meter(&int4(0x2B, 655_350)).power, u16::MAX);
        assert_eq!(meter(&int4(0x2B, 700_000)).power, u16::MAX);
        // Negative power or energy.
        assert_eq!(meter(&int4(0x2B, -5)).power, u16::MAX);
        assert_eq!(meter(&int4(0x06, -1)).energy, u32::MAX);
        // 5 × 10^9 kWh.
        assert_eq!(meter(&int4(0x07, 500_000_000)).energy, u32::MAX);
        // −327.67 °C fits, −327.68 °C is the missing value.
        assert_eq!(meter(&int4(0x59, -32_767)).temp_flow, -32_767);
        assert_eq!(meter(&int4(0x59, -32_768)).temp_flow, i16::MIN);
        assert_eq!(meter(&int4(0x59, 40_000)).temp_flow, i16::MIN);
    }

    #[test]
    fn no_numbers() {
        // A float, no data, and a variable-length value: missing.
        assert_eq!(
            meter(&[0x05, 0x06, 0x00, 0x00, 0x80, 0x3F]).energy,
            u32::MAX
        );
        assert_eq!(meter(&[0x00, 0x06]).energy, u32::MAX);
        assert_eq!(meter(&[0x0D, 0x06, 0x02, 0x31, 0x32]).energy, u32::MAX);
    }

    #[test]
    fn only_current_records_count() {
        let current = int4(0x06, 100);
        let not_current: [&[u8]; 9] = [
            &[0x44, 0x06, 1, 0, 0, 0],             // storage 1
            &[0x84, 0x01, 0x06, 1, 0, 0, 0],       // storage 2, in a DIFE
            &[0x84, 0x10, 0x06, 1, 0, 0, 0],       // tariff 1
            &[0x84, 0x40, 0x06, 1, 0, 0, 0],       // subunit 1
            &[0x84, 0x80, 0x40, 0x06, 1, 0, 0, 0], // subunit in a second DIFE
            &[0x14, 0x06, 1, 0, 0, 0],             // maximum
            &[0x24, 0x06, 1, 0, 0, 0],             // minimum
            &[0x34, 0x06, 1, 0, 0, 0],             // error state
            &[0x04, 0x86, 0x3C, 1, 0, 0, 0],       // a VIFE changes the meaning
        ];
        for record in not_current {
            let records = [record, &current[..]].concat();
            assert_eq!(meter(&records).energy, 100, "{record:02x?}");
            // On its own, it fills nothing.
            assert_eq!(meter(record), Heatmeter::MISSING);
        }
        // DIFEs with no bits set still mean "now".
        assert_eq!(meter(&[0x84, 0x80, 0x00, 0x06, 7, 0, 0, 0]).energy, 7);
    }

    #[test]
    fn the_first_current_record_wins() {
        let records = [int4(0x06, 1), int4(0x06, 2)].concat();
        assert_eq!(meter(&records).energy, 1);
        // Even if its value is no number.
        let records = [&[0x0C, 0x06, 0xAA, 0xAA, 0xAA, 0xAA][..], &int4(0x06, 2)].concat();
        assert_eq!(meter(&records).energy, u32::MAX);
        // But not a record of another field.
        let records = [int4(0x14, 1), int4(0x06, 2)].concat();
        assert_eq!(meter(&records).energy, 2);
    }

    #[test]
    fn skips_records_it_doesnt_need() {
        let records = [
            &[0x0C, 0x78, 0x17, 0x58, 0x85, 0x06][..], // fabrication number
            &[0x04, 0x6D, 0x1A, 0x2F, 0x65, 0x11],     // date and time
            &[DIF_IDLE_FILLER, DIF_IDLE_FILLER],
            &[0x0D, 0x78, 0x03, b'A', b'B', b'C'], // variable length, 3 bytes
            &[0x0D, 0x78, 0xE2, 0x01, 0x02],       // variable length, binary
            &[0x01, 0xFD, 0x0E, 0x05],             // firmware version, FD table
            &[0x01, 0xFF, 0x80, 0x01, 0x07],       // manufacturer VIF with VIFEs
            &int4(0x06, 42),
        ]
        .concat();
        assert_eq!(meter(&records).energy, 42);
    }

    #[test]
    fn walk_ends_at_manufacturer_data() {
        for dif in [0x0F, 0x1F] {
            let records = [int4(0x06, 42), vec![dif], int4(0x14, 7)].concat();
            let meter = meter(&records);
            assert_eq!((meter.energy, meter.volume), (42, u32::MAX), "{dif:02x}");
        }
    }

    #[test]
    fn walk_ends_where_it_cant_skip_safely() {
        let endings: [&[u8]; 5] = [
            &[0x02, 0x7C, 0x01, b'x', 0x01, 0x00], // a unit in plain text
            &[0x02, 0xFC, 0x01, 0x01, b'x', 0x01, 0x00],
            &[0x0D, 0x06, 0xF4, 0x00], // variable length with an unknown code
            &[0x3F, 0x00],             // another special function
            &[
                0x84, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00, 0x06,
            ],
        ];
        for ending in endings {
            let records = [&int4(0x06, 42)[..], ending, &int4(0x14, 7)].concat();
            let meter = meter(&records);
            assert_eq!(
                (meter.energy, meter.volume),
                (42, u32::MAX),
                "{ending:02x?}"
            );
        }
    }

    #[test]
    fn a_record_past_the_end_is_dropped() {
        // The energy needs 4 bytes, only 2 come.
        let records = [&int4(0x14, 7)[..], &[0x04, 0x06, 0x01, 0x02]].concat();
        let meter = meter(&records);
        assert_eq!((meter.energy, meter.volume), (u32::MAX, 70));
        // Ending right after a DIF or a VIF with VIFEs is fine, too.
        assert_eq!(parse(&frame_with(&[0x04])).map(|m| m.energy), Ok(u32::MAX));
        assert_eq!(
            parse(&frame_with(&[0x04, 0xFB])).map(|m| m.energy),
            Ok(u32::MAX)
        );
    }

    #[test]
    fn error_flags() {
        let errors = |record: &[u8]| meter(record).errors;
        assert_eq!(errors(&[0x01, 0xFD, 0x17, 0x00]), 0);
        // Low battery and a flow measurement error.
        assert_eq!(errors(&[0x01, 0xFD, 0x17, 0x90]), 0x90);
        // Bits, not a signed number.
        assert_eq!(errors(&[0x01, 0xFD, 0x17, 0x80]), 0x80);
        // Only the lowest byte counts.
        assert_eq!(errors(&[0x02, 0xFD, 0x17, 0x01, 0x01]), 0x01);
        assert_eq!(errors(&[0x04, 0xFD, 0x17, 0x20, 0, 0, 0x80]), 0x20);
        // BCD, no data or another FD code: no flags.
        assert_eq!(errors(&[0x09, 0xFD, 0x17, 0x01]), u8::MAX);
        assert_eq!(errors(&[0x00, 0xFD, 0x17]), u8::MAX);
        assert_eq!(errors(&[0x01, 0xFD, 0x16, 0x01]), u8::MAX);
        // The header's status byte (0x10 in `frame_with`) doesn't count.
        assert_eq!(errors(&[]), u8::MAX);
        // Among other records.
        let records = [
            &int4(0x06, 42)[..],
            &[0x01, 0xFD, 0x17, 0x04],
            &int4(0x14, 7),
        ]
        .concat();
        let meter = meter(&records);
        assert_eq!((meter.energy, meter.errors, meter.volume), (42, 0x04, 70));
    }

    #[test]
    fn bad_frames() {
        let good = frame_with(&int4(0x06, 1));
        assert!(parse(&good).is_ok());
        let changed = |at: usize, byte: u8| {
            let mut frame = good.clone();
            frame[at] = byte;
            frame
        };
        let last = good.len() - 1;
        assert_eq!(parse(&changed(0, 0x10)), Err(Error::Start));
        assert_eq!(parse(&changed(3, 0x00)), Err(Error::Start));
        assert_eq!(parse(&changed(2, good[1] + 1)), Err(Error::Start));
        assert_eq!(
            parse(&changed(last - 1, good[last - 1] ^ 1)),
            Err(Error::Checksum)
        );
        assert_eq!(parse(&changed(last, 0x17)), Err(Error::Stop));
        assert_eq!(parse(&good[..last]), Err(Error::Length));
        assert_eq!(
            parse(&[good.clone(), vec![0x00]].concat()),
            Err(Error::Length)
        );
        assert_eq!(
            parse(&[0x68, 0x02, 0x02, 0x68, 0x08, 0x01, 0x09, 0x16]),
            Err(Error::Length)
        );
        assert_eq!(parse(&[]), Err(Error::Start));
        assert_eq!(parse(&framed(&[0x53, 0xFE, 0x72])), Err(Error::NotData));
        assert_eq!(parse(&framed(&[0x08, 0xFE, 0x76])), Err(Error::Ci));
        assert_eq!(
            parse(&framed(&[0x08, 0xFE, 0x72, 0, 0, 0])),
            Err(Error::Header)
        );
        // The ACD and DFC bits may be set.
        let mut body = good[4..good.len() - 2].to_vec();
        for c in [0x18, 0x28, 0x38] {
            body[0] = c;
            assert!(parse(&framed(&body)).is_ok(), "{c:02x}");
        }
    }

    #[test]
    fn every_error_has_a_reason() {
        for error in [
            Error::Start,
            Error::Length,
            Error::Checksum,
            Error::Stop,
            Error::NotData,
            Error::Ci,
            Error::Header,
        ] {
            assert!(!error.reason().is_empty());
        }
    }

    #[test]
    fn reply_skips_bytes_before_the_frame_and_takes_chunks() {
        let frame = hex(KAMSTRUP_MULTICAL_601);
        let mut reply = Reply::new();
        assert_eq!(reply.frame(), None);
        // Noise on the line before the frame.
        assert!(!reply.push(&[0x00, 0x16, 0xFF]));
        assert_eq!(reply.received(), 0);
        let (first, rest) = frame.split_at(100);
        assert!(!reply.push(&first[..3]));
        assert!(!reply.push(&first[3..]));
        assert_eq!(reply.frame(), None);
        assert_eq!(reply.received(), 100);
        let (middle, last) = rest.split_at(rest.len() - 1);
        assert!(!reply.push(middle));
        // Bytes after the frame are ignored.
        assert!(reply.push(&[last, &[0xE5, 0x68]].concat()));
        assert_eq!(reply.frame(), Some(&frame[..]));
        assert!(reply.push(&[0x00]));
        assert_eq!(reply.received(), frame.len());
    }

    #[test]
    fn reply_starts_over_after_a_bad_header() {
        let frame = frame_with(&int4(0x06, 1));
        let starts: [&[u8]; 4] = [
            &[0x68, 0x10, 0x11],       // the two L differ
            &[0x68, 0x02, 0x02, 0x68], // L < 3
            &[0x68, 0x10, 0x10, 0x00], // no second 68
            &[0x68, 0x68],             // the next 68 starts it
        ];
        for start in starts {
            let mut reply = Reply::new();
            assert!(reply.push(&[start, &frame].concat()), "{start:02x?}");
            assert_eq!(reply.frame(), Some(&frame[..]), "{start:02x?}");
        }
    }
}
