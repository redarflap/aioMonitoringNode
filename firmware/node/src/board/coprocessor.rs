//! The coprocessor of a deep-sleep node, and the deep sleep itself.
//!
//! The coprocessor is the C6's LP core or the S3's ULP-RISC-V. It runs
//! `firmware/lp-tempsense`, which the xtask builds before this firmware, and
//! keeps all its state in the `lp-shared` block at the top of its RAM.

use esp_hal::gpio::{DriveMode, Level, Output, OutputConfig};
use esp_hal::rtc_cntl::SocResetReason;
use esp_hal::rtc_cntl::sleep::{LowPower, RtcSleepConfig};
use esp_hal::time::{Duration, Instant};
use lp_shared::Block;

#[cfg(feature = "esp32c6")]
use esp_hal::lp_core::{LpCore as Core, LpCoreWakeupSource as CoreWakeupSource};
// S3 only; delete this together with S3 support.
#[cfg(feature = "esp32s3")]
use esp_hal::lp_core::{UlpCore as Core, UlpCoreWakeupSource as CoreWakeupSource};

use super::{OneWireBus, OneWirePower};
use crate::config;

/// Where the HP core sees the block, and the coprocessor RAM it is in.
#[cfg(feature = "esp32c6")]
const BLOCK: usize = lp_shared::address::C6;
#[cfg(feature = "esp32s3")]
const BLOCK: usize = lp_shared::address::S3;
const COPROCESSOR_RAM: usize = 0x5000_0000;

// `Block::new` takes at most MAX_BUSES pins. The xtask already keeps the
// buses on LP pins, and the C6 has only 8 of them.
const _: () = assert!(config::ONEWIRE_BUSES <= lp_shared::MAX_BUSES);

/// Runs `$body` with the constant `PIN` set to GPIO `$gpio`: esp-hal wants
/// the LP pin number as a constant, so each LP pin gets a match arm. On both
/// chips the LP pin number is the GPIO number.
macro_rules! with_lp_pin {
    ($gpio:expr, $body:expr) => {
        #[cfg(feature = "esp32c6")]
        with_lp_pin!($gpio, $body, 0, 1, 2, 3, 4, 5, 6, 7);
        // S3 only.
        #[cfg(feature = "esp32s3")]
        with_lp_pin!(
            $gpio, $body, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
            21
        );
    };
    ($gpio:expr, $body:expr, $($n:literal),+) => {
        match $gpio {
            $($n => {
                const PIN: u8 = $n;
                $body
            })+
            _ => unreachable!("the xtask allows only LP pins for 1-Wire on deep-sleep nodes"),
        }
    };
}

/// The coprocessor, and the low-power part of the chip that does the deep
/// sleep.
pub struct Coprocessor {
    #[cfg(feature = "esp32c6")]
    core: esp_hal::peripherals::LP_CORE<'static>,
    #[cfg(feature = "esp32s3")]
    core: esp_hal::peripherals::ULP_RISCV_CORE<'static>,
    lpwr: esp_hal::peripherals::LPWR<'static>,
}

impl Coprocessor {
    #[cfg(feature = "esp32c6")]
    pub fn new(
        core: esp_hal::peripherals::LP_CORE<'static>,
        lpwr: esp_hal::peripherals::LPWR<'static>,
    ) -> Self {
        Self { core, lpwr }
    }

    #[cfg(feature = "esp32s3")]
    pub fn new(
        core: esp_hal::peripherals::ULP_RISCV_CORE<'static>,
        lpwr: esp_hal::peripherals::LPWR<'static>,
    ) -> Self {
        Self { core, lpwr }
    }

    /// The block, if this wake is the coprocessor asking for a packet.
    ///
    /// The wake cause can't tell: the C6 clears it when its LP core halts. So
    /// it's a wake from deep sleep with a block that wants a packet. After
    /// any other start the block is stale or random, and this returns `None`.
    #[allow(
        clippy::large_stack_frames,
        reason = "the block is about 1 KB; it's copied once per wake, on the main stack, \
        which gets all the RAM that is left over"
    )]
    pub fn block_to_send(&self) -> Option<Block> {
        if esp_hal::system::reset_reason() != Some(SocResetReason::CoreDeepSleep) {
            return None;
        }
        // SAFETY: the block is plain memory, and any bytes are a valid
        // `Block`. The coprocessor sets "wants a packet" as the last write of
        // its run, then halts, so a block that wants one is complete.
        let block = unsafe { core::ptr::read_volatile(BLOCK as *const Block) };
        (block.is_valid() && block.wants_packet()).then_some(block)
    }

    /// Loads the coprocessor program, writes `block` behind it, hands the
    /// 1-Wire pins over and starts the coprocessor. Then deep-sleeps until
    /// the coprocessor wakes the chip, or the backup timer does after
    /// 2 × `heartbeat`. Either wake starts the firmware from the top.
    ///
    /// Takes the 1-Wire buses and their power switch, so that no HP driver is
    /// left on the pins.
    #[allow(
        clippy::large_stack_frames,
        reason = "the block is about 1 KB; it's copied once per wake, on the main stack, \
        which gets all the RAM that is left over"
    )]
    pub fn start_and_sleep(
        self,
        block: &Block,
        _buses: [OneWireBus; config::ONEWIRE_BUSES],
        _power: OneWirePower,
    ) -> ! {
        // Stops the coprocessor and clears its RAM, block included.
        let mut core = Core::new(self.core);
        // `load_lp_code!` copies the program to where esp-hal's linker script
        // puts `_rtc_fast_data_start` (C6) or `_rtc_slow_data_start` (S3).
        // That must be the start of the RAM, where the program is linked.
        assert_eq!(
            code_start(),
            COPROCESSOR_RAM,
            "the coprocessor RAM isn't free"
        );
        let code = include!(concat!(env!("OUT_DIR"), "/lp_code.rs"));
        // SAFETY: the coprocessor is stopped, and its linker script keeps
        // this memory free for the block.
        unsafe { core::ptr::write_volatile(BLOCK as *mut Block, *block) };
        for gpio in config::ONEWIRE_PINS {
            hand_over_bus(gpio);
        }
        if let Some(gpio) = config::ONEWIRE_POWER {
            hand_over_power(gpio);
        }

        // Wakes the chip only when the coprocessor asks: it does that after
        // the HP core sleeps, and never misses because the wake source is on
        // before it starts.
        #[cfg(feature = "esp32c6")]
        core.enable_wakeup();
        #[cfg(feature = "esp32s3")]
        core.enable_wakeup(esp_hal::lp_core::WakeupConfig::default());
        #[cfg(feature = "esp32c6")]
        keep_lp_peripherals_on();
        code.run(&mut core, CoreWakeupSource::HpCpu);
        deep_sleep(self.lpwr)
    }

    /// Deep-sleeps with the coprocessor stopped, so nothing is polled or
    /// sent. Only the backup timer wakes the chip, for a cold boot.
    ///
    /// Takes the power switch, so that the supply is off for good.
    pub fn sleep_without_polling(self, mut power: OneWirePower) -> ! {
        power.off();
        // Also clears the block, so that the next wake is a cold boot.
        let mut core = Core::new(self.core);
        // The coprocessor's last request may still be there, and would wake
        // the chip right away.
        core.disable_wakeup();
        deep_sleep(self.lpwr)
    }
}

/// Deep-sleeps until an armed wake-up, or until the backup timer after
/// 2 × `heartbeat`.
fn deep_sleep(lpwr: esp_hal::peripherals::LPWR<'static>) -> ! {
    let mut low_power = LowPower::new(lpwr);
    let backup = Duration::from_secs(2 * u64::from(config::HEARTBEAT_S));
    low_power.set_wakeup_deadline(Instant::now() + backup);
    low_power.sleep_deep_with_rejection(RtcSleepConfig::deep());

    // The coprocessor asked for the HP core before it slept. That can't
    // happen, because the coprocessor's first run always sleeps first. If it
    // does, start over: a cold boot polls and sends right away.
    defmt::warn!("deep sleep rejected; restarting");
    esp_hal::system::software_reset()
}

/// Keeps the C6's LP peripherals powered through the deep sleep, also while
/// the LP core is halted: the LP IO holds the 1-Wire supply's pin during a
/// conversion, and ESP-IDF keeps them on so that the LP timer can wake the LP
/// core.
///
/// esp-hal 1.2.2 (1.3.0 too) asks for the same when the LP core may wake the
/// chip, but then its `RtcSleepConfig` switches them off for every deep
/// sleep. These bits overrule that. They are on after power-on, and esp-hal
/// clears them at every start.
#[cfg(feature = "esp32c6")]
fn keep_lp_peripherals_on() {
    esp_hal::peripherals::PMU::regs()
        .power_pd_lpperi_cntl()
        .modify(|_, w| {
            w.force_lp_peri_pu().set_bit();
            w.force_lp_peri_no_iso().set_bit();
            w.force_lp_peri_no_reset().set_bit()
        });
}

/// The address `load_lp_code!` copies the program to.
fn code_start() -> usize {
    unsafe extern "C" {
        #[cfg(feature = "esp32c6")]
        static _rtc_fast_data_start: u32;
        #[cfg(feature = "esp32s3")]
        static _rtc_slow_data_start: u32;
    }
    // Taking only the symbol's address is safe.
    #[cfg(feature = "esp32c6")]
    let start = &raw const _rtc_fast_data_start;
    #[cfg(feature = "esp32s3")]
    let start = &raw const _rtc_slow_data_start;
    start as usize
}

/// Hands the 1-Wire bus on GPIO `gpio` to the coprocessor, as an open-drain
/// pin that is also read back.
fn hand_over_bus(gpio: u8) {
    // Open drain and high: the line stays released while the pad changes
    // hands.
    let pin = Output::new(
        super::pin(gpio),
        Level::High,
        OutputConfig::default().with_drive_mode(DriveMode::OpenDrain),
    );
    // The pad keeps its new setup when the token is dropped.
    with_lp_pin!(gpio, {
        let Ok(handed) = pin.into_open_drain_lp::<PIN>() else {
            unreachable!("on both chips, the LP pin number is the GPIO number")
        };
        // esp-hal switches the internal pull-up on. The bus has its own, and
        // this one would feed the sensors through the data line while their
        // supply is off.
        handed.pullup_enable(false);
    });
}

/// Hands the switch of the 1-Wire supply on GPIO `gpio` to the coprocessor.
/// The coprocessor sets the pin's level right after its start.
fn hand_over_power(gpio: u8) {
    let pin = super::output(gpio, Level::Low);
    with_lp_pin!(gpio, {
        let handed = pin.into_lp::<PIN>().is_ok();
        debug_assert!(handed);
    });
}
