//! Sitting time for History, measured on the engine's [`Clock`](crate::Clock).

use std::time::Duration;

use crate::Mono;

/// A gap between ticks longer than this is sleep or a stalled timer, not
/// sitting.
pub const MAX_TICK_GAP: Duration = Duration::from_secs(5);

/// Turns ticks into whole seconds of sitting, keeping parts of a second
/// for the next tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct SittingTime {
    last: Option<Mono>,
    carry: Duration,
}

impl SittingTime {
    pub fn new() -> Self {
        Self::default()
    }

    /// Call once a tick with the clock's time. `sitting`: the engine was
    /// sitting (see [`State::is_sitting`](crate::State::is_sitting)) since
    /// the last tick. Returns the whole seconds to add to today.
    pub fn tick(&mut self, now: Mono, sitting: bool) -> Duration {
        let gap = self
            .last
            .map_or(Duration::ZERO, |last| now.saturating_since(last));
        self.last = Some(now);
        if !sitting || gap > MAX_TICK_GAP {
            return Duration::ZERO;
        }
        self.carry += gap;
        let whole = Duration::from_secs(self.carry.as_secs());
        self.carry -= whole;
        whole
    }
}
