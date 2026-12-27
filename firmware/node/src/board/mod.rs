//! Starts the chip's scheduler and turns the pin numbers from boards.toml into
//! ready-made drivers. This is the only code that sees pin numbers.

use defmt::info;
use embassy_time::Delay;
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_hal::gpio::{AnyPin, Input, InputConfig, Level, Output, OutputConfig};
use esp_hal::peripherals::Peripherals;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;

use crate::{config, radio, sources};

#[cfg(feature = "source-battery")]
mod battery;
#[cfg(feature = "deep-sleep")]
mod coprocessor;
#[cfg(feature = "onewire")]
mod onewire_bus;

#[cfg(feature = "deep-sleep")]
pub use coprocessor::Coprocessor;
#[cfg(feature = "onewire")]
pub use onewire_bus::{OneWireBus, OneWirePower};

/// Both radio families handle 8 MHz.
const LORA_SPI_CLOCK: Rate = Rate::from_mhz(8);

/// What the rest of the firmware gets from the board.
pub struct Board {
    pub radio: radio::Hardware,
    pub sources: sources::Hardware,
    /// Switched off. The cold boot's search and the coprocessor's polls
    /// switch it on.
    #[cfg(feature = "deep-sleep")]
    pub onewire_power: OneWirePower,
    #[cfg(feature = "deep-sleep")]
    pub coprocessor: Coprocessor,
}

/// Takes all of the chip's peripherals, so call it once, at start-up.
pub fn init(peripherals: Peripherals) -> Board {
    // Embassy's timers and tasks run on esp-rtos.
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    info!(
        "lora pins: sck {}, mosi {}, miso {}, cs {}, rst {}, irq {}, busy {}",
        config::LORA_SCK,
        config::LORA_MOSI,
        config::LORA_MISO,
        config::LORA_CS,
        config::LORA_RST,
        config::LORA_IRQ,
        config::LORA_BUSY
    );
    let spi = Spi::new(
        peripherals.SPI2,
        SpiConfig::default().with_frequency(LORA_SPI_CLOCK),
    )
    .unwrap()
    .with_sck(pin(config::LORA_SCK))
    .with_mosi(pin(config::LORA_MOSI))
    .with_miso(pin(config::LORA_MISO))
    .into_async();
    // CS high means "not selected".
    let cs = output(config::LORA_CS, Level::High);
    // Only setting CS high can fail here, and esp-hal pins can't fail.
    let spi = ExclusiveDevice::new(spi, cs, Delay).unwrap();
    // RST low resets the radio, so start high.
    let reset = output(config::LORA_RST, Level::High);

    // `const { }` checks at build time that the pins are set. The xtask has
    // already checked that, too.
    #[cfg(feature = "sx126x")]
    let pins = radio::Pins {
        reset,
        dio1: input(const { config::LORA_IRQ.expect("sx126x boards need lora.irq") }),
        busy: input(const { config::LORA_BUSY.expect("sx126x boards need lora.busy") }),
    };
    #[cfg(feature = "sx127x")]
    let pins = radio::Pins {
        reset,
        dio0: config::LORA_IRQ.map(input),
    };

    #[cfg(feature = "source-battery")]
    info!("battery pin: adc {}", config::BATTERY_ADC);
    #[cfg(feature = "onewire")]
    info!(
        "1-Wire pins: {}, power {}",
        config::ONEWIRE_PINS,
        config::ONEWIRE_POWER
    );
    #[cfg(feature = "source-eder")]
    info!("uart pin: rx {}", config::UART_RX);
    #[cfg(feature = "source-pyromat")]
    info!("can pins: tx {}, rx {}", config::CAN_TX, config::CAN_RX);
    #[cfg(feature = "source-heatmeter")]
    info!("uart pins: tx {}, rx {}", config::UART_TX, config::UART_RX);

    // An always-on node leaves the 1-Wire supply on: the pin keeps its level
    // when its driver is dropped.
    #[cfg(all(feature = "onewire", not(feature = "deep-sleep")))]
    OneWirePower::new().on();

    Board {
        radio: radio::Hardware { spi, pins },
        sources: sources::Hardware {
            #[cfg(feature = "source-battery")]
            battery: battery::init(peripherals.ADC1),
            #[cfg(feature = "onewire")]
            onewire: config::ONEWIRE_PINS.map(OneWireBus::new),
            #[cfg(feature = "source-eder")]
            uart: eder_uart(peripherals.UART1),
            #[cfg(feature = "source-pyromat")]
            can: pyromat_can(peripherals.TWAI0),
            #[cfg(feature = "source-heatmeter")]
            heatmeter_uart: heatmeter_uart(peripherals.UART1),
        },
        #[cfg(feature = "deep-sleep")]
        onewire_power: OneWirePower::new(),
        #[cfg(all(feature = "deep-sleep", feature = "esp32c6"))]
        coprocessor: Coprocessor::new(peripherals.LP_CORE, peripherals.LPWR),
        // S3 only.
        #[cfg(all(feature = "deep-sleep", feature = "esp32s3"))]
        coprocessor: Coprocessor::new(peripherals.ULP_RISCV_CORE, peripherals.LPWR),
    }
}

/// The Pyromat's CAN bus: 125 kbit/s, listen-only, so the node never sends,
/// not even an ACK, and can't disturb the boiler. It takes every frame; the
/// pyromat crate picks the ones it needs.
#[cfg(feature = "source-pyromat")]
fn pyromat_can(
    twai: esp_hal::peripherals::TWAI0<'static>,
) -> esp_hal::twai::Twai<'static, esp_hal::Async> {
    use esp_hal::twai::filter::SingleStandardFilter;
    use esp_hal::twai::{BaudRate, TwaiConfiguration, TwaiMode};

    let mut can = TwaiConfiguration::new(
        twai,
        pin(config::CAN_RX),
        pin(config::CAN_TX),
        BaudRate::B125K,
        TwaiMode::ListenOnly,
    )
    .into_async();
    // Every ID, every RTR bit, any data: so it doesn't depend on what the
    // filter registers hold after reset.
    can.set_filter(
        const { SingleStandardFilter::new(b"xxxxxxxxxxx", b"x", [b"xxxxxxxx", b"xxxxxxxx"]) },
    );
    can.start()
}

/// The UART from the Eder: receive only, 38400 8N1. It hands over every
/// byte as soon as it comes (a FIFO threshold of 1), so the eder task can
/// time the gaps between telegrams.
#[cfg(feature = "source-eder")]
fn eder_uart(
    uart: esp_hal::peripherals::UART1<'static>,
) -> esp_hal::uart::UartRx<'static, esp_hal::Async> {
    use esp_hal::uart::{Config, RxConfig, UartRx};

    let config = Config::default()
        .with_baudrate(eder::BAUD)
        .with_rx(RxConfig::default().with_fifo_full_threshold(1));
    // Can't fail: 38400 baud and a threshold of 1 suit every UART.
    UartRx::new(uart, config)
        .unwrap()
        .with_rx(pin(config::UART_RX))
        .into_async()
}

/// The UART to the heat meter's module slot: 2400 baud, 8 data bits, even
/// parity, 1 stop bit, both directions. UART1, because esp-println may log
/// on UART0. Bytes with a parity or framing error are dropped, and the read
/// reports the error.
#[cfg(feature = "source-heatmeter")]
fn heatmeter_uart(
    uart: esp_hal::peripherals::UART1<'static>,
) -> esp_hal::uart::Uart<'static, esp_hal::Async> {
    use esp_hal::uart::{Config, Parity, Uart};

    let config = Config::default()
        .with_baudrate(sensostar::BAUD)
        .with_parity(Parity::Even);
    // Can't fail: 2400 baud suits every UART.
    Uart::new(uart, config)
        .unwrap()
        .with_tx(pin(config::UART_TX))
        .with_rx(pin(config::UART_RX))
        .into_async()
}

/// Turns a GPIO number into an esp-hal pin.
fn pin(gpio: u8) -> AnyPin<'static> {
    // SAFETY: `steal` is unsafe because two drivers could end up using the same
    // pin. The xtask has checked that boards.toml uses no GPIO twice, and `init`
    // runs only once, because it takes the peripherals. `hold_radio_pins` takes
    // the radio's pins a second time, when nothing uses the radio any more.
    unsafe { AnyPin::steal(gpio) }
}

fn output(gpio: u8, level: Level) -> Output<'static> {
    Output::new(pin(gpio), level, OutputConfig::default())
}

/// Freezes the lines to the radio at their resting levels, just before the
/// deep sleep. The chip stops driving its pins then, but the radio stays
/// powered: a floating input can draw extra current, and a falling CS would
/// wake an SX126x. The next start releases each pin when it sets it up again.
///
/// Call it only when the radio is asleep and nothing uses it any more: it
/// takes the pins away from the radio's drivers.
///
/// S3 only: works for GPIO 0-21. Higher pins would need esp-hal's hold for
/// digital pads checked first.
#[cfg(feature = "deep-sleep")]
pub fn hold_radio_pins() {
    for (gpio, level) in [
        // CS first, so the radio ignores the other lines from then on.
        (config::LORA_CS, Level::High),
        (config::LORA_SCK, Level::Low),
        (config::LORA_MOSI, Level::Low),
        // Low would reset the radio.
        (config::LORA_RST, Level::High),
    ] {
        output(gpio, level).set_pad_hold(true);
    }
}

fn input(gpio: u8) -> Input<'static> {
    Input::new(pin(gpio), InputConfig::default())
}
