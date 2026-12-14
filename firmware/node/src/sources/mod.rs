//! The sources: one module and one task per thing a node reads.
//! The `source-*` features pick the node's sources; the xtask takes them from
//! `sources` in nodes.toml.

#[cfg(feature = "source-battery")]
pub mod battery;
#[cfg(feature = "source-ds18b20")]
pub mod ds18b20;
#[cfg(feature = "source-eder")]
pub mod eder;
#[cfg(feature = "source-heatmeter")]
pub mod heatmeter;
#[cfg(feature = "source-pyromat")]
pub mod pyromat;

#[cfg(not(feature = "deep-sleep"))]
use embassy_executor::Spawner;

// The xtask rejects such a node already; this only makes the error clear.
#[cfg(all(feature = "source-eder", feature = "source-heatmeter"))]
compile_error!("eder and heatmeter both use UART1, so a node can run only one of them");

/// What the board hands over for the sources, ready to use.
pub struct Hardware {
    #[cfg(feature = "source-battery")]
    pub battery: &'static mut dyn battery::BatteryAdc,
    /// The 1-Wire buses, in boards.toml order.
    #[cfg(feature = "onewire")]
    pub onewire: [crate::board::OneWireBus; crate::config::ONEWIRE_BUSES],
    /// The UART from the Eder, receive only.
    #[cfg(feature = "source-eder")]
    pub uart: esp_hal::uart::UartRx<'static, esp_hal::Async>,
    /// The Pyromat's CAN bus, listen-only.
    #[cfg(feature = "source-pyromat")]
    pub can: esp_hal::twai::Twai<'static, esp_hal::Async>,
    /// The UART to the heat meter's module slot, both directions.
    #[cfg(feature = "source-heatmeter")]
    pub heatmeter_uart: esp_hal::uart::Uart<'static, esp_hal::Async>,
}

/// Spawns the task of each source the node runs. A deep-sleep node runs no
/// tasks: see `crate::sleep`.
#[cfg(not(feature = "deep-sleep"))]
#[allow(
    unused_variables,
    reason = "a node without sources uses neither the spawner nor the hardware"
)]
pub fn spawn_all(spawner: Spawner, hardware: Hardware) {
    // Each task can run only once, so spawning fails only if this runs twice.
    #[cfg(feature = "source-battery")]
    spawner.spawn(battery::task(hardware.battery).unwrap());
    #[cfg(feature = "source-ds18b20")]
    spawner.spawn(ds18b20::task(hardware.onewire).unwrap());
    #[cfg(feature = "source-eder")]
    spawner.spawn(eder::task(hardware.uart).unwrap());
    #[cfg(feature = "source-pyromat")]
    spawner.spawn(pyromat::task(hardware.can).unwrap());
    #[cfg(feature = "source-heatmeter")]
    spawner.spawn(heatmeter::task(hardware.heatmeter_uart).unwrap());
}
