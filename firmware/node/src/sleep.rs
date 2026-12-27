//! The deep-sleep cycle of a `deep-sleep` node.
//!
//! The coprocessor (`firmware/lp-tempsense`) polls the DS18B20s and runs the
//! send policy. The HP core wakes only for one job, then deep-sleeps again:
//!
//! - **Send:** the coprocessor woke it for a packet. Read the battery, send
//!   the temperatures from the `lp-shared` block, note the result in the
//!   block.
//! - **Cold boot:** any other start: power-on, reset, panic, the backup
//!   timer. Search the 1-Wire buses and make a fresh block. The
//!   coprocessor's first poll then asks for the first packet.
//!
//! Both end the same way: put the radio to sleep, hold its pins, restart the
//! coprocessor with the block, deep-sleep.
//!
//! If the battery is nearly empty (`battery.stop_below_mv` in boards.toml),
//! the node stops after that packet: it sleeps without the coprocessor, and
//! the backup timer wakes it for a cold boot now and then. That one only goes
//! on once the battery is charged again. Otherwise the voltage would sag with
//! every packet, until the chip resets over and over.

// For the whole module, because the task macro's wrapper function, which
// takes the `Board`, can't get an attribute of its own.
#![allow(
    clippy::large_stack_frames,
    reason = "the task's `Board` and its state live in Embassy's static memory; the block \
    (about 1 KB) is copied once per wake, on the main stack, which gets all the RAM that \
    is left over"
)]

#[cfg(not(feature = "source-ds18b20"))]
compile_error!("a deep-sleep node needs `source-ds18b20`: its coprocessor is what wakes it");
#[cfg(any(feature = "source-eder", feature = "source-pyromat"))]
compile_error!("a deep-sleep node can't run eder or pyromat: they listen all the time");

use defmt::{error, info, warn};
use heapless::Vec;
use lp_shared::Block;
#[cfg(feature = "source-battery")]
use proto::Battery;

use crate::board::{self, Board, OneWireBus, OneWirePower};
use crate::radio::Radio;
use crate::report::Snapshot;
use crate::sources::ds18b20::{self, Celsius};
use crate::{config, sources};

/// Does this wake's job, then deep-sleeps. The next wake starts the firmware
/// from the top, so the task never ends.
#[embassy_executor::task]
pub async fn task(board: Board) {
    let Board {
        radio,
        mut sources,
        mut onewire_power,
        coprocessor,
    } = board;
    let mut radio = match Radio::new(radio).await {
        Ok(radio) => Some(radio),
        Err(e) => {
            error!("radio didn't start: {}", e);
            None
        }
    };

    let battery_mv = battery_mv(&mut sources);
    // `None`: the battery is too low to go on.
    let block = match coprocessor.block_to_send() {
        Some(mut block) => {
            let packet = snapshot(&block, battery_mv).packet();
            let bytes = packet.as_bytes();
            let ok = match radio.as_mut().map(|radio| radio.send(bytes)) {
                Some(sending) => match sending.await {
                    Ok(()) => {
                        info!("sent: {=[u8]:02x}", bytes);
                        true
                    }
                    Err(e) => {
                        error!("send failed: {}", e);
                        false
                    }
                },
                // The radio didn't start: like a failed send, so the
                // coprocessor asks again after `min_interval`.
                None => false,
            };
            block.sent(ok);
            battery_lets_run(battery_mv, true).then_some(block)
        }
        None => battery_lets_run(battery_mv, false)
            .then(|| cold_boot(&mut sources.onewire, &mut onewire_power)),
    };

    if let Some(radio) = radio
        && let Err(e) = radio.sleep().await
    {
        error!("radio didn't go to sleep: {}", e);
    }
    // Also after an error: floating pins only make it worse.
    board::hold_radio_pins();
    match block {
        Some(block) => coprocessor.start_and_sleep(&block, sources.onewire, onewire_power),
        None => {
            warn!("battery too low: no polls and packets until it's charged");
            coprocessor.sleep_without_polling(onewire_power)
        }
    }
}

/// A fresh battery sample. `None` on a node without `source-battery`.
#[allow(
    unused_variables,
    reason = "a node without `source-battery` doesn't read `sources`"
)]
fn battery_mv(sources: &mut sources::Hardware) -> Option<u16> {
    #[cfg(feature = "source-battery")]
    return Some(sources::battery::sample_mv(sources.battery));
    #[cfg(not(feature = "source-battery"))]
    None
}

/// Whether the battery has enough charge to go on, or to start again after a
/// stop. Always, unless the board has a stop voltage.
#[allow(
    unused_variables,
    reason = "a node without `source-battery` doesn't know its battery"
)]
fn battery_lets_run(battery_mv: Option<u16>, running: bool) -> bool {
    #[cfg(feature = "source-battery")]
    if let (Some(mv), Some(stop)) = (battery_mv, config::BATTERY_STOP_BELOW_MV) {
        return policy::battery_lets_run(mv, stop, running);
    }
    true
}

/// Searches every bus, and makes the block for the sensors found.
fn cold_boot(buses: &mut [OneWireBus], power: &mut OneWirePower) -> Block {
    info!("cold boot: searching the 1-Wire buses");
    power.on();
    let mut found: Vec<ds18b20::Found, { ds18b20::MAX_SENSORS }> = Vec::new();
    for (bus, pin) in buses.iter_mut().enumerate() {
        ds18b20::search(bus, pin, &mut found);
    }
    // The coprocessor switches it on again for its first poll.
    power.off();

    let block_config = lp_shared::Config::new(
        config::MIN_INTERVAL_S,
        config::HEARTBEAT_S,
        // `ds18b20` has one field with a threshold: `temp`.
        config::DS18B20_THRESHOLDS[0],
    );
    let mut block = Block::new(block_config, &config::ONEWIRE_PINS, config::ONEWIRE_POWER);
    for found in &found {
        // Can't fail: a block has room for as many sensors as a packet, and
        // the search found at most MAX_SENSORS, which fit into a packet.
        // There are at most MAX_BUSES buses, so the bus number fits a u8.
        if block.push(found.bus as u8, &found.sensor).is_err() {
            warn!(
                "ds18b20 {=u16:04x}: no room in the block",
                found.sensor.id()
            );
        }
    }
    block
}

/// The packet's data: the temperatures from the block, and the battery
/// sample.
#[allow(
    unused_variables,
    reason = "a node without `source-battery` has no sample"
)]
fn snapshot(block: &Block, battery_mv: Option<u16>) -> Snapshot {
    let mut section = ds18b20::Section::new();
    for (id, temp) in block.readings() {
        info!("ds18b20 {=u16:04x}: {} °C", id, Celsius(temp));
        if section.insert(id, temp).is_err() {
            // Can't happen: the block holds each sensor_id once, and at most
            // MAX_SENSORS of them.
            warn!("ds18b20 {=u16:04x}: no room in the section", id);
        }
    }
    Snapshot {
        #[cfg(feature = "source-battery")]
        battery: battery_mv.map_or(Battery::NOT_MEASURED, Battery::from_millivolts),
        ds18b20: section,
    }
}
