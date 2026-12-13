//! The Eder MultiControl pressure-maintenance unit, read over UART.
//!
//! The MultiControl sends a 192-byte telegram every now and then, on its
//! own. The node only listens: it cuts the bytes into telegrams where the
//! line goes quiet for `eder::GAP_MS` (see `eder::Framer`), turns each into
//! kind 2's section, stores it and wakes the report task. Each telegram is
//! complete, so there's nothing to collect. Without a telegram for
//! `eder::STALE_S` seconds, it stores `Eder::MISSING`, so HA shows unknown
//! values instead of old ones.

use core::cell::Cell;

use defmt::{info, warn};
use eder::{Burst, Framer};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant, with_deadline};
use esp_hal::Async;
use esp_hal::uart::UartRx;
use proto::Eder;

use crate::report;

/// The latest telegram, for the report task. `None` until the first one, or
/// until `STALE_S` passed without one, so the first packet waits for data.
pub static LATEST: Mutex<CriticalSectionRawMutex, Cell<Option<Eder>>> = Mutex::new(Cell::new(None));

const GAP: Duration = Duration::from_millis(eder::GAP_MS);
const STALE: Duration = Duration::from_secs(eder::STALE_S);

/// Reads the UART forever: stores each telegram in `LATEST` and wakes the
/// report task.
#[embassy_executor::task]
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the framer's 192-byte buffer as stack, but it lives in the \
    task's future, which Embassy keeps in static memory"
)]
pub async fn task(mut uart: UartRx<'static, Async>) {
    info!("eder: listening at {} baud", eder::BAUD);
    let mut framer = Framer::new();
    // The FIFO threshold is 1, so each read brings only a few bytes.
    let mut chunk = [0u8; 32];
    // When the last telegram goes stale.
    let mut stale_at = Instant::now() + STALE;
    loop {
        // Between telegrams, wait until the last one goes stale. While bytes
        // come in, a short silence ends the telegram.
        let until = if framer.is_empty() {
            stale_at
        } else {
            Instant::now() + GAP
        };
        match with_deadline(until, uart.read_async(&mut chunk)).await {
            Ok(Ok(n)) => framer.push(&chunk[..n]),
            Ok(Err(e)) => {
                warn!("eder: UART error {}, the telegram is dropped", e);
                framer.error();
            }
            Err(_) if framer.is_empty() => {
                warn!(
                    "eder: no telegram for {} s, sending its values as missing",
                    eder::STALE_S
                );
                store(Eder::MISSING);
                // Stays missing until the next telegram.
                stale_at = Instant::MAX;
            }
            Err(_) => match framer.gap() {
                Burst::Telegram(telegram) => {
                    let section = eder::parse(telegram);
                    info!(
                        "eder: flags {=u8:#04x}, pressure {} bar/100, level {} %",
                        section.flags, section.pressure, section.level
                    );
                    store(section);
                    stale_at = Instant::now() + STALE;
                }
                Burst::Dropped(len) => warn!(
                    "eder: dropped {} bytes; a telegram has {}",
                    len,
                    eder::TELEGRAM_LEN
                ),
                Burst::Spoiled(len) => warn!("eder: dropped {} bytes after a UART error", len),
                Burst::Empty => {}
            },
        }
    }
}

fn store(section: Eder) {
    LATEST.lock(|latest| latest.set(Some(section)));
    report::NEW_DATA.signal(());
}
