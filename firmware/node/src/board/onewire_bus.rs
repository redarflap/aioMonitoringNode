//! 1-Wire buses, bit-banged on open-drain GPIOs.
//!
//! Knows nothing about the devices on the buses. Each time slot runs inside a
//! critical section, so no interrupt can stretch it. The timings follow Maxim
//! AN126 (see `onewire::Bus`), except that a read samples 13 µs after the
//! slot starts instead of 15: the DS18B20's bit is only sure to be valid until
//! 15 µs, and the code itself takes a little time too.

use esp_hal::delay::Delay;
use esp_hal::gpio::{DriveMode, Flex, InputConfig, Level, Output, OutputConfig, Pull};

use crate::config;

/// One 1-Wire bus. It needs a 4.7 kΩ pull-up to 3.3 V: the pin only ever
/// pulls the line low, or lets go of it.
pub struct OneWireBus {
    pin: Flex<'static>,
    delay: Delay,
}

impl OneWireBus {
    /// Sets up `gpio` as an open-drain pin that is also read back.
    pub fn new(gpio: u8) -> Self {
        let mut pin = Flex::new(super::pin(gpio));
        pin.apply_output_config(&OutputConfig::default().with_drive_mode(DriveMode::OpenDrain));
        // The external pull-up does the job; the internal one is too weak.
        pin.apply_input_config(&InputConfig::default().with_pull(Pull::None));
        // High lets go of the line, so the bus starts idle.
        pin.set_high();
        pin.set_output_enable(true);
        pin.set_input_enable(true);
        Self {
            pin,
            delay: Delay::new(),
        }
    }

    /// One time slot: pulls the line low for `low_us`, lets go, reads the line
    /// `sample_us` later, then waits `rest_us` more. Returns the line level.
    fn slot(&mut self, low_us: u32, sample_us: u32, rest_us: u32) -> bool {
        critical_section::with(|_| {
            self.pin.set_low();
            self.delay.delay_micros(low_us);
            self.pin.set_high();
            self.delay.delay_micros(sample_us);
            let high = self.pin.is_high();
            self.delay.delay_micros(rest_us);
            high
        })
    }
}

/// The switch of the buses' power supply. On boards without one, both calls
/// do nothing.
pub struct OneWirePower {
    pin: Option<Output<'static>>,
}

impl OneWirePower {
    /// The supply starts switched off.
    pub fn new() -> Self {
        Self {
            pin: config::ONEWIRE_POWER.map(|gpio| super::output(gpio, Level::Low)),
        }
    }

    /// Switches the supply on, and waits until the sensors are ready.
    pub fn on(&mut self) {
        if let Some(pin) = &mut self.pin {
            pin.set_high();
            Delay::new().delay_millis(onewire::POWER_UP_MS);
        }
    }

    /// Switches the supply off. Only deep-sleep nodes do that.
    #[cfg(feature = "deep-sleep")]
    pub fn off(&mut self) {
        if let Some(pin) = &mut self.pin {
            pin.set_low();
        }
    }
}

impl onewire::Bus for OneWireBus {
    fn reset(&mut self) -> bool {
        // A device answers the reset by holding the line low: its presence pulse.
        !self.slot(480, 70, 410)
    }

    fn write_bit(&mut self, bit: bool) {
        if bit {
            self.slot(6, 64, 0);
        } else {
            self.slot(60, 10, 0);
        }
    }

    fn read_bit(&mut self) -> bool {
        // A device sends 0 by holding the line low after we let go.
        self.slot(3, 10, 53)
    }
}
