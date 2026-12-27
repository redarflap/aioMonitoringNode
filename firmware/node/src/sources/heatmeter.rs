//! The heat meter, an Engelmann SensoStar U, read through the UART of its
//! module slot.
//!
//! The meter only answers when asked. The task first sends the setup frames
//! that an original communication module sends, then the poll frame again and
//! again (see `crates/sensostar`): every `min_interval` while water flows,
//! less often without, because answering costs the meter's battery
//! (`sensostar::Schedule`). It turns the answer into kind 5's section,
//! stores it and wakes the report task; the send policy decides what goes
//! out. No answer or a bad one, twice in a row: it stores
//! `Heatmeter::MISSING`, so HA shows unknown values instead of old ones.
//! After every failed try it sets the meter up again, so a meter reset or a
//! replugged cable fixes itself.

use core::cell::Cell;

use defmt::{info, warn};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant, Timer, with_deadline};
use esp_hal::Async;
use esp_hal::uart::Uart;
use proto::Heatmeter;
use sensostar::{Intervals, Reply, Schedule};

use crate::{config, report};

/// The latest poll, for the report task. `None` until the first one, so the
/// first packet waits for it.
pub static LATEST: Mutex<CriticalSectionRawMutex, Cell<Option<Heatmeter>>> =
    Mutex::new(Cell::new(None));

/// How many times a poll is tried before its values count as missing.
const TRIES: u32 = 2;

/// Why a try brought no values. Logged, then the meter is set up again.
#[derive(defmt::Format)]
enum Failure {
    /// A request didn't go out.
    Write(esp_hal::uart::TxError),
    /// A parity, framing or overflow error on the line.
    Read(esp_hal::uart::RxError),
    /// The setup frame with this number (from 1) got no answer before
    /// `sensostar::REPLY_TIMEOUT_MS`.
    NoSetupAnswer { frame: usize },
    /// No complete frame before `sensostar::REPLY_TIMEOUT_MS`.
    NoReply { received: usize },
    /// A complete frame that `sensostar::parse` refused.
    Bad(&'static str),
}

/// Polls the meter forever, as often as `sensostar::Schedule` says: stores
/// each result in `LATEST` and wakes the report task.
#[embassy_executor::task]
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's 261-byte buffer as stack, but it lives in the \
    task's future, which Embassy keeps in static memory"
)]
pub async fn task(mut uart: Uart<'static, Async>) {
    info!(
        "heatmeter: polling the SensoStar at {} baud, every {} s with flow, {} s without, {} s after 2 days without",
        sensostar::BAUD,
        config::MIN_INTERVAL_S,
        config::HEATMETER_IDLE_INTERVAL_S,
        config::HEATMETER_LONG_IDLE_INTERVAL_S
    );
    // Whether the setup frames went through since the last failure.
    let mut set_up = false;
    // The first reply goes to the log as hex: it shows which records the
    // meter sends, and makes a test for crates/sensostar.
    let mut first_reply_logged = false;
    let mut schedule = Schedule::new(
        Intervals {
            min_s: config::MIN_INTERVAL_S,
            idle_s: config::HEATMETER_IDLE_INTERVAL_S,
            long_idle_s: config::HEATMETER_LONG_IDLE_INTERVAL_S,
        },
        Instant::now().as_secs(),
    );
    // The interval before, so that the log shows only changes.
    let mut last_interval_s = None;
    loop {
        let started = Instant::now();
        let mut polled = None;
        for attempt in 1..=TRIES {
            match read(&mut uart, &mut set_up, &mut first_reply_logged).await {
                Ok(meter) => {
                    polled = Some(meter);
                    break;
                }
                Err(failure) => warn!("heatmeter: try {} of {}: {}", attempt, TRIES, failure),
            }
            Timer::after_millis(sensostar::GAP_MS).await;
        }
        let interval_s = schedule.after_poll(started.as_secs(), polled.as_ref());
        if last_interval_s != Some(interval_s) {
            info!("heatmeter: polling every {} s from now on", interval_s);
            last_interval_s = Some(interval_s);
        }
        let section = match polled {
            Some(meter) => {
                info!(
                    "heatmeter: {} kWh, {} l, {} kW/100, {} l/h, {} / {} °C/100, difference {} K/100, errors {=u8:#04x}",
                    meter.energy,
                    meter.volume,
                    meter.power,
                    meter.flow,
                    meter.temp_flow,
                    meter.temp_return,
                    meter.temp_diff,
                    meter.errors
                );
                meter
            }
            None => {
                warn!(
                    "heatmeter: no values after {} tries, sending them as missing",
                    TRIES
                );
                Heatmeter::MISSING
            }
        };
        store(section);
        // Counted from the poll's start, so its tries don't add up.
        Timer::at(started + Duration::from_secs(interval_s.into())).await;
    }
}

/// One try: sets the meter up unless it is already, then polls it. After a
/// failure, the next try sets it up again.
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's buffer and the UART futures as stack, but this \
    future lives in the task's, which Embassy keeps in static memory"
)]
async fn read(
    uart: &mut Uart<'static, Async>,
    set_up: &mut bool,
    first_reply_logged: &mut bool,
) -> Result<Heatmeter, Failure> {
    if !*set_up {
        setup(uart).await?;
        *set_up = true;
    }
    let result = poll(uart, first_reply_logged).await;
    *set_up = result.is_ok();
    result
}

/// Sends the setup frames, each after the answer to the one before.
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's buffer and the UART futures as stack, but this \
    future lives in the task's, which Embassy keeps in static memory"
)]
async fn setup(uart: &mut Uart<'static, Async>) -> Result<(), Failure> {
    for (i, frame) in sensostar::SETUP.iter().enumerate() {
        let reply = ask(uart, frame, Reply::answered).await?;
        if !reply.answered() {
            return Err(Failure::NoSetupAnswer { frame: i + 1 });
        }
        Timer::after_millis(sensostar::GAP_MS).await;
    }
    info!("heatmeter: the meter is set up");
    Ok(())
}

/// One poll: ask for the meter's values and parse the reply.
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's buffer and the UART futures as stack, but this \
    future lives in the task's, which Embassy keeps in static memory"
)]
async fn poll(
    uart: &mut Uart<'static, Async>,
    first_reply_logged: &mut bool,
) -> Result<Heatmeter, Failure> {
    let reply = ask(uart, &sensostar::POLL, |reply| reply.frame().is_some()).await?;
    let Some(frame) = reply.frame() else {
        return Err(Failure::NoReply {
            received: reply.received(),
        });
    };
    if !*first_reply_logged {
        info!("heatmeter: first reply {=[u8]:02x}", frame);
        *first_reply_logged = true;
    }
    sensostar::parse(frame).map_err(|e| Failure::Bad(e.reason()))
}

/// Sends `request` and collects the answer until `done` says it's complete,
/// or until `sensostar::REPLY_TIMEOUT_MS` after the request's end.
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's buffer and the UART futures as stack, but this \
    future lives in the task's, which Embassy keeps in static memory"
)]
async fn ask(
    uart: &mut Uart<'static, Async>,
    request: &[u8],
    done: fn(&Reply) -> bool,
) -> Result<Reply, Failure> {
    drain(uart);
    send(uart, request).await?;
    let mut reply = Reply::new();
    let deadline = Instant::now() + Duration::from_millis(sensostar::REPLY_TIMEOUT_MS);
    let mut chunk = [0u8; 32];
    while !done(&reply) {
        match with_deadline(deadline, uart.read_async(&mut chunk)).await {
            Ok(Ok(n)) => {
                reply.push(&chunk[..n]);
            }
            Ok(Err(e)) => return Err(Failure::Read(e)),
            Err(_) => break,
        }
    }
    Ok(reply)
}

/// Writes a request and waits until its last bit is out, so that what comes
/// in afterwards is the meter's answer.
async fn send(uart: &mut Uart<'static, Async>, request: &[u8]) -> Result<(), Failure> {
    // `write_async` may take only part of the request, so loop.
    let mut rest = request;
    while !rest.is_empty() {
        let n = uart.write_async(rest).await.map_err(Failure::Write)?;
        rest = &rest[n..];
    }
    uart.flush_async().await.map_err(Failure::Write)
}

/// Drops whatever the UART has received so far: a late answer to an earlier
/// request mustn't be read as the answer to the next one. Errors are dropped
/// with it.
fn drain(uart: &mut Uart<'static, Async>) {
    let mut chunk = [0u8; 32];
    // The FIFO holds 128 bytes, so a few reads empty it; the bound keeps a
    // chatty line from holding the task here.
    for _ in 0..8 {
        if let Ok(0) = uart.read_buffered(&mut chunk) {
            break;
        }
    }
}

fn store(section: Heatmeter) {
    LATEST.lock(|latest| latest.set(Some(section)));
    report::NEW_DATA.signal(());
}
