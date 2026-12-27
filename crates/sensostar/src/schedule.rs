//! When to poll the meter next. Answering costs the meter's battery, and
//! values every 2 minutes only matter while water flows, so [`Schedule`]
//! waits longer without flow.

use proto::Heatmeter;

/// Without flow for this long, the long idle interval starts: 2 days.
const LONG_IDLE_AFTER_S: u64 = 2 * 24 * 60 * 60;

/// How long to wait between two polls, in seconds. The xtask makes sure that
/// `min_s <= idle_s <= long_idle_s`.
#[derive(Clone, Copy)]
pub struct Intervals {
    /// While water flows, and after a failed poll.
    pub min_s: u32,
    /// Without flow.
    pub idle_s: u32,
    /// Without flow for 2 days.
    pub long_idle_s: u32,
}

/// Chooses the time to the next poll from the meter's own readings.
///
/// Every `now_s` is in seconds on a clock that never goes back, like the
/// time since the start.
pub struct Schedule {
    intervals: Intervals,
    /// The last volume the meter gave, in l.
    last_volume: Option<u32>,
    /// When water was last seen flowing, or when the node started.
    last_flow_s: u64,
}

impl Schedule {
    /// Starts the 2 days at `now_s`: nobody knows how long the water stood
    /// still before a restart.
    pub const fn new(intervals: Intervals, now_s: u64) -> Self {
        Self {
            intervals,
            last_volume: None,
            last_flow_s: now_s,
        }
    }

    /// Seconds until the next poll, after one that ended at `now_s` with
    /// `polled`, or with `None` if it failed.
    ///
    /// A failed poll is tried again after `min_s`, so a replugged cable
    /// recovers quickly. The 2 days go on meanwhile: the volume shows
    /// afterwards whether water flowed.
    pub fn after_poll(&mut self, now_s: u64, polled: Option<&Heatmeter>) -> u32 {
        match polled.and_then(|meter| self.water_flowed(meter)) {
            Some(true) => {
                self.last_flow_s = now_s;
                self.intervals.min_s
            }
            Some(false) if now_s.saturating_sub(self.last_flow_s) >= LONG_IDLE_AFTER_S => {
                self.intervals.long_idle_s
            }
            Some(false) => self.intervals.idle_s,
            None => self.intervals.min_s,
        }
    }

    /// Whether water flows now, or did since the last volume: that catches a
    /// short pump run between two slow polls. `None` if the reading can't
    /// tell, because the flow is missing and there aren't two volumes to
    /// compare. Remembers the volume for the next poll.
    fn water_flowed(&mut self, meter: &Heatmeter) -> Option<bool> {
        let flows = (meter.flow != Heatmeter::MISSING.flow).then_some(meter.flow > 0);
        let volume = (meter.volume != Heatmeter::MISSING.volume).then_some(meter.volume);
        // Only a rise counts: a lower volume means another meter or a reset.
        let rose = volume.zip(self.last_volume).map(|(now, last)| now > last);
        self.last_volume = volume.or(self.last_volume);
        match (flows, rose) {
            (None, None) => None,
            _ => Some(flows == Some(true) || rose == Some(true)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u32 = 120;
    const IDLE: u32 = 600;
    const LONG: u32 = 3600;
    const DAY: u64 = 24 * 60 * 60;
    /// The node starts at this time, so that no test relies on 0.
    const START: u64 = 1000;

    const NO_FLOW: u16 = Heatmeter::MISSING.flow;
    const NO_VOLUME: u32 = Heatmeter::MISSING.volume;

    fn schedule() -> Schedule {
        let intervals = Intervals {
            min_s: MIN,
            idle_s: IDLE,
            long_idle_s: LONG,
        };
        Schedule::new(intervals, START)
    }

    /// A poll at `START + at` that read `flow` and `volume`.
    fn poll(schedule: &mut Schedule, at: u64, flow: u16, volume: u32) -> u32 {
        let meter = Heatmeter {
            flow,
            volume,
            ..Heatmeter::MISSING
        };
        schedule.after_poll(START + at, Some(&meter))
    }

    /// A poll at `START + at` that failed.
    fn failed(schedule: &mut Schedule, at: u64) -> u32 {
        schedule.after_poll(START + at, None)
    }

    #[test]
    fn flow_polls_often() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 543, 1000), MIN);
        // The smallest flow counts, even before the volume moves.
        assert_eq!(poll(&mut s, 120, 1, 1000), MIN);
    }

    #[test]
    fn no_flow_polls_less_often() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 543, 1000), MIN);
        assert_eq!(poll(&mut s, 120, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 720, 0, 1000), IDLE);
    }

    #[test]
    fn two_days_without_flow_poll_rarely() {
        let mut s = schedule();
        // The 2 days count from the last flow, not from the start.
        assert_eq!(poll(&mut s, DAY, 543, 1000), MIN);
        assert_eq!(poll(&mut s, 3 * DAY - 1, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 3 * DAY, 0, 1000), LONG);
        assert_eq!(poll(&mut s, 30 * DAY, 0, 1000), LONG);
        // Flow ends it at once, and the 2 days start again.
        assert_eq!(poll(&mut s, 31 * DAY, 543, 1000), MIN);
        assert_eq!(poll(&mut s, 31 * DAY + 120, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 33 * DAY, 0, 1000), LONG);
    }

    #[test]
    fn a_risen_volume_counts_as_flow() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 2 * DAY, 0, 1000), LONG);
        // The pump ran between two polls and stands still again.
        assert_eq!(poll(&mut s, 2 * DAY + 3600, 0, 1001), MIN);
        // It also started the 2 days again.
        assert_eq!(poll(&mut s, 2 * DAY + 3720, 0, 1001), IDLE);
        assert_eq!(poll(&mut s, 4 * DAY + 3599, 0, 1001), IDLE);
        assert_eq!(poll(&mut s, 4 * DAY + 3600, 0, 1001), LONG);
    }

    #[test]
    fn a_lower_volume_is_no_flow() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 600, 0, 5), IDLE);
        // From then on, the lower one is what counts.
        assert_eq!(poll(&mut s, 1200, 0, 6), MIN);
    }

    #[test]
    fn a_failed_poll_is_tried_again_soon() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 0, 1000), IDLE);
        assert_eq!(failed(&mut s, 600), MIN);
        assert_eq!(poll(&mut s, 720, 0, 1000), IDLE);
        // It doesn't start the 2 days again.
        assert_eq!(failed(&mut s, 2 * DAY - 120), MIN);
        assert_eq!(poll(&mut s, 2 * DAY, 0, 1000), LONG);
        assert_eq!(failed(&mut s, 2 * DAY + 3600), MIN);
        assert_eq!(poll(&mut s, 2 * DAY + 3720, 0, 1000), LONG);
    }

    #[test]
    fn a_volume_that_rose_during_failed_polls_counts() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 0, 1000), IDLE);
        assert_eq!(failed(&mut s, 600), MIN);
        assert_eq!(poll(&mut s, 720, 0, 1200), MIN);
    }

    #[test]
    fn without_a_flow_the_volume_decides() {
        let mut s = schedule();
        // One volume alone doesn't tell.
        assert_eq!(poll(&mut s, 0, NO_FLOW, 1000), MIN);
        assert_eq!(poll(&mut s, 120, NO_FLOW, 1000), IDLE);
        assert_eq!(poll(&mut s, 720, NO_FLOW, 1001), MIN);
    }

    #[test]
    fn without_a_volume_the_flow_decides() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 0, NO_VOLUME), IDLE);
        assert_eq!(poll(&mut s, 600, 543, NO_VOLUME), MIN);
        // A volume that comes back is compared with the last one there was.
        assert_eq!(poll(&mut s, 720, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 1320, 0, NO_VOLUME), IDLE);
        assert_eq!(poll(&mut s, 1920, 0, 1001), MIN);
    }

    #[test]
    fn without_both_its_like_a_failed_poll() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 0, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 600, NO_FLOW, NO_VOLUME), MIN);
        assert_eq!(poll(&mut s, 2 * DAY, 0, 1000), LONG);
    }

    #[test]
    fn a_restart_starts_the_two_days_again() {
        let mut s = schedule();
        assert_eq!(poll(&mut s, 2 * DAY, 0, 1000), LONG);
        let mut s = schedule();
        // The first volume after a restart is no rise.
        assert_eq!(poll(&mut s, 0, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 2 * DAY - 1, 0, 1000), IDLE);
        assert_eq!(poll(&mut s, 2 * DAY, 0, 1000), LONG);
    }
}
