//! Values from nodes.toml and boards.toml, passed in by the xtask at build time.

#[cfg(all(feature = "source-battery", not(feature = "deep-sleep")))]
use proto::Battery;
#[cfg(feature = "source-ds18b20")]
use proto::Ds18b20;
#[cfg(feature = "source-eder")]
use proto::Eder;
#[cfg(feature = "source-heatmeter")]
use proto::Heatmeter;
#[cfg(feature = "source-pyromat")]
use proto::Pyromat;
#[cfg(any(
    feature = "source-battery",
    feature = "source-ds18b20",
    feature = "source-eder",
    feature = "source-pyromat",
    feature = "source-heatmeter"
))]
use proto::Section;

const fn parse_u8(s: &str) -> u8 {
    match u8::from_str_radix(s, 10) {
        Ok(v) => v,
        Err(_) => panic!("expected a number from 0 to 255"),
    }
}

#[cfg(feature = "sx126x")]
const fn parse_u16(s: &str) -> u16 {
    match u16::from_str_radix(s, 10) {
        Ok(v) => v,
        Err(_) => panic!("expected a number from 0 to 65535"),
    }
}

const fn parse_u32(s: &str) -> u32 {
    match u32::from_str_radix(s, 10) {
        Ok(v) => v,
        Err(_) => panic!("expected a number"),
    }
}

/// Reads a comma-separated list like `5,-,0`: a number per entry, `-` for
/// none. Fails the build unless it has exactly `N` entries.
#[allow(dead_code, reason = "only sources with fields read a list")]
const fn parse_list<const N: usize>(s: &str) -> [Option<u32>; N] {
    let bytes = s.as_bytes();
    let mut list = [None; N];
    let mut i = 0; // position in `bytes`
    let mut n = 0; // entries read so far
    loop {
        if n == N {
            panic!("more entries than fields");
        }
        if i < bytes.len() && bytes[i] == b'-' {
            i += 1;
        } else {
            let start = i;
            let mut value: u32 = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                // Too big for a u32 fails the build too.
                value = value * 10 + (bytes[i] - b'0') as u32;
                i += 1;
            }
            if i == start {
                panic!("expected a number or `-`");
            }
            list[n] = Some(value);
        }
        n += 1;
        if i == bytes.len() {
            break;
        }
        if bytes[i] != b',' {
            panic!("expected `,` between entries");
        }
        i += 1;
    }
    if n != N {
        panic!("fewer entries than fields");
    }
    list
}

/// How many entries a comma-separated list like `3,4` has.
#[cfg(feature = "onewire")]
const fn count_entries(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut n = 1;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b',' {
            n += 1;
        }
        i += 1;
    }
    n
}

/// Reads a list of GPIO numbers like `3,4`. Fails the build unless it has
/// exactly `N` entries.
#[cfg(feature = "onewire")]
const fn parse_pins<const N: usize>(s: &str) -> [u8; N] {
    let list = parse_list::<N>(s);
    let mut pins = [0; N];
    let mut i = 0;
    while i < N {
        pins[i] = match list[i] {
            Some(gpio) if gpio <= u8::MAX as u32 => gpio as u8,
            _ => panic!("expected a GPIO number"),
        };
        i += 1;
    }
    pins
}

pub const NODE_ID: u8 = parse_u8(env!("AIO_NODE_ID"));
pub const HEARTBEAT_S: u32 = parse_u32(env!("AIO_HEARTBEAT"));
pub const MIN_INTERVAL_S: u32 = parse_u32(env!("AIO_MIN_INTERVAL"));

// GPIO numbers of the LoRa radio.
pub const LORA_SCK: u8 = parse_u8(env!("AIO_PIN_LORA_SCK"));
pub const LORA_MOSI: u8 = parse_u8(env!("AIO_PIN_LORA_MOSI"));
pub const LORA_MISO: u8 = parse_u8(env!("AIO_PIN_LORA_MISO"));
pub const LORA_CS: u8 = parse_u8(env!("AIO_PIN_LORA_CS"));
pub const LORA_RST: u8 = parse_u8(env!("AIO_PIN_LORA_RST"));
/// DIO1 on SX126x, DIO0 on SX127x. SX127x boards may leave it out; the
/// firmware then polls the radio over SPI instead.
pub const LORA_IRQ: Option<u8> = match option_env!("AIO_PIN_LORA_IRQ") {
    Some(s) => Some(parse_u8(s)),
    None => None,
};
/// Only SX126x radios have a BUSY pin.
pub const LORA_BUSY: Option<u8> = match option_env!("AIO_PIN_LORA_BUSY") {
    Some(s) => Some(parse_u8(s)),
    None => None,
};

/// The GPIO that reads the battery through its voltage divider.
#[cfg(feature = "source-battery")]
pub const BATTERY_ADC: u8 = parse_u8(env!("AIO_PIN_BATTERY_ADC"));
/// Battery voltage / pin voltage, × 1000.
#[cfg(feature = "source-battery")]
pub const BATTERY_DIVIDER_PERMILLE: u32 = parse_u32(env!("AIO_BATTERY_DIVIDER_PERMILLE"));
/// Below this battery voltage in mV, the node stops until the battery is
/// charged again. `None` if it never stops by itself. Deep-sleep nodes only.
#[cfg(all(feature = "source-battery", feature = "deep-sleep"))]
pub const BATTERY_STOP_BELOW_MV: Option<u32> = match option_env!("AIO_BATTERY_STOP_BELOW_MV") {
    Some(s) => Some(parse_u32(s)),
    None => None,
};
/// One threshold per field of `Battery::FIELDS`, in wire units; `None` never
/// triggers a packet. The defaults from `crates/proto`, with the overrides
/// from nodes.toml. A deep-sleep node has none: it reads the battery only to
/// send.
#[cfg(all(feature = "source-battery", not(feature = "deep-sleep")))]
pub const BATTERY_THRESHOLDS: [Option<u32>; Battery::THRESHOLDS] =
    parse_list(env!("AIO_THRESHOLDS_BATTERY"));

/// How many 1-Wire buses the board has.
#[cfg(feature = "onewire")]
pub const ONEWIRE_BUSES: usize = count_entries(env!("AIO_PIN_ONEWIRE"));
/// The GPIO of each 1-Wire bus, in boards.toml order.
#[cfg(feature = "onewire")]
pub const ONEWIRE_PINS: [u8; ONEWIRE_BUSES] = parse_pins(env!("AIO_PIN_ONEWIRE"));
/// The GPIO that switches the buses' power supply, high = on. `None` if the
/// sensors always have power.
#[cfg(feature = "onewire")]
pub const ONEWIRE_POWER: Option<u8> = match option_env!("AIO_PIN_ONEWIRE_POWER") {
    Some(s) => Some(parse_u8(s)),
    None => None,
};

/// The most DS18B20s the boot search keeps per bus.
#[cfg(feature = "source-ds18b20")]
pub const DS18B20_MAX_PER_BUS: usize = parse_u8(env!("AIO_DS18B20_MAX_PER_BUS")) as usize;
/// One threshold per field of the `Ds18b20` group (just `temp`), like
/// `BATTERY_THRESHOLDS`.
#[cfg(feature = "source-ds18b20")]
pub const DS18B20_THRESHOLDS: [Option<u32>; <Ds18b20>::THRESHOLDS] =
    parse_list(env!("AIO_THRESHOLDS_DS18B20"));

/// The GPIO that receives from the UART's device: the Eder's telegrams or
/// the heat meter's answers.
#[cfg(any(feature = "source-eder", feature = "source-heatmeter"))]
pub const UART_RX: u8 = parse_u8(env!("AIO_PIN_UART_RX"));
/// The GPIO that sends the heat meter's requests.
#[cfg(feature = "source-heatmeter")]
pub const UART_TX: u8 = parse_u8(env!("AIO_PIN_UART_TX"));
/// One threshold per field of `Eder::FIELDS`, like `BATTERY_THRESHOLDS`.
#[cfg(feature = "source-eder")]
pub const EDER_THRESHOLDS: [Option<u32>; Eder::THRESHOLDS] =
    parse_list(env!("AIO_THRESHOLDS_EDER"));

/// The GPIOs to the CAN transceiver of the Pyromat's bus.
#[cfg(feature = "source-pyromat")]
pub const CAN_TX: u8 = parse_u8(env!("AIO_PIN_CAN_TX"));
#[cfg(feature = "source-pyromat")]
pub const CAN_RX: u8 = parse_u8(env!("AIO_PIN_CAN_RX"));
/// One threshold per field of `Pyromat::FIELDS`, like `BATTERY_THRESHOLDS`.
#[cfg(feature = "source-pyromat")]
pub const PYROMAT_THRESHOLDS: [Option<u32>; Pyromat::THRESHOLDS] =
    parse_list(env!("AIO_THRESHOLDS_PYROMAT"));

/// Seconds between two polls of the heat meter while no water flows; with
/// flow, it's `MIN_INTERVAL_S`.
#[cfg(feature = "source-heatmeter")]
pub const HEATMETER_IDLE_INTERVAL_S: u32 = parse_u32(env!("AIO_HEATMETER_IDLE_INTERVAL"));
/// The same once no water has flowed for 2 days.
#[cfg(feature = "source-heatmeter")]
pub const HEATMETER_LONG_IDLE_INTERVAL_S: u32 = parse_u32(env!("AIO_HEATMETER_LONG_IDLE_INTERVAL"));
/// One threshold per field of `Heatmeter::FIELDS`, like `BATTERY_THRESHOLDS`.
#[cfg(feature = "source-heatmeter")]
pub const HEATMETER_THRESHOLDS: [Option<u32>; Heatmeter::THRESHOLDS] =
    parse_list(env!("AIO_THRESHOLDS_HEATMETER"));

/// SX126x only: the voltage in mV that the radio feeds its TCXO.
/// `None` when the board has no TCXO.
#[cfg(feature = "sx126x")]
pub const TCXO_MV: Option<u16> = match option_env!("AIO_TCXO_MV") {
    Some(s) => Some(parse_u16(s)),
    None => None,
};
