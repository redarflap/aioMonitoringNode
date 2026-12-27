//! ESP32-S3 ULP-RISC-V: its ULP timer, halting, waking the HP core, RTC IO
//! and busy delays, via the PAC. The register sequences follow ESP-IDF's
//! `ulp_riscv` (release/v5.4). S3 only; delete this file together with S3
//! support.

use esp_lp_hal::pac::{RTC_CNTL, RTC_IO};

/// Where the `lp-shared` block starts, as the ULP sees it.
pub const BLOCK: usize = lp_shared::address::S3_ULP;

/// The ULP timer counts at most 2^24 − 1 slow-clock cycles: about 123 s at
/// the default 136 kHz. Longer sleeps are split.
pub const MAX_SLEEP_MS: u32 = 100_000;

/// 1-Wire timings that depend on the RTC IO's slow register accesses: the low
/// time of a 1 bit and of a read slot, and when a read samples after letting
/// go. The read values are the legacy ULP's. Tune them on the board if reads
/// fail.
pub const WRITE_1_LOW_US: u32 = 1;
pub const READ_LOW_US: u32 = 3;
pub const READ_SAMPLE_US: u32 = 5;

/// The ULP runs from RC_FAST at 17.5 MHz: 35 cycles per 2 µs.
const CYCLES_PER_2_US: u32 = 35;

/// `RTC_CNTL_STATE0_REG` and `RTC_CNTL_STORE1_REG`, as the ULP sees them.
/// The PAC doesn't have them.
const STATE0: *mut u32 = 0x8018 as *mut u32;
const STORE1: *const u32 = 0x8054 as *const u32;
/// `RTC_CNTL_SW_CPU_INT`: wakes the HP core.
const SW_CPU_INT: u32 = 1 << 0;

/// The largest ULP timer period, in slow-clock cycles.
const MAX_CYCLES: u64 = 0xFF_FFFF;

fn rtc() -> &'static esp_lp_hal::pac::rtc_cntl::RegisterBlock {
    unsafe { &*RTC_CNTL::PTR }
}

fn io() -> &'static esp_lp_hal::pac::rtc_io::RegisterBlock {
    unsafe { &*RTC_IO::PTR }
}

/// esp-lp-hal's startup code already took the ULP out of its monitor state.
pub fn start() {}

/// Sets the ULP timer's period to `ms`, and halts. The timer starts the ULP
/// again when the period has passed since the halt.
pub fn sleep(ms: u32) -> ! {
    // SAFETY: a register read.
    let cal = unsafe { STORE1.read_volatile() };
    let cycles = lp_shared::ms_to_slow_ticks(ms, cal).min(MAX_CYCLES) as u32;
    rtc()
        .rtc_ulp_cp_timer_1()
        .write(|w| unsafe { w.ulp_cp_timer_slp_cycle().bits(cycles) });
    rtc()
        .rtc_ulp_cp_timer()
        .modify(|_, w| w.ulp_cp_slp_timer_en().set_bit());
    halt()
}

/// Wakes the HP core, and halts until it restarts the ULP.
pub fn wake_hp() -> ! {
    stop_timer();
    // SAFETY: a read-modify-write of a register, like ESP-IDF's
    // `ulp_riscv_wakeup_main_processor`.
    unsafe { STATE0.write_volatile(STATE0.read_volatile() | SW_CPU_INT) };
    halt()
}

/// Halts until the HP core restarts the ULP.
pub fn stop() -> ! {
    stop_timer();
    halt()
}

fn stop_timer() {
    rtc()
        .rtc_ulp_cp_timer()
        .modify(|_, w| w.ulp_cp_slp_timer_en().clear_bit());
}

/// Like ESP-IDF's `ulp_riscv_halt`: the next start resets the ULP, so it
/// starts again from the top.
fn halt() -> ! {
    rtc().cocpu_ctrl().modify(|_, w| unsafe {
        w.cocpu_shut_2_clk_dis()
            .bits(0x3F)
            .cocpu_done()
            .set_bit()
            .cocpu_shut_reset_en()
            .set_bit()
    });
    loop {
        core::hint::spin_loop();
    }
}

/// The bit of RTC GPIO `gpio` in the RTC IO registers, whose data starts at
/// bit 10. On the S3, RTC GPIO n is GPIO n.
pub fn pin_mask(gpio: u8) -> u32 {
    1 << (u32::from(gpio) + 10)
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
    unsafe { core::arch::asm!("rdcycle {0}", out(reg) count) };
    count
}
