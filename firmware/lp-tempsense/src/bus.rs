//! A 1-Wire bus on one LP/RTC GPIO, bit-banged.
//!
//! The pin's output level stays low; the bus pulls the line low by enabling
//! the output, and lets go by disabling it, so the 4.7 kΩ pull-up takes the
//! line high. That works however the pad's open-drain bit is set. The HP core
//! hands the pin over to the LP/RTC IO with its input enabled. The
//! coprocessor has no interrupts, so no time slot needs a critical section.

use crate::chip;

pub struct LpBus {
    /// The pin's bit in the chip's LP/RTC IO registers.
    mask: u32,
}

impl LpBus {
    /// The bus on `gpio`. Call [`LpBus::release`] before using it.
    pub fn new(gpio: u8) -> Self {
        Self {
            mask: chip::pin_mask(gpio),
        }
    }

    /// Sets the output level low and lets go of the line, so the bus is
    /// idle.
    pub fn release(&mut self) {
        chip::pin_setup(self.mask);
    }

    /// One time slot: pulls the line low for `low_us`, lets go, reads the
    /// line `sample_us` later, then waits `rest_us` more. Returns the line
    /// level.
    fn slot(&mut self, low_us: u32, sample_us: u32, rest_us: u32) -> bool {
        chip::pin_low(self.mask);
        chip::delay_us(low_us);
        chip::pin_release(self.mask);
        chip::delay_us(sample_us);
        let high = chip::pin_is_high(self.mask);
        chip::delay_us(rest_us);
        high
    }
}

impl onewire::Bus for LpBus {
    fn reset(&mut self) -> bool {
        // A device answers the reset by holding the line low.
        !self.slot(480, 70, 410)
    }

    fn write_bit(&mut self, bit: bool) {
        if bit {
            self.slot(chip::WRITE_1_LOW_US, 64, 0);
        } else {
            self.slot(60, 10, 0);
        }
    }

    fn read_bit(&mut self) -> bool {
        // A device sends 0 by holding the line low after we let go. The
        // sample must come within 15 µs of the falling edge, register
        // accesses included.
        self.slot(chip::READ_LOW_US, chip::READ_SAMPLE_US, 55)
    }
}
