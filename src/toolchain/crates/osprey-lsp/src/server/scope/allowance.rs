//! The CPU time that work nobody waits for may use [LSP-IDLE-CPU]: a short
//! burst at full speed, then a fifth of one core. Saves by other programs kept
//! a server at 100% of a core, or more, for as long as they went on (#1030).

use std::time::{Duration, Instant};

/// How long background work runs at full speed after a quiet time.
const BURST: Duration = Duration::from_secs(10);
/// Each second of work past the burst waits for this many seconds.
const REST: u32 = 5;

#[derive(Debug, Default)]
pub(super) struct Allowance {
    /// When the work done so far is paid for.
    paid: Option<Instant>,
}

impl Allowance {
    /// Record background work that ended at `now` and took `spent`.
    pub(super) fn spend(&mut self, spent: Duration, now: Instant) {
        let from = self.paid.map_or(now, |paid| paid.max(now));
        self.paid = Some(from + spent * REST);
    }

    /// When background work may run again; `None` when it may now.
    pub(super) fn due(&self, now: Instant) -> Option<Instant> {
        let due = self.paid?.checked_sub(BURST * REST)?;
        (due > now).then_some(due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Does `each` seconds of work whenever it may, for `total` seconds.
    fn worked(each: u64, total: u64) -> Duration {
        let start = Instant::now() + BURST * REST;
        let end = start + Duration::from_secs(total);
        let (mut now, mut done) = (start, Duration::ZERO);
        let mut allowance = Allowance::default();
        while now < end {
            if let Some(due) = allowance.due(now) {
                assert!(due > now, "a due time in the past would spin");
                now = due;
                continue;
            }
            now += Duration::from_secs(each);
            done += Duration::from_secs(each);
            allowance.spend(Duration::from_secs(each), now);
        }
        done
    }

    #[test]
    fn endless_background_work_uses_a_fifth_of_a_core_after_its_burst() {
        for each in [1, 3, 12] {
            let hour = worked(each, 3600).as_secs();
            let most = 3600 / u64::from(REST) + BURST.as_secs() + 2 * each;
            assert!(
                (600..=most).contains(&hour),
                "{each} s: {hour} s in an hour"
            );
        }
    }

    #[test]
    fn a_short_burst_is_never_held_back_and_a_quiet_time_restores_it() {
        assert_eq!(worked(1, 8).as_secs(), 8);
        let start = Instant::now() + BURST * REST;
        let mut allowance = Allowance::default();
        allowance.spend(BURST * 3, start);
        assert!(allowance.due(start).is_some());
        let later = start + BURST * 3 * REST;
        assert_eq!(allowance.due(later), None);
        allowance.spend(Duration::from_secs(9), later);
        assert_eq!(allowance.due(later), None, "the burst is whole again");
    }
}
