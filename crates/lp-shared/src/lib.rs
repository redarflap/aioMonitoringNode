//! The block that the HP core and the coprocessor share on deep-sleep nodes.
//!
//! The coprocessor polls the DS18B20s and runs the send policy. The HP core
//! reloads it on every wake, which clears the coprocessor's RAM, so the
//! coprocessor keeps all its state in this block. The HP core copies the
//! block out before the reload and writes it back afterwards.
//!
//! The block lives at a fixed address at the top of the coprocessor's RAM
//! (see [`address`]). It holds only integers and arrays of them, in a
//! `#[repr(C)]` struct, so both compilers lay it out the same way (Xtensa or
//! RISC-V for the HP core, RISC-V for the coprocessor), and any bytes in
//! that memory are a valid `Shared`. Flags are `u8`s for the same reason.
//!
//! No alloc, no floats and no `core::fmt`, so it stays small for the
//! coprocessor.
#![cfg_attr(not(test), no_std)]

use ds18b20::Sensor;
use onewire::Rom;

/// The bytes at the top of the coprocessor's RAM that its linker script
/// keeps free for the block.
pub const SIZE: usize = 1024;

/// Where the block starts, as each core sees it.
pub mod address {
    /// ESP32-C6: the top of the 16 KB LP SRAM. Both cores see it at the same
    /// address.
    pub const C6: usize = 0x5000_4000 - super::SIZE;
    /// ESP32-S3, as the HP core sees it: the top of the 8 KB RTC slow
    /// memory. S3 only.
    pub const S3: usize = 0x5000_2000 - super::SIZE;
    /// ESP32-S3, as the ULP sees it: the same memory, which starts at 0 for
    /// the ULP. S3 only.
    pub const S3_ULP: usize = 0x2000 - super::SIZE;
}

/// No temperature: the sensor gave no valid reading, or wasn't in the last
/// packet.
pub const NO_TEMP: i16 = i16::MIN;

/// Marks a block the HP core wrote. Other bytes, like the RAM's content
/// after power-on, aren't a block.
const MAGIC: u32 = 0x4C50_5331; // "LPS1"

/// Phases of a poll. Start a conversion on every bus.
const POLL: u8 = 0;
/// Sleep `sleep_left_ms` more, then poll.
const WAIT: u8 = 2;

/// The block, with room for `N` sensors: the node's 1-Wire buses ×
/// `max_per_bus`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Shared<const N: usize> {
    /// [`MAGIC`] once the HP core wrote the block.
    magic: u32,
    /// Time since the last packet (sent or failed), in ms: the sum of the
    /// coprocessor's sleeps since then.
    since_send_ms: u32,
    /// What's left of a sleep that is longer than the timer allows at once.
    sleep_left_ms: u32,
    /// `N`, so that a block of a firmware with another `N` isn't trusted.
    capacity: u8,
    /// How many sensors the boot search found: the used part of the arrays.
    count: u8,
    /// [`POLL`], [`READ`] or [`WAIT`].
    phase: u8,
    /// 1 once a packet was tried, even a failed one.
    tried: u8,
    /// 1 once a packet went out.
    sent: u8,
    /// 1 when the coprocessor woke the HP core to send a packet.
    wants_packet: u8,
    /// Each sensor's ROM code, in wire order.
    roms: [[u8; 8]; N],
    /// Each sensor's bus: its index in the board's `onewire` list.
    buses: [u8; N],
    /// Each sensor's [`Sensor::answered`], as 0 or 1.
    answered: [u8; N],
    /// The latest poll, in 1/16 °C, or [`NO_TEMP`].
    temps: [i16; N],
    /// What the last packet that went out carried, or [`NO_TEMP`].
    last_sent: [i16; N],
}

/// The node's values from `nodes.toml`, and the chip's timer limit. Both
/// cores build it from the same `AIO_*` vars.
pub struct Config {
    pub min_interval_s: u32,
    pub heartbeat_s: u32,
    /// The `temp` threshold of `ds18b20`, in 1/16 °C. `None` never triggers
    /// a packet, but a sensor that appears or disappears always does.
    pub threshold: Option<u32>,
    /// The longest sleep the coprocessor's timer can do at once, in ms.
    pub max_sleep_ms: u32,
}

impl Config {
    /// How long the coprocessor sleeps between the end of one poll and the
    /// start of the next, so that polls are `min_interval` apart.
    fn between_polls_ms(&self) -> u32 {
        self.min_interval_s
            .saturating_mul(1000)
            .saturating_sub(ds18b20::CONVERSION_MS)
    }
}

/// [`Shared::push`] has no room for another sensor.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Full;

impl<const N: usize> Shared<N> {
    /// Fails the build if the block doesn't fit into [`SIZE`].
    const FITS: () = assert!(core::mem::size_of::<Self>() <= SIZE);

    /// An empty block for a cold boot: no sensors, nothing sent yet, poll
    /// right away.
    pub const fn new() -> Self {
        #[allow(clippy::let_unit_value, reason = "evaluates the build-time check")]
        let () = Self::FITS;
        Self {
            magic: MAGIC,
            since_send_ms: 0,
            sleep_left_ms: 0,
            // The xtask keeps N far below 256: a packet has room for 63
            // sensors.
            capacity: N as u8,
            count: 0,
            phase: POLL,
            tried: 0,
            sent: 0,
            wants_packet: 0,
            roms: [[0; 8]; N],
            buses: [0; N],
            answered: [0; N],
            temps: [NO_TEMP; N],
            last_sent: [NO_TEMP; N],
        }
    }

    /// Adds a sensor that the boot search found on bus number `bus`.
    pub fn push(&mut self, bus: u8, sensor: &Sensor) -> Result<(), Full> {
        let i = usize::from(self.count);
        if i == N {
            return Err(Full);
        }
        self.roms[i] = sensor.rom().bytes();
        self.buses[i] = bus;
        self.answered[i] = u8::from(sensor.answered());
        self.count += 1;
        Ok(())
    }

    /// Whether these bytes are a block that the HP core wrote, for the same
    /// `N`. Check it before trusting a block read from memory.
    pub fn is_valid(&self) -> bool {
        self.magic == MAGIC
            && usize::from(self.capacity) == N
            && usize::from(self.count) <= N
            && self.phase <= WAIT
    }

    /// Whether the coprocessor woke the HP core to send a packet.
    pub fn wants_packet(&self) -> bool {
        self.wants_packet != 0
    }

    /// How many sensors the boot search found.
    pub fn count(&self) -> usize {
        usize::from(self.count)
    }

    /// The latest poll, as `(sensor_id, temp)` per sensor with a valid
    /// reading, in search order. `temp` is in 1/16 °C.
    pub fn readings(&self) -> impl Iterator<Item = (u16, i16)> + '_ {
        (0..self.count()).filter_map(|i| {
            let rom = Rom::new(self.roms[i])?;
            (self.temps[i] != NO_TEMP).then(|| (ds18b20::sensor_id(&rom), self.temps[i]))
        })
    }

    /// Call after the HP core tried to send the packet: `ok` if it went out.
    /// A failed packet keeps the last sent temperatures, so the change goes
    /// out again after `min_interval`; the heartbeat counts from it too.
    /// The restarted coprocessor first sleeps, so that its next poll is
    /// `min_interval` away.
    pub fn sent(&mut self, ok: bool, config: &Config) {
        if ok {
            self.last_sent = self.temps;
            self.sent = 1;
        }
        self.tried = 1;
        self.since_send_ms = 0;
        self.wants_packet = 0;
        self.phase = WAIT;
        self.sleep_left_ms = config.between_polls_ms();
    }
}

impl<const N: usize> Default for Shared<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds18b20::fake::rom;

    const A: [u8; 6] = [0x6B, 0x13, 0x9D, 0x07, 0x00, 0x00];
    const B: [u8; 6] = [0x3F, 0xA2, 0x51, 0x0C, 0x00, 0x00];

    const CONFIG: Config = Config {
        min_interval_s: 60,
        heartbeat_s: 600,
        threshold: Some(7),
        max_sleep_ms: 100_000,
    };

    fn sensor(serial: [u8; 6]) -> Sensor {
        Sensor::new(Rom::new(rom(serial)).unwrap()).unwrap()
    }

    #[test]
    fn largest_block_fits() {
        // The most sensors a packet can carry, so the most the xtask allows.
        const MAX: usize = <proto::Ds18b20>::CAPACITY;
        assert!(core::mem::size_of::<Shared<MAX>>() <= SIZE);
    }

    #[test]
    fn addresses_are_at_the_top_of_the_ram() {
        assert_eq!(address::C6, 0x5000_3C00);
        assert_eq!(address::S3, 0x5000_1C00);
        assert_eq!(address::S3_ULP, 0x1C00);
    }

    #[test]
    fn new_block_is_valid_and_empty() {
        let block = Shared::<4>::new();
        assert!(block.is_valid());
        assert!(!block.wants_packet());
        assert_eq!(block.count(), 0);
        assert_eq!(block.readings().count(), 0);
    }

    #[test]
    fn other_bytes_are_no_block() {
        let mut block = Shared::<4>::new();
        block.magic = 0;
        assert!(!block.is_valid());

        let mut block = Shared::<4>::new();
        block.capacity = 3;
        assert!(!block.is_valid());

        let mut block = Shared::<4>::new();
        block.count = 5;
        assert!(!block.is_valid());

        let mut block = Shared::<4>::new();
        block.phase = 3;
        assert!(!block.is_valid());
    }

    #[test]
    fn push_until_full() {
        let mut block = Shared::<2>::new();
        assert_eq!(block.push(0, &sensor(A)), Ok(()));
        assert_eq!(block.push(1, &sensor(B)), Ok(()));
        assert_eq!(block.push(1, &sensor(B)), Err(Full));
        assert_eq!(block.count(), 2);
        assert_eq!(block.roms[1], rom(B));
        assert_eq!(block.buses, [0, 1]);
        assert_eq!(block.answered, [1, 1]);
    }

    #[test]
    fn readings_skip_sensors_without_a_temperature() {
        let mut block = Shared::<3>::new();
        block.push(0, &sensor(A)).unwrap();
        block.push(0, &sensor(B)).unwrap();
        block.temps[0] = NO_TEMP;
        block.temps[1] = 344;
        let readings: Vec<_> = block.readings().collect();
        assert_eq!(readings, [(sensor(B).id(), 344)]);
    }

    #[test]
    fn sent_keeps_the_temperatures() {
        let mut block = Shared::<2>::new();
        block.push(0, &sensor(A)).unwrap();
        block.temps[0] = 344;
        block.wants_packet = 1;
        block.since_send_ms = 5000;

        block.sent(true, &CONFIG);
        assert_eq!(block.last_sent, [344, NO_TEMP]);
        assert_eq!((block.tried, block.sent, block.wants_packet), (1, 1, 0));
        assert_eq!(block.since_send_ms, 0);
        // The next poll starts after min_interval minus the conversion.
        assert_eq!((block.phase, block.sleep_left_ms), (WAIT, 59_250));
    }

    #[test]
    fn failed_send_keeps_the_last_sent_temperatures() {
        let mut block = Shared::<2>::new();
        block.push(0, &sensor(A)).unwrap();
        block.temps[0] = 344;
        block.since_send_ms = 5000;

        block.sent(false, &CONFIG);
        assert_eq!(block.last_sent, [NO_TEMP, NO_TEMP]);
        assert_eq!((block.tried, block.sent), (1, 0));
        // The heartbeat counts from the failed packet too.
        assert_eq!(block.since_send_ms, 0);
    }
}
