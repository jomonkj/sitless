//! One log line per break start, for the timer-accuracy measurement
//! (`scripts/measure/timer.sh`): how far the start was from the time the
//! sitting countdown was due, in wall-clock time.

use sitless_core::Mono;

/// Remembers, in wall time, when the current sitting countdown is due.
#[derive(Default)]
pub struct BreakLog {
    due: Option<Due>,
}

struct Due {
    mono: Mono,
    /// Unix milliseconds, fixed when the countdown started.
    wall_ms: i64,
    /// A meeting or full-screen app held the break past its due time.
    held: bool,
}

impl BreakLog {
    /// Call after every engine step with the engine's `break_due`, whether
    /// the due break is waiting for an app, and the time now. A new due
    /// time is turned into wall time once, so a stalled tick loop shows up
    /// as a late start instead of moving the due time with it.
    pub fn follow(&mut self, due: Option<Mono>, waiting: bool, now: Mono, wall_ms: i64) {
        let Some(due) = due else {
            self.due = None;
            return;
        };
        match &mut self.due {
            Some(d) if d.mono == due => d.held |= waiting,
            _ => {
                let ahead =
                    i64::try_from(due.saturating_since(now).as_millis()).unwrap_or(i64::MAX);
                self.due = Some(Due {
                    mono: due,
                    wall_ms: wall_ms.saturating_add(ahead),
                    held: waiting,
                });
            }
        }
    }

    /// The log line for a break that started at `wall_ms`; `scheduled` is
    /// false for a break the user asked for.
    pub fn break_started(&self, scheduled: bool, wall_ms: i64) -> String {
        match (&self.due, scheduled) {
            (Some(due), true) => {
                let off = wall_ms - due.wall_ms;
                let sign = if off < 0 { '-' } else { '+' };
                let off = off.unsigned_abs();
                format!(
                    "break-start {} offset={sign}{}.{:03}s due_ms={} at_ms={wall_ms}",
                    if due.held { "held" } else { "scheduled" },
                    off / 1000,
                    off % 1000,
                    due.wall_ms,
                )
            }
            _ => format!("break-start on-demand at_ms={wall_ms}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const T0: i64 = 1_765_000_000_000;

    fn mono(secs: u64) -> Mono {
        Mono::from_duration(Duration::from_secs(secs))
    }

    #[test]
    fn a_scheduled_break_reports_how_late_it_started() {
        let mut log = BreakLog::default();
        log.follow(Some(mono(1800)), false, mono(0), T0);
        assert_eq!(
            log.break_started(true, T0 + 1_800_300),
            format!(
                "break-start scheduled offset=+0.300s due_ms={} at_ms={}",
                T0 + 1_800_000,
                T0 + 1_800_300
            )
        );
    }

    #[test]
    fn an_early_start_has_a_negative_offset() {
        let mut log = BreakLog::default();
        log.follow(Some(mono(1800)), false, mono(0), T0);
        assert!(
            log.break_started(true, T0 + 1_798_750)
                .contains("offset=-1.250s")
        );
    }

    #[test]
    fn the_due_time_is_fixed_when_the_countdown_starts_not_on_every_tick() {
        let mut log = BreakLog::default();
        log.follow(Some(mono(1800)), false, mono(0), T0);
        // Ten minutes later the wall clock is 12 s ahead of the monotonic
        // clock (a stalled tick loop); the due time must not move with it.
        log.follow(Some(mono(1800)), false, mono(600), T0 + 612_000);
        assert!(
            log.break_started(true, T0 + 1_800_000)
                .contains("offset=+0.000s")
        );
    }

    #[test]
    fn a_new_countdown_gets_a_new_due_time() {
        let mut log = BreakLog::default();
        log.follow(Some(mono(1800)), false, mono(0), T0);
        log.follow(Some(mono(2000)), false, mono(200), T0 + 200_000);
        assert!(
            log.break_started(true, T0 + 2_005_000)
                .contains("offset=+5.000s")
        );
    }

    #[test]
    fn a_break_held_by_a_meeting_app_says_so() {
        let mut log = BreakLog::default();
        log.follow(Some(mono(1800)), false, mono(0), T0);
        log.follow(Some(mono(1800)), true, mono(1801), T0 + 1_801_000);
        assert!(
            log.break_started(true, T0 + 1_900_000)
                .starts_with("break-start held ")
        );
        log.follow(Some(mono(4000)), false, mono(2200), T0 + 2_200_000);
        assert!(
            log.break_started(true, T0 + 4_000_000)
                .starts_with("break-start scheduled ")
        );
    }

    #[test]
    fn a_break_asked_for_is_on_demand() {
        let mut log = BreakLog::default();
        log.follow(Some(mono(1800)), false, mono(0), T0);
        assert_eq!(
            log.break_started(false, T0 + 60_000),
            format!("break-start on-demand at_ms={}", T0 + 60_000)
        );
    }
}
