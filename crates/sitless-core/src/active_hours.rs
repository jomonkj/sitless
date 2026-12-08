//! Active hours and days: when reminders run.

use crate::Wall;

/// Minutes in a day; `ActiveHours::end` may be this (midnight at the end).
pub const DAY_MINUTES: u32 = 24 * 60;

/// Reminders run from `start` to `end` local time on the days that are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveHours {
    /// Minutes after local midnight, included.
    pub start: u32,
    /// Minutes after local midnight, not included; up to [`DAY_MINUTES`].
    pub end: u32,
    /// Monday first.
    pub days: [bool; 7],
}

impl ActiveHours {
    /// All day, every day.
    pub const ALWAYS: ActiveHours = ActiveHours {
        start: 0,
        end: DAY_MINUTES,
        days: [true; 7],
    };

    /// Reminders run at local time `wall`.
    pub fn contains(&self, wall: Wall) -> bool {
        let minute = wall.local_minute();
        self.days[wall.weekday()] && self.start <= minute && minute < self.end
    }
}

impl Default for ActiveHours {
    fn default() -> Self {
        Self::ALWAYS
    }
}
