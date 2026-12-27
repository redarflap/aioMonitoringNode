//! The DS18B20 poller on the coprocessor of deep-sleep nodes: the C6's LP
//! core, or the S3's ULP-RISC-V.
//!
//! The HP core loads this program, writes the `lp-shared` block and starts
//! it. Each start is one wake, from the top: `Shared::step` polls or decides,
//! then the program arms its timer and halts, or wakes the HP core and halts
//! without a timer, until the HP core restarts it. All state lives in the
//! block; the program's own RAM is cleared by every reload.
//!
//! The same program runs on every node of a chip: the node's values come in
//! the block.
#![no_std]
#![no_main]

mod bus;
#[cfg_attr(feature = "esp32c6", path = "c6.rs")]
#[cfg_attr(feature = "esp32s3", path = "s3.rs")]
mod chip;
mod power;

use esp_lp_hal::prelude::*;
use lp_shared::{Action, Block, MAX_BUSES};

use crate::bus::LpBus;
use crate::power::LpPower;

#[entry]
fn main() -> ! {
    chip::start();

    // SAFETY: the linker script keeps this memory free for the block. The HP
    // core writes it only before it starts this program, and reads it only
    // after this program woke it and halted, so nothing else touches it now.
    let block = unsafe { &mut *(chip::BLOCK as *mut Block) };
    if !block.is_valid() {
        // Nothing to poll. The HP core's backup timer reloads everything.
        chip::stop();
    }

    let pins = block.pins();
    let count = pins.len();
    let mut buses: [LpBus; MAX_BUSES] =
        core::array::from_fn(|i| LpBus::new(pins.get(i).copied().unwrap_or(0)));
    for bus in &mut buses[..count] {
        bus.release();
    }

    let mut power = LpPower::new(block.power_pin());

    match block.step(&mut buses[..count], &mut power, chip::MAX_SLEEP_MS) {
        Action::Sleep(ms) => chip::sleep(ms),
        Action::WakeHp => chip::wake_hp(),
    }
}

/// Stops without waking anything. The HP core's backup timer reloads
/// everything.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    chip::stop()
}
