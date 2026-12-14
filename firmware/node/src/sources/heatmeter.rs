//! A heat meter, read over wired M-Bus.
//!
//! The node is the bus master: the meter only answers when asked. Every
//! `min_interval`, the task resets the meter (`SND_NKE`) and asks for its
//! data (`REQ_UD2`), so each reply is fresh and starts with the current
//! values (see `crates/mbus`). It turns the reply into kind 5's section,
//! stores it and wakes the report task; the send policy decides what goes
//! out. No reply or a bad one, twice in a row: it stores
//! `Heatmeter::MISSING`, so HA shows unknown values instead of old ones.

use core::cell::Cell;

use defmt::{info, warn};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant, Ticker, Timer, with_deadline};
use esp_hal::Async;
use esp_hal::uart::Uart;
use mbus::Reply;
use proto::Heatmeter;

use crate::{config, report};

/// The latest poll, for the report task. `None` until the first one, so the
/// first packet waits for it.
pub static LATEST: Mutex<CriticalSectionRawMutex, Cell<Option<Heatmeter>>> =
    Mutex::new(Cell::new(None));

/// The node powers the bus, so after a power-on the meter's M-Bus side
/// starts together with the node. Give it a moment before the first poll.
const POWER_UP: Duration = Duration::from_secs(3);

/// How many times a poll is tried before its values count as missing.
const TRIES: u32 = 2;

/// Why a poll brought no values. Logged, then the poll is tried again.
#[derive(defmt::Format)]
enum Failure {
    /// The request didn't go out.
    Write(esp_hal::uart::TxError),
    /// A parity, framing or overflow error on the line.
    Read(esp_hal::uart::RxError),
    /// No complete frame before `mbus::REPLY_TIMEOUT_MS`.
    NoReply { received: usize },
    /// A complete frame that `mbus::parse` refused.
    Bad(&'static str),
}

/// Polls the meter every `min_interval` forever: stores each result in
/// `LATEST` and wakes the report task.
#[embassy_executor::task]
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's 261-byte buffer as stack, but it lives in the \
    task's future, which Embassy keeps in static memory"
)]
pub async fn task(mut uart: Uart<'static, Async>) {
    info!(
        "heatmeter: polling address {=u8:#04x} every {} s at {} baud",
        mbus::ADDRESS,
        config::MIN_INTERVAL_S,
        mbus::BAUD
    );
    Timer::after(POWER_UP).await;
    // The first reply goes to the log as hex: it shows which records the
    // meter sends, and makes a test for crates/mbus.
    let mut first_reply_logged = false;
    let mut ticker = Ticker::every(Duration::from_secs(config::MIN_INTERVAL_S.into()));
    loop {
        let mut polled = None;
        for attempt in 1..=TRIES {
            match poll(&mut uart, &mut first_reply_logged).await {
                Ok(meter) => {
                    polled = Some(meter);
                    break;
                }
                Err(failure) => warn!("heatmeter: try {} of {}: {}", attempt, TRIES, failure),
            }
            Timer::after_millis(mbus::TURNAROUND_MS).await;
        }
        let section = match polled {
            Some(meter) => {
                info!(
                    "heatmeter: {} kWh, {} l, {} kW/100, {} l/h, {} / {} °C/100, status {=u8:#04x}",
                    meter.energy,
                    meter.volume,
                    meter.power,
                    meter.flow,
                    meter.temp_flow,
                    meter.temp_return,
                    meter.status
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
        ticker.next().await;
    }
}

/// One poll: reset the meter, ask for its data and parse the reply.
#[allow(
    clippy::large_stack_frames,
    reason = "clippy counts the reply's buffer and the UART futures as stack, but this \
    future lives in the task's, which Embassy keeps in static memory"
)]
async fn poll(
    uart: &mut Uart<'static, Async>,
    first_reply_logged: &mut bool,
) -> Result<Heatmeter, Failure> {
    drain(uart);
    send(uart, &mbus::snd_nke(mbus::ADDRESS)).await?;
    // A meter that missed the reset still answers the request, at worst
    // with its last reply again: better than no values.
    if !acked(uart).await? {
        warn!("heatmeter: no ack to the reset");
    }
    Timer::after_millis(mbus::TURNAROUND_MS).await;

    drain(uart);
    send(uart, &mbus::req_ud2(mbus::ADDRESS)).await?;
    let mut reply = Reply::new();
    let deadline = Instant::now() + Duration::from_millis(mbus::REPLY_TIMEOUT_MS);
    let mut chunk = [0u8; 32];
    let frame = loop {
        match with_deadline(deadline, uart.read_async(&mut chunk)).await {
            Ok(Ok(n)) => {
                if reply.push(&chunk[..n]) {
                    // Can't fail: `push` just said the frame is complete.
                    break reply.frame().unwrap();
                }
            }
            Ok(Err(e)) => return Err(Failure::Read(e)),
            Err(_) => {
                return Err(Failure::NoReply {
                    received: reply.received(),
                });
            }
        }
    };
    if !*first_reply_logged {
        info!("heatmeter: first reply {=[u8]:02x}", frame);
        *first_reply_logged = true;
    }
    mbus::parse(frame).map_err(|e| Failure::Bad(e.reason()))
}

/// Waits up to `mbus::ACK_TIMEOUT_MS` for the meter's ack. Bytes before it
/// (an echo of the request, say) don't matter.
async fn acked(uart: &mut Uart<'static, Async>) -> Result<bool, Failure> {
    let deadline = Instant::now() + Duration::from_millis(mbus::ACK_TIMEOUT_MS);
    let mut chunk = [0u8; 8];
    loop {
        match with_deadline(deadline, uart.read_async(&mut chunk)).await {
            Ok(Ok(n)) if mbus::is_ack(&chunk[..n]) => return Ok(true),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return Err(Failure::Read(e)),
            Err(_) => return Ok(false),
        }
    }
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
