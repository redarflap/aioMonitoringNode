//! DS18B20 temperature sensors on the board's 1-Wire buses.
//!
//! At start-up, each bus is searched once for DS18B20s, at most
//! `DS18B20_MAX_PER_BUS` per bus. The log shows each sensor's ROM code and
//! `sensor_id`, so you can tell which HA sensor is which physical one. After
//! that, it polls only those sensors, every `min_interval`, and never
//! searches again, to save energy: a newly added sensor shows up after a
//! reset. Polling isn't sending: the report task decides whether a poll is
//! worth a packet.
//!
//! On a deep-sleep node the HP core only searches, at a cold boot; the
//! coprocessor polls the sensors it found (see `crate::sleep`).

use defmt::{info, warn};
use ds18b20::Sensor;
use heapless::Vec;
use onewire::SearchError;
use proto::Ds18b20;

#[cfg(not(feature = "deep-sleep"))]
pub use always_on::{LATEST, task};

use crate::board::OneWireBus;
use crate::config;

/// The most sensors the node polls.
pub const MAX_SENSORS: usize = config::ONEWIRE_BUSES * config::DS18B20_MAX_PER_BUS;

// A packet must have room for them. The xtask already checks that the whole
// packet fits.
const _: () = assert!(MAX_SENSORS <= <Ds18b20>::CAPACITY);

/// The section, with room for this node's sensors only, so that its copies
/// stay small.
pub type Section = Ds18b20<MAX_SENSORS>;

/// A sensor the search found, and the index of its bus.
pub struct Found {
    pub bus: usize,
    pub sensor: Sensor,
}

/// Adds the DS18B20s on bus number `bus` to `found`: at most
/// `DS18B20_MAX_PER_BUS` of them, and only if no other sensor in `found` has
/// the same `sensor_id`.
pub fn search(bus: usize, pin: &mut OneWireBus, found: &mut Vec<Found, MAX_SENSORS>) {
    let gpio = config::ONEWIRE_PINS[bus];
    let mut on_bus = 0;
    for result in onewire::search(pin) {
        let rom = match result {
            Ok(rom) => rom,
            Err(e) => {
                // The search ends here; the ROMs found so far are good.
                warn!(
                    "ds18b20: GPIO {}: search stopped: {=str}",
                    gpio,
                    search_error(e)
                );
                break;
            }
        };
        let Some(sensor) = Sensor::new(rom) else {
            info!(
                "ds18b20: GPIO {}: {=[u8]:02x} isn't a DS18B20, skipped",
                gpio,
                rom.bytes()
            );
            continue;
        };
        let id = sensor.id();
        if on_bus == config::DS18B20_MAX_PER_BUS {
            warn!(
                "ds18b20: GPIO {}: {=[u8]:02x} ({=u16:04x}) skipped: more than \
                 max_per_bus = {} sensors; raise it in nodes.toml",
                gpio,
                rom.bytes(),
                id,
                config::DS18B20_MAX_PER_BUS
            );
            continue;
        }
        if found.iter().any(|other| other.sensor.id() == id) {
            warn!(
                "ds18b20: GPIO {}: {=[u8]:02x} skipped: another sensor already has \
                 sensor_id {=u16:04x}",
                gpio,
                rom.bytes(),
                id
            );
            continue;
        }
        info!(
            "ds18b20: GPIO {}: {=[u8]:02x} is sensor_id {=u16:04x}",
            gpio,
            rom.bytes(),
            id
        );
        // Can't fail: each bus adds at most DS18B20_MAX_PER_BUS sensors.
        let _ = found.push(Found { bus, sensor });
        on_bus += 1;
    }
    info!("ds18b20: GPIO {}: {} sensors", gpio, on_bus);
}

fn search_error(e: SearchError) -> &'static str {
    match e {
        SearchError::NoAnswer => "no device answered (one left the bus?)",
        SearchError::BadRom => "bad ROM code (misread bit or shorted bus?)",
    }
}

/// The task of an always-on node: it searches and polls on the HP core.
#[cfg(not(feature = "deep-sleep"))]
mod always_on {
    use core::cell::RefCell;

    use defmt::{info, warn};
    use ds18b20::ReadError;
    use embassy_sync::blocking_mutex::Mutex;
    use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
    use embassy_time::{Duration, Ticker, Timer};
    use heapless::Vec;

    use super::{Celsius, Found, Section, search};
    use crate::board::OneWireBus;
    use crate::{config, report};

    /// The latest poll, for the report task. `None` until the first poll is
    /// done, so the first packet already carries the temperatures.
    pub static LATEST: Mutex<CriticalSectionRawMutex, RefCell<Option<Section>>> =
        Mutex::new(RefCell::new(None));

    /// Searches the buses once, then polls every `MIN_INTERVAL_S` seconds,
    /// stores each poll in `LATEST` and wakes the report task.
    #[embassy_executor::task]
    pub async fn task(mut buses: [OneWireBus; config::ONEWIRE_BUSES]) {
        // Filled in place, so that it lives in the task's future, not on the
        // stack.
        let mut sensors = Vec::new();
        for (bus, pin) in buses.iter_mut().enumerate() {
            search(bus, pin, &mut sensors);
        }
        let mut ticker = Ticker::every(Duration::from_secs(config::MIN_INTERVAL_S.into()));
        loop {
            let section = poll(&mut buses, &mut sensors).await;
            LATEST.lock(|latest| *latest.borrow_mut() = Some(section));
            report::NEW_DATA.signal(());
            ticker.next().await;
        }
    }

    /// One poll: a conversion on every bus with sensors at once, then each
    /// sensor's result. A sensor without a valid reading is left out.
    async fn poll(buses: &mut [OneWireBus], sensors: &mut [Found]) -> Section {
        let mut converting = false;
        for (bus, pin) in buses.iter_mut().enumerate() {
            // An empty bus can't get any sensors before the next reset.
            if !sensors.iter().any(|found| found.bus == bus) {
                continue;
            }
            if ds18b20::start_conversion(pin).is_err() {
                warn!(
                    "ds18b20: GPIO {}: no device answered",
                    config::ONEWIRE_PINS[bus]
                );
            }
            converting = true;
        }
        if converting {
            Timer::after(Duration::from_millis(ds18b20::CONVERSION_MS.into())).await;
        }

        let mut section = Section::new();
        for found in sensors {
            let id = found.sensor.id();
            match found.sensor.read(&mut buses[found.bus]) {
                Ok(temp) => {
                    info!("ds18b20 {=u16:04x}: {} °C", id, Celsius(temp));
                    if section.insert(id, temp).is_err() {
                        // Can't happen: the search kept each sensor_id once,
                        // and at most MAX_SENSORS of them.
                        warn!("ds18b20 {=u16:04x}: no room in the section", id);
                    }
                }
                Err(e) => warn!("ds18b20 {=u16:04x}: no reading: {=str}", id, read_error(e)),
            }
        }
        section
    }

    fn read_error(e: ReadError) -> &'static str {
        match e {
            ReadError::NoPresence => "no device on the bus answered",
            ReadError::NoAnswer => "the sensor didn't answer (unplugged?)",
            ReadError::Shorted => "the line is stuck low (shorted?)",
            ReadError::BadCrc => "CRC error",
            ReadError::OutOfRange => "outside -55..125 °C",
            ReadError::PowerOn => {
                "85 °C power-on value of a sensor just plugged back in, skipped once"
            }
        }
    }
}

/// A raw temperature in 1/16 °C, logged in °C with 4 decimals, which shows
/// it exactly: -10.1250.
pub struct Celsius(pub i16);

impl defmt::Format for Celsius {
    fn format(&self, f: defmt::Formatter) {
        let sign = if self.0 < 0 { "-" } else { "" };
        let raw = self.0.unsigned_abs();
        // 1/16 °C = 0.0625 °C.
        defmt::write!(f, "{=str}{}.{=u16:04}", sign, raw / 16, raw % 16 * 625);
    }
}
