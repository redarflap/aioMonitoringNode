//! The block that the HP core and the coprocessor share on deep-sleep nodes,
//! and the coprocessor's poll step.
//!
//! The coprocessor polls the DS18B20s and runs the send policy. The HP core
//! reloads it on every wake, which clears the coprocessor's RAM, so the
//! coprocessor keeps all its state in this block. The HP core copies the
//! block out before the reload and writes it back afterwards. The block also
//! carries the node's values the coprocessor needs (intervals, threshold,
//! 1-Wire pins), so the coprocessor program is the same for every node of a
//! chip.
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
use onewire::{Bus, Rom};
use policy::{Decision, Policy};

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

/// The most sensors a [`Block`] has room for: as many as a packet can carry.
/// The xtask keeps every node at or below it.
pub const CAPACITY: usize = 63;

/// The most 1-Wire buses a [`Block`] has room for. The C6's LP core reaches
/// only 8 pins anyway.
pub const MAX_BUSES: usize = 8;

/// The block of every deep-sleep node.
pub type Block = Shared<CAPACITY>;

/// No temperature: the sensor gave no valid reading, or wasn't in the last
/// packet.
pub const NO_TEMP: i16 = i16::MIN;

/// Marks a block the HP core wrote. Other bytes, like the RAM's content
/// after power-on, aren't a block.
const MAGIC: u32 = 0x4C50_5332; // "LPS2"

/// Phases of a poll. Start a conversion on every bus.
const POLL: u8 = 0;
/// The conversion is done: read the sensors and decide.
const READ: u8 = 1;
/// Sleep `sleep_left_ms` more, then poll.
const WAIT: u8 = 2;

/// `power_pin` of a board whose sensors always have power.
const NO_PIN: u8 = 0xFF;

/// The switch of the 1-Wire buses' power supply. On boards without one, both
/// calls do nothing.
pub trait Power {
    /// Switches the supply on, and waits until the sensors are ready
    /// ([`onewire::POWER_UP_MS`]).
    fn on(&mut self);

    /// Switches the supply off.
    fn off(&mut self);
}

/// The block, with room for `N` sensors. The firmware uses [`Block`]; tests
/// use smaller ones.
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
    config: Config,
    /// `N`, so that a block of a firmware with another `N` isn't trusted.
    capacity: u8,
    /// How many 1-Wire buses the board has: the used part of `pins`.
    bus_count: u8,
    /// The GPIO of each 1-Wire bus, in `boards.toml` order.
    pins: [u8; MAX_BUSES],
    /// The GPIO that switches the buses' power (high = on), or [`NO_PIN`].
    power_pin: u8,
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

/// The node's values from `nodes.toml` that the coprocessor needs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Config {
    min_interval_s: u32,
    heartbeat_s: u32,
    /// See [`Config::threshold`]; only if `has_threshold` is 1.
    threshold: u32,
    has_threshold: u8,
}

impl Config {
    /// `threshold` is the `temp` threshold of `ds18b20`, in 1/16 °C. `None`
    /// never triggers a packet, but a sensor that appears or disappears
    /// always does.
    pub const fn new(min_interval_s: u32, heartbeat_s: u32, threshold: Option<u32>) -> Self {
        let (threshold, has_threshold) = match threshold {
            Some(threshold) => (threshold, 1),
            None => (0, 0),
        };
        Self {
            min_interval_s,
            heartbeat_s,
            threshold,
            has_threshold,
        }
    }

    fn threshold(&self) -> Option<u32> {
        (self.has_threshold != 0).then_some(self.threshold)
    }

    /// How long the coprocessor sleeps between the end of one poll and the
    /// start of the next, so that polls are `min_interval` apart.
    fn between_polls_ms(&self) -> u32 {
        self.min_interval_s
            .saturating_mul(1000)
            .saturating_sub(ds18b20::CONVERSION_MS)
    }
}

/// What the coprocessor does after a [`Shared::step`].
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Action {
    /// Halt, and start again after this many ms.
    Sleep(u32),
    /// Wake the HP core to send a packet, and halt until it restarts the
    /// coprocessor.
    WakeHp,
}

/// The coprocessor's timer counts slow-clock ticks. `cal` is the slow
/// clock's period in µs with 19 fractional bits, which esp-hal stores in the
/// chip's `STORE1` register at start-up (ESP-IDF's `RTC_SLOW_CLK_CAL_REG`).
pub fn ms_to_slow_ticks(ms: u32, cal: u32) -> u64 {
    // At most 2^32 ms × 1000 × 2^19 < 2^64, so it can't overflow.
    ((u64::from(ms) * 1000) << 19) / u64::from(cal.max(1))
}

/// [`Shared::push`] has no room for another sensor.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Full;

impl<const N: usize> Shared<N> {
    /// Fails the build if the block doesn't fit into [`SIZE`].
    const FITS: () = assert!(core::mem::size_of::<Self>() <= SIZE);

    /// An empty block for a cold boot: no sensors yet, nothing sent yet,
    /// poll right away. `pins` are the 1-Wire buses' GPIOs, `power_pin` the
    /// one that switches their power, if the board has one.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_BUSES`] pins.
    pub fn new(config: Config, pins: &[u8], power_pin: Option<u8>) -> Self {
        #[allow(clippy::let_unit_value, reason = "evaluates the build-time check")]
        let () = Self::FITS;
        assert!(pins.len() <= MAX_BUSES, "more 1-Wire buses than MAX_BUSES");
        let mut padded = [0; MAX_BUSES];
        padded[..pins.len()].copy_from_slice(pins);
        Self {
            magic: MAGIC,
            since_send_ms: 0,
            sleep_left_ms: 0,
            config,
            // N is at most CAPACITY in the firmware.
            capacity: N as u8,
            bus_count: pins.len() as u8,
            pins: padded,
            power_pin: power_pin.unwrap_or(NO_PIN),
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
            && usize::from(self.bus_count) <= MAX_BUSES
            && usize::from(self.count) <= N
            && self.phase <= WAIT
    }

    /// The GPIO of each 1-Wire bus, in `boards.toml` order.
    pub fn pins(&self) -> &[u8] {
        &self.pins[..usize::from(self.bus_count).min(MAX_BUSES)]
    }

    /// The GPIO that switches the buses' power, if the board has one.
    pub fn power_pin(&self) -> Option<u8> {
        (self.power_pin != NO_PIN).then_some(self.power_pin)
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
    pub fn sent(&mut self, ok: bool) {
        if ok {
            self.last_sent = self.temps;
            self.sent = 1;
        }
        self.tried = 1;
        self.since_send_ms = 0;
        self.wants_packet = 0;
        self.phase = WAIT;
        self.sleep_left_ms = self.config.between_polls_ms();
    }
}

/// The coprocessor's side.
impl<const N: usize> Shared<N> {
    /// One wake of the coprocessor. Either it starts a conversion on every
    /// bus with sensors and sleeps through it, or it reads the sensors and
    /// decides with the send policy, or it sleeps on until the next poll.
    /// `buses` are the buses on [`Shared::pins`], in that order, and `power`
    /// switches [`Shared::power_pin`]: on only from the start of a conversion
    /// until the sensors are read.
    /// `max_sleep_ms` is the longest sleep the coprocessor's timer can do at
    /// once.
    pub fn step<B: Bus, P: Power>(
        &mut self,
        buses: &mut [B],
        power: &mut P,
        max_sleep_ms: u32,
    ) -> Action {
        if self.phase == READ {
            return self.read(buses, power, max_sleep_ms);
        }
        // It's off already, unless the HP core was reset in the middle of a
        // poll: then the pin may still have its old level.
        power.off();
        if self.phase == WAIT && self.sleep_left_ms > 0 {
            let ms = self.sleep_left_ms.min(max_sleep_ms.max(1));
            self.sleep_left_ms -= ms;
            return self.sleep(ms);
        }
        // POLL, or a WAIT that is over.
        if self.count > 0 {
            power.on();
        }
        for (bus, pin) in buses.iter_mut().enumerate() {
            // An empty bus gets no sensors before the next cold boot.
            if self.buses[..self.count()].contains(&(bus as u8)) {
                // A bus without presence pulse: its sensors fail the read.
                let _ = ds18b20::start_conversion(pin);
            }
        }
        self.phase = READ;
        self.sleep(ds18b20::CONVERSION_MS)
    }

    /// Reads every sensor, then asks the send policy.
    fn read<B: Bus, P: Power>(
        &mut self,
        buses: &mut [B],
        power: &mut P,
        max_sleep_ms: u32,
    ) -> Action {
        // Behind a switched supply, every poll starts with a power-on, so
        // every sensor counts as just plugged in: exactly 85 °C may mean that
        // it didn't convert, and is skipped.
        let always_powered = self.power_pin().is_none();
        for i in 0..self.count() {
            self.temps[i] = NO_TEMP;
            let answered = always_powered && self.answered[i] != 0;
            let Some(mut sensor) =
                Rom::new(self.roms[i]).and_then(|rom| Sensor::resume(rom, answered))
            else {
                continue;
            };
            let Some(pin) = buses.get_mut(usize::from(self.buses[i])) else {
                continue;
            };
            if let Ok(temp) = sensor.read(pin) {
                self.temps[i] = temp;
            }
            self.answered[i] = u8::from(sensor.answered());
        }
        power.off();

        let policy = Policy {
            min_interval_s: self.config.min_interval_s,
            heartbeat_s: self.config.heartbeat_s,
        };
        let since_send_s = (self.tried != 0).then_some(self.since_send_ms / 1000);
        // Nothing sent yet counts as a change, so a failed first packet is
        // tried again after `min_interval`.
        let changed = self.sent == 0 || self.changed(self.config.threshold());
        match policy.decide(since_send_s, changed) {
            Decision::Send => {
                self.wants_packet = 1;
                self.phase = POLL;
                Action::WakeHp
            }
            Decision::Wait(_) => {
                // The next poll decides again; the heartbeat is checked
                // there too.
                self.phase = WAIT;
                self.sleep_left_ms = self.config.between_polls_ms();
                self.step(buses, power, max_sleep_ms)
            }
        }
    }

    /// Whether any sensor's temperature changed since the last packet by
    /// more than `threshold`. A sensor that appears or disappears is always
    /// a change, like in `proto::Ds18b20`.
    fn changed(&self, threshold: Option<u32>) -> bool {
        (0..self.count()).any(|i| {
            let (last, now) = (self.last_sent[i], self.temps[i]);
            match (last == NO_TEMP, now == NO_TEMP) {
                (true, true) => false,
                (false, false) => {
                    policy::changed(Some(i64::from(last)), Some(i64::from(now)), threshold)
                }
                _ => true,
            }
        })
    }

    /// Sleeps `ms`, and counts it towards the time since the last packet.
    fn sleep(&mut self, ms: u32) -> Action {
        self.since_send_ms = self.since_send_ms.saturating_add(ms);
        Action::Sleep(ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds18b20::fake::{FakeBus, FakeSensor, rom};
    use std::cell::Cell;
    use std::rc::Rc;

    const A: [u8; 6] = [0x6B, 0x13, 0x9D, 0x07, 0x00, 0x00];
    const B: [u8; 6] = [0x3F, 0xA2, 0x51, 0x0C, 0x00, 0x00];

    const CONFIG: Config = Config::new(60, 600, Some(7));
    /// The longest sleep of the timer in these tests.
    const MAX_SLEEP: u32 = 100_000;

    /// A board whose sensors always have power.
    struct AlwaysOn;

    impl Power for AlwaysOn {
        fn on(&mut self) {}
        fn off(&mut self) {}
    }

    /// An empty block with two buses, on GPIO 3 and 4.
    fn empty<const N: usize>() -> Shared<N> {
        Shared::new(CONFIG, &[3, 4], None)
    }

    fn sensor(serial: [u8; 6]) -> Sensor {
        Sensor::new(Rom::new(rom(serial)).unwrap()).unwrap()
    }

    #[test]
    fn block_has_room_for_a_full_packet() {
        assert_eq!(CAPACITY, <proto::Ds18b20>::CAPACITY);
        assert!(core::mem::size_of::<Block>() <= SIZE);
    }

    #[test]
    fn addresses_are_at_the_top_of_the_ram() {
        assert_eq!(address::C6, 0x5000_3C00);
        assert_eq!(address::S3, 0x5000_1C00);
        assert_eq!(address::S3_ULP, 0x1C00);
    }

    #[test]
    fn new_block_is_valid_and_empty() {
        let block = empty::<4>();
        assert!(block.is_valid());
        assert_eq!(block.pins(), [3, 4]);
        assert_eq!(block.power_pin(), None);
        assert_eq!(
            Shared::<4>::new(CONFIG, &[3, 4], Some(1)).power_pin(),
            Some(1)
        );
        assert!(!block.wants_packet());
        assert_eq!(block.count(), 0);
        assert_eq!(block.readings().count(), 0);
    }

    #[test]
    fn other_bytes_are_no_block() {
        let mut block = empty::<4>();
        block.magic = 0;
        assert!(!block.is_valid());

        let mut block = empty::<4>();
        block.capacity = 3;
        assert!(!block.is_valid());

        let mut block = empty::<4>();
        block.count = 5;
        assert!(!block.is_valid());

        let mut block = empty::<4>();
        block.phase = 3;
        assert!(!block.is_valid());

        let mut block = empty::<4>();
        block.bus_count = 9;
        assert!(!block.is_valid());
    }

    #[test]
    fn push_until_full() {
        let mut block = empty::<2>();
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
        let mut block = empty::<3>();
        block.push(0, &sensor(A)).unwrap();
        block.push(0, &sensor(B)).unwrap();
        block.temps[0] = NO_TEMP;
        block.temps[1] = 344;
        let readings: Vec<_> = block.readings().collect();
        assert_eq!(readings, [(sensor(B).id(), 344)]);
    }

    #[test]
    fn sent_keeps_the_temperatures() {
        let mut block = empty::<2>();
        block.push(0, &sensor(A)).unwrap();
        block.temps[0] = 344;
        block.wants_packet = 1;
        block.since_send_ms = 5000;

        block.sent(true);
        assert_eq!(block.last_sent, [344, NO_TEMP]);
        assert_eq!((block.tried, block.sent, block.wants_packet), (1, 1, 0));
        assert_eq!(block.since_send_ms, 0);
        // The next poll starts after min_interval minus the conversion.
        assert_eq!((block.phase, block.sleep_left_ms), (WAIT, 59_250));
    }

    #[test]
    fn failed_send_keeps_the_last_sent_temperatures() {
        let mut block = empty::<2>();
        block.push(0, &sensor(A)).unwrap();
        block.temps[0] = 344;
        block.since_send_ms = 5000;

        block.sent(false);
        assert_eq!(block.last_sent, [NO_TEMP, NO_TEMP]);
        assert_eq!((block.tried, block.sent), (1, 0));
        // The heartbeat counts from the failed packet too.
        assert_eq!(block.since_send_ms, 0);
    }

    // ms_to_slow_ticks()

    #[test]
    fn slow_ticks_from_the_calibration() {
        // A 136 kHz slow clock: 7.3529 µs per tick.
        let cal = (7.3529 * (1 << 19) as f64) as u32;
        assert_eq!(ms_to_slow_ticks(1000, cal), 136_000);
        assert_eq!(ms_to_slow_ticks(0, cal), 0);
        // A 32 768 Hz crystal: 30.5176 µs per tick.
        let cal = (30.5176 * (1 << 19) as f64) as u32;
        // 60 s are 1 966 080 ticks; the rounded calibration is off by 2.
        assert!(ms_to_slow_ticks(60_000, cal).abs_diff(1_966_080) <= 2);
        // No calibration yet doesn't divide by 0.
        assert!(ms_to_slow_ticks(1, 0) > 0);
    }

    // step()

    /// A cold-boot block with sensor A on bus 0 and B on bus 1, and the
    /// fake buses with them at these temperatures.
    fn cold_boot(a: i16, b: i16) -> (Shared<4>, [FakeBus; 2]) {
        let mut block = empty();
        block.push(0, &sensor(A)).unwrap();
        block.push(1, &sensor(B)).unwrap();
        let buses = [
            FakeBus::new(vec![FakeSensor::new(rom(A), a)]),
            FakeBus::new(vec![FakeSensor::new(rom(B), b)]),
        ];
        (block, buses)
    }

    /// Steps until the coprocessor wakes the HP core, at most `limit` times.
    /// Returns the ms it slept until then, or `None` if it never woke it.
    fn until_wake(block: &mut Shared<4>, buses: &mut [FakeBus], limit: usize) -> Option<u32> {
        let mut slept = 0;
        for _ in 0..limit {
            match block.step(buses, &mut AlwaysOn, MAX_SLEEP) {
                Action::Sleep(ms) => slept += ms,
                Action::WakeHp => return Some(slept),
            }
        }
        None
    }

    /// The temperatures of the HP core's packet.
    fn packet(block: &Shared<4>) -> Vec<(u16, i16)> {
        block.readings().collect()
    }

    #[test]
    fn first_poll_sends() {
        let (mut block, mut buses) = cold_boot(344, 480);
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::Sleep(750)
        );
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::WakeHp
        );
        assert!(block.wants_packet());
        assert_eq!(
            packet(&block),
            [(sensor(A).id(), 344), (sensor(B).id(), 480)]
        );
    }

    #[test]
    fn poll_converts_every_bus_with_sensors() {
        let mut block = empty::<4>();
        block.push(1, &sensor(A)).unwrap();
        let mut buses = [
            FakeBus::new(vec![FakeSensor::new(rom(B), 0)]),
            FakeBus::new(vec![FakeSensor::new(rom(A), 0)]),
        ];
        block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP);
        // Bus 0 has no sensor of the boot search, so it gets no Convert-T.
        assert!(buses[0].written.is_empty());
        assert_eq!(buses[1].written, [vec![0xCC, 0x44]]);
    }

    #[test]
    fn steady_temperatures_wait_for_the_heartbeat() {
        let (mut block, mut buses) = cold_boot(344, 480);
        until_wake(&mut block, &mut buses, 2).unwrap();
        block.sent(true);

        // Polls every 60 s; the 10th is 600 s after the packet.
        let slept = until_wake(&mut block, &mut buses, 100).unwrap();
        assert_eq!(slept, 600_000);
    }

    #[test]
    fn change_after_min_interval_sends_at_the_next_poll() {
        let (mut block, mut buses) = cold_boot(344, 480);
        until_wake(&mut block, &mut buses, 2).unwrap();
        block.sent(true);

        // 0.4375 °C is no change; 0.5 °C is.
        buses[0].sensors[0].temp = 351;
        assert_eq!(until_wake(&mut block, &mut buses, 3), None);
        buses[0].sensors[0].temp = 352;
        until_wake(&mut block, &mut buses, 100).unwrap();
        // Two polls after the packet.
        assert_eq!(block.since_send_ms, 120_000);
        assert_eq!(packet(&block)[0], (sensor(A).id(), 352));
    }

    #[test]
    fn change_before_min_interval_waits_for_it() {
        let (mut block, mut buses) = cold_boot(344, 480);
        until_wake(&mut block, &mut buses, 2).unwrap();
        block.sent(true);
        // The HP core took long to send: the restarted coprocessor reads
        // the change when only 30 s counted since the packet.
        buses[0].sensors[0].temp = 400;
        block.phase = POLL;
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::Sleep(750)
        );
        block.since_send_ms = 30_000;
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::Sleep(59_250)
        );
        // The next poll sends it.
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::Sleep(750)
        );
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::WakeHp
        );
    }

    #[test]
    fn sensor_that_leaves_and_comes_back() {
        let (mut block, mut buses) = cold_boot(344, 480);
        until_wake(&mut block, &mut buses, 2).unwrap();
        block.sent(true);

        // B is unplugged: a change, and the packet leaves it out.
        let b = buses[1].sensors.pop().unwrap();
        until_wake(&mut block, &mut buses, 4).unwrap();
        assert_eq!(packet(&block), [(sensor(A).id(), 344)]);
        block.sent(true);

        // B comes back after the Convert-T, with its power-on 85 °C. Its
        // "answered" flag lives in the block, so it survives the restart
        // after the packet, and the 85 °C is skipped.
        until_wake(&mut block, &mut buses, 1); // the WAIT
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::Sleep(750)
        );
        buses[1].sensors.push(FakeSensor::new(b.rom, b.temp));
        assert_eq!(
            block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP),
            Action::Sleep(59_250)
        );
        assert_eq!(block.temps[1], NO_TEMP);

        // The next poll converts it: B is back, which is a change.
        until_wake(&mut block, &mut buses, 3).unwrap();
        assert_eq!(
            packet(&block),
            [(sensor(A).id(), 344), (sensor(B).id(), 480)]
        );
    }

    #[test]
    fn failed_send_tries_again_after_min_interval() {
        let (mut block, mut buses) = cold_boot(344, 480);
        until_wake(&mut block, &mut buses, 2).unwrap();
        block.sent(false);
        // Nothing went out yet, which counts as a change.
        assert_eq!(until_wake(&mut block, &mut buses, 10), Some(60_000));
    }

    #[test]
    fn long_sleeps_are_split() {
        let mut block = Shared::<4>::new(Config::new(300, 3600, Some(7)), &[3], None);
        block.push(0, &sensor(A)).unwrap();
        let mut buses = [FakeBus::new(vec![FakeSensor::new(rom(A), 344)])];
        block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP);
        block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP);
        block.sent(true);
        // 300 s between polls: 299.25 s of sleep in 3 parts, then the poll.
        let sleeps: Vec<_> = (0..5)
            .map(|_| block.step(&mut buses, &mut AlwaysOn, MAX_SLEEP))
            .collect();
        assert_eq!(
            sleeps,
            [
                Action::Sleep(100_000),
                Action::Sleep(100_000),
                Action::Sleep(99_250),
                Action::Sleep(750),
                Action::Sleep(100_000),
            ]
        );
    }

    #[test]
    fn node_without_sensors_still_sends_its_heartbeat() {
        let mut block = Shared::<4>::new(CONFIG, &[3], None);
        let mut buses = [FakeBus::new(vec![])];
        assert_eq!(until_wake(&mut block, &mut buses, 2), Some(750));
        block.sent(true);
        assert_eq!(until_wake(&mut block, &mut buses, 100), Some(600_000));
        assert_eq!(packet(&block), []);
    }

    // A switched supply

    /// The switch of the supply, and what it feeds.
    #[derive(Clone, Default)]
    struct Supply(Rc<Cell<SupplyState>>);

    #[derive(Clone, Copy, Default)]
    struct SupplyState {
        on: bool,
        /// How often it was switched on.
        starts: u32,
    }

    impl Supply {
        fn is_on(&self) -> bool {
            self.0.get().on
        }

        fn starts(&self) -> u32 {
            self.0.get().starts
        }
    }

    impl Power for Supply {
        fn on(&mut self) {
            assert!(!self.is_on(), "switched on twice");
            self.0.set(SupplyState {
                on: true,
                starts: self.starts() + 1,
            });
        }

        fn off(&mut self) {
            self.0.set(SupplyState {
                on: false,
                ..self.0.get()
            });
        }
    }

    /// A bus behind the supply: its sensors forget their temperature with
    /// every power-on, and nothing may use it while the supply is off.
    struct SwitchedBus {
        bus: FakeBus,
        supply: Supply,
        starts: u32,
    }

    impl Bus for SwitchedBus {
        fn reset(&mut self) -> bool {
            assert!(self.supply.is_on(), "the sensors have no power");
            if self.starts != self.supply.starts() {
                self.starts = self.supply.starts();
                for sensor in &mut self.bus.sensors {
                    *sensor = FakeSensor::new(sensor.rom, sensor.temp);
                }
            }
            self.bus.reset()
        }

        fn write_bit(&mut self, bit: bool) {
            self.bus.write_bit(bit);
        }

        fn read_bit(&mut self) -> bool {
            self.bus.read_bit()
        }
    }

    /// Like [`cold_boot`], with one sensor behind a switched supply.
    fn switched_boot(temp: i16) -> (Shared<4>, [SwitchedBus; 1], Supply) {
        let mut block = Shared::new(CONFIG, &[3], Some(1));
        block.push(0, &sensor(A)).unwrap();
        let supply = Supply::default();
        let bus = SwitchedBus {
            bus: FakeBus::new(vec![FakeSensor::new(rom(A), temp)]),
            supply: supply.clone(),
            starts: 0,
        };
        (block, [bus], supply)
    }

    #[test]
    fn supply_is_on_only_during_a_poll() {
        let (mut block, mut buses, mut supply) = switched_boot(344);
        // On through the conversion, off before the HP core wakes.
        let action = block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!((action, supply.is_on()), (Action::Sleep(750), true));
        let action = block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!((action, supply.is_on()), (Action::WakeHp, false));
        assert_eq!(packet(&block), [(sensor(A).id(), 344)]);
        block.sent(true);

        // Off through the sleep between polls, on for the next one.
        let action = block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!((action, supply.is_on()), (Action::Sleep(59_250), false));
        let action = block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!((action, supply.is_on()), (Action::Sleep(750), true));
        let action = block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!((action, supply.is_on()), (Action::Sleep(59_250), false));
        assert_eq!(supply.starts(), 2);
        assert_eq!(packet(&block), [(sensor(A).id(), 344)]);
    }

    #[test]
    fn supply_left_on_by_a_reset_goes_off() {
        let (mut block, mut buses, mut supply) = switched_boot(344);
        block.sent(true);
        supply.on();
        let action = block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!((action, supply.is_on()), (Action::Sleep(59_250), false));
    }

    #[test]
    fn power_on_value_never_counts_behind_a_switched_supply() {
        let (mut block, mut buses, mut supply) = switched_boot(344);
        for _ in 0..2 {
            // The supply drops out during the conversion, so the sensor
            // starts over with 85 °C, however often it answered before.
            assert_eq!(
                block.step(&mut buses, &mut supply, MAX_SLEEP),
                Action::Sleep(750)
            );
            supply.off();
            supply.on();
            block.step(&mut buses, &mut supply, MAX_SLEEP);
            assert_eq!(block.temps[0], NO_TEMP);
            block.phase = POLL;
        }
        // The next poll goes well.
        block.step(&mut buses, &mut supply, MAX_SLEEP);
        block.step(&mut buses, &mut supply, MAX_SLEEP);
        assert_eq!(block.temps[0], 344);
    }

    #[test]
    fn supply_stays_off_without_sensors() {
        let mut block = Shared::<4>::new(CONFIG, &[3], Some(1));
        let mut supply = Supply::default();
        let mut buses = [FakeBus::new(vec![])];
        for _ in 0..4 {
            block.step(&mut buses, &mut supply, MAX_SLEEP);
        }
        assert_eq!(supply.starts(), 0);
    }
}
