//! The Köb Pyromat ECO wood boiler, read over its CAN bus.
//!
//! The boiler's controllers talk on the bus all the time. The node only
//! listens: each frame updates its fields in a `pyromat::Collector`. Once a
//! second, the task stores the collector's snapshot and wakes the report
//! task, which decides whether it's worth a packet. A field that hasn't come
//! for `pyromat::STALE_S` seconds is sent as missing.

use core::cell::Cell;

use defmt::{info, warn};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant, with_deadline};
use esp_hal::Async;
use esp_hal::twai::{Id, Twai};
use proto::Pyromat;
use pyromat::Collector;

use crate::report;

/// The latest snapshot, for the report task. `None` until the first one, a
/// second after start-up.
pub static LATEST: Mutex<CriticalSectionRawMutex, Cell<Option<Pyromat>>> =
    Mutex::new(Cell::new(None));

/// How often the task stores a snapshot.
const SNAPSHOT: Duration = Duration::from_secs(1);

/// How many snapshots between two log lines about the bus: one a minute.
const LOG_EVERY: u32 = 60;

/// Receives frames forever, and stores a snapshot in `LATEST` every second.
#[embassy_executor::task]
pub async fn task(mut can: Twai<'static, Async>) {
    info!("pyromat: listening on the CAN bus at 125 kbit/s");
    let mut collector = Collector::new();
    // Since the last log line: frames, those with values, and errors.
    let (mut frames, mut useful, mut errors) = (0u32, 0u32, 0u32);
    let mut snapshots = 0;
    let mut next = Instant::now() + SNAPSHOT;
    loop {
        match with_deadline(next, can.receive_async()).await {
            Ok(Ok(frame)) => {
                frames += 1;
                // The boiler uses standard IDs only.
                if let Id::Standard(id) = frame.identifier()
                    && collector.frame(id.as_raw(), frame.data(), now_s())
                {
                    useful += 1;
                }
            }
            Ok(Err(e)) => {
                if errors == 0 {
                    warn!("pyromat: CAN error {}", e);
                }
                errors += 1;
            }
            Err(_) => {
                LATEST.lock(|latest| latest.set(Some(collector.snapshot(now_s()))));
                report::NEW_DATA.signal(());
                next += SNAPSHOT;
                snapshots += 1;
                if snapshots == LOG_EVERY {
                    info!(
                        "pyromat: {} frames in the last minute, {} with values, {} errors",
                        frames, useful, errors
                    );
                    (frames, useful, errors, snapshots) = (0, 0, 0, 0);
                }
            }
        }
    }
}

/// Seconds since start-up, the collector's clock.
fn now_s() -> u64 {
    Instant::now().as_secs()
}
