//! The battery voltage of a battery-powered node.

use defmt::info;
use proto::Battery;

use crate::config;
#[cfg(not(feature = "deep-sleep"))]
pub use always_on::{LATEST, task};

/// How many readings one sample averages, to smooth out the ADC's noise.
const READINGS: u32 = 8;

/// The battery's ADC pin, ready to read. `board` builds it for the pin in
/// boards.toml.
pub trait BatteryAdc {
    /// The voltage at the pin in mV, not yet multiplied by the divider.
    fn read_mv(&mut self) -> u16;
}

/// The task of an always-on node. A deep-sleep node calls [`sample`] once
/// per wake instead.
#[cfg(not(feature = "deep-sleep"))]
mod always_on {
    use core::cell::Cell;

    use embassy_sync::blocking_mutex::Mutex;
    use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
    use embassy_time::{Duration, Timer};
    use proto::Battery;

    use super::{BatteryAdc, sample};
    use crate::{config, report};

    /// The latest sample, for the report task. `NOT_MEASURED` until the first
    /// one.
    pub static LATEST: Mutex<CriticalSectionRawMutex, Cell<Battery>> =
        Mutex::new(Cell::new(Battery::NOT_MEASURED));

    /// Samples the battery every `HEARTBEAT_S` seconds, stores the result in
    /// `LATEST` and wakes the report task.
    #[embassy_executor::task]
    pub async fn task(adc: &'static mut dyn BatteryAdc) {
        loop {
            let battery = sample(adc);
            LATEST.lock(|latest| latest.set(battery));
            report::NEW_DATA.signal(());
            Timer::after(Duration::from_secs(config::HEARTBEAT_S.into())).await;
        }
    }
}

/// One sample: the battery voltage, from the average of `READINGS` readings.
pub fn sample(adc: &mut dyn BatteryAdc) -> Battery {
    let pin_mv = average_mv(adc);
    let battery_mv = behind_divider(pin_mv);
    info!(
        "battery: {} mV (pin {} mV, divider {}/1000)",
        battery_mv,
        pin_mv,
        config::BATTERY_DIVIDER_PERMILLE
    );
    Battery::from_millivolts(battery_mv)
}

/// The pin voltage in mV, averaged over `READINGS` readings and rounded.
fn average_mv(adc: &mut dyn BatteryAdc) -> u16 {
    let sum: u32 = (0..READINGS).map(|_| u32::from(adc.read_mv())).sum();
    // The average of u16 values always fits into a u16.
    ((sum + READINGS / 2) / READINGS) as u16
}

/// The battery voltage in mV for `pin_mv` at the pin, rounded. Saturates at
/// `u16::MAX`, which `Battery` clamps to 5.08 V anyway.
fn behind_divider(pin_mv: u16) -> u16 {
    // u64, so the multiplication can't overflow, even for a large divider.
    let mv = (u64::from(pin_mv) * u64::from(config::BATTERY_DIVIDER_PERMILLE) + 500) / 1000;
    u16::try_from(mv).unwrap_or(u16::MAX)
}
