//! ESP32-C6 LP core: its LP timer, halting, waking the HP core, LP IO and
//! busy delays, via the PAC. The register sequences follow ESP-IDF's
//! `ulp_lp_core` (release/v5.4 and v5.5).

use esp_lp_hal::pac::{LP_AON, LP_IO, LP_TIMER, PMU};

/// Where the `lp-shared` block starts. Both cores see the LP SRAM at the
/// same address.
pub const BLOCK: usize = lp_shared::address::C6;

/// The LP timer counts 48 bits of slow-clock ticks, so no sleep is too long.
pub const MAX_SLEEP_MS: u32 = u32::MAX;

/// 1-Wire timings that depend on the LP IO's register accesses: the low time
/// of a 1 bit and of a read slot, and when a read samples after letting go.
/// Tune them on the board if reads fail.
pub const WRITE_1_LOW_US: u32 = 5;
pub const READ_LOW_US: u32 = 2;
pub const READ_SAMPLE_US: u32 = 8;

/// The LP core runs from RC_FAST, 17.5 MHz nominal; ESP-IDF's delays guess
/// 16 MHz. Counting with the faster clock makes a delay longer, never
/// shorter, if the clock is slower: the 480 µs reset pulse must not shrink.
const CYCLES_PER_2_US: u32 = 35;

/// The LP core's wake-up sources, in `PMU.lp_cpu_pwr1.lp_cpu_wakeup_en`.
const WAKE_ON_LP_TIMER: u16 = 1 << 4;
const WAKE_ON_NOTHING: u16 = 0;

fn pmu() -> &'static esp_lp_hal::pac::pmu::RegisterBlock {
    unsafe { &*PMU::PTR }
}

fn timer() -> &'static esp_lp_hal::pac::lp_timer::RegisterBlock {
    unsafe { &*LP_TIMER::PTR }
}

fn io() -> &'static esp_lp_hal::pac::lp_io::RegisterBlock {
    unsafe { &*LP_IO::PTR }
}

/// Clears what woke the LP core, like ESP-IDF's
/// `ulp_lp_core_update_wakeup_cause`: the timer alarm and the HP core's
/// trigger.
pub fn start() {
    timer()
        .lp_int_clr()
        .write(|w| w.main_timer().clear_bit_by_one());
    pmu()
        .lp_int_clr()
        .write(|w| w.hp_sw_trigger().clear_bit_by_one());
}

/// Arms the LP timer's second comparator for `ms` from now (esp-hal uses the
/// first one for the HP core's sleep), and halts until it fires.
pub fn sleep(ms: u32) -> ! {
    let cal = unsafe { &*LP_AON::PTR }.store1().read().bits();
    let ticks = lp_shared::ms_to_slow_ticks(ms, cal);

    // Latch the counter, then read it.
    timer()
        .update()
        .modify(|_, w| w.main_timer_update().set_bit());
    let low = timer().main_buf0_low().read().main_timer_buf0_low().bits();
    let high = timer()
        .main_buf0_high()
        .read()
        .main_timer_buf0_high()
        .bits();
    let target = ((u64::from(high) << 32) | u64::from(low)) + ticks;

    timer()
        .lp_int_clr()
        .write(|w| w.main_timer().clear_bit_by_one());
    timer()
        .tar1_low()
        .write(|w| unsafe { w.main_timer_tar_low1().bits(target as u32) });
    timer().tar1_high().write(|w| unsafe {
        w.main_timer_tar_high1()
            .bits((target >> 32) as u16)
            .main_timer_tar_en1()
            .set_bit()
    });
    halt(WAKE_ON_LP_TIMER)
}

/// Wakes the HP core, and halts until it restarts the LP core.
pub fn wake_hp() -> ! {
    disarm();
    pmu()
        .hp_lp_cpu_comm()
        .write(|w| w.lp_trigger_hp().set_bit());
    halt(WAKE_ON_NOTHING)
}

/// Halts until the HP core restarts the LP core.
pub fn stop() -> ! {
    disarm();
    halt(WAKE_ON_NOTHING)
}

fn disarm() {
    timer()
        .tar1_high()
        .modify(|_, w| w.main_timer_tar_en1().clear_bit());
}

/// Sets the wake-up sources, then asks the PMU to power the LP core down.
/// The next wake resets it, so it starts again from the top.
fn halt(wake: u16) -> ! {
    // `modify`, not `write`: a write would also clear the other field.
    pmu()
        .lp_cpu_pwr1()
        .modify(|_, w| unsafe { w.lp_cpu_wakeup_en().bits(wake) });
    pmu()
        .lp_cpu_pwr1()
        .modify(|_, w| w.lp_cpu_sleep_req().set_bit());
    loop {
        core::hint::spin_loop();
    }
}

/// The bit of LP GPIO `gpio` in the LP IO registers.
pub fn pin_mask(gpio: u8) -> u32 {
    1 << gpio
}

/// Output level low, output off: the line is released.
pub fn pin_setup(mask: u32) {
    io().out_w1tc().write(|w| unsafe { w.bits(mask) });
    io().enable_w1tc().write(|w| unsafe { w.bits(mask) });
}

/// Drives the pin high or low. The level stays while the coprocessor is
/// halted.
pub fn pin_drive(mask: u32, high: bool) {
    if high {
        io().out_w1ts().write(|w| unsafe { w.bits(mask) });
    } else {
        io().out_w1tc().write(|w| unsafe { w.bits(mask) });
    }
    io().enable_w1ts().write(|w| unsafe { w.bits(mask) });
}

pub fn pin_low(mask: u32) {
    io().enable_w1ts().write(|w| unsafe { w.bits(mask) });
}

pub fn pin_release(mask: u32) {
    io().enable_w1tc().write(|w| unsafe { w.bits(mask) });
}

pub fn pin_is_high(mask: u32) -> bool {
    io().in_().read().bits() & mask != 0
}

/// Busy-waits at least `us` µs.
pub fn delay_us(us: u32) {
    let cycles = us * CYCLES_PER_2_US / 2;
    let start = cycle_count();
    while cycle_count().wrapping_sub(start) < cycles {}
}

fn cycle_count() -> u32 {
    let count: u32;
    // SAFETY: reading the cycle counter has no side effects.
    unsafe { core::arch::asm!("csrr {0}, mcycle", out(reg) count) };
    count
}
