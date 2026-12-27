//! The switch of the 1-Wire buses' power supply, on one LP/RTC GPIO.

use crate::chip;

pub struct LpPower {
    /// The pin's bit in the chip's LP/RTC IO registers. `None` on boards
    /// whose sensors always have power.
    mask: Option<u32>,
}

impl LpPower {
    /// Leaves the pin's level alone: this program restarts in the middle of
    /// a poll, while the supply is on.
    pub fn new(gpio: Option<u8>) -> Self {
        Self {
            mask: gpio.map(chip::pin_mask),
        }
    }
}

impl lp_shared::Power for LpPower {
    fn on(&mut self) {
        if let Some(mask) = self.mask {
            chip::pin_drive(mask, true);
            chip::delay_us(onewire::POWER_UP_MS * 1000);
        }
    }

    fn off(&mut self) {
        if let Some(mask) = self.mask {
            chip::pin_drive(mask, false);
        }
    }
}
