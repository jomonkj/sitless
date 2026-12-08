//! Time source for the engine. The reducer never reads the system clock;
//! callers pass in `Mono` values from a `Clock`.

use std::cell::Cell;
use std::ops::Add;
use std::time::Duration;

use crate::data::Day;

/// A point on a monotonic timeline, measured from an arbitrary origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mono(Duration);

impl Mono {
    pub const ZERO: Mono = Mono(Duration::ZERO);

    pub fn from_duration(d: Duration) -> Self {
        Mono(d)
    }

    /// Time from `earlier` to `self`, or zero if `earlier` is later.
    pub fn saturating_since(self, earlier: Mono) -> Duration {
        self.0.saturating_sub(earlier.0)
    }

    /// `self` moved back by `d`, stopping at the origin.
    pub fn saturating_sub(self, d: Duration) -> Mono {
        Mono(self.0.saturating_sub(d))
    }
}

impl Add<Duration> for Mono {
    type Output = Mono;
    fn add(self, rhs: Duration) -> Mono {
        Mono(self.0.saturating_add(rhs))
    }
}

/// Local wall-clock time: Unix seconds plus the UTC offset in force. The
/// engine uses it only to tell local days apart (active days, the midnight
/// reset); it never measures a duration with it, so clock changes, time
/// zones and DST cannot shorten or skip a break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    unix_secs: i64,
    utc_offset_secs: i32,
}

impl Wall {
    pub fn new(unix_secs: i64, utc_offset_secs: i32) -> Self {
        Self {
            unix_secs,
            utc_offset_secs,
        }
    }

    pub fn unix_secs(self) -> i64 {
        self.unix_secs
    }

    pub fn utc_offset_secs(self) -> i32 {
        self.utc_offset_secs
    }

    /// The same offset, `secs` later.
    pub fn plus_secs(self, secs: i64) -> Self {
        Self::new(self.unix_secs.saturating_add(secs), self.utc_offset_secs)
    }

    /// Days since 1970-01-01 in local time.
    pub fn local_day(self) -> i64 {
        self.local_secs().div_euclid(86_400)
    }

    /// The local calendar date, kept within years 0 to 9999.
    pub fn local_date(self) -> Day {
        // Howard Hinnant's civil_from_days.
        let z = self.local_day() + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        match year {
            y if y < 0 => Day::new(0, 1, 1),
            y if y > 9999 => Day::new(9999, 12, 31),
            y => Day::new(y as u16, month as u8, day as u8),
        }
        .expect("a valid date")
    }

    /// Minutes since local midnight, 0 to 1439.
    pub fn local_minute(self) -> u32 {
        (self.local_secs().rem_euclid(86_400) / 60) as u32
    }

    /// Local day of the week: 0 is Monday, 6 is Sunday.
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday.
        (self.local_day() + 3).rem_euclid(7) as usize
    }

    fn local_secs(self) -> i64 {
        self.unix_secs
            .saturating_add(i64::from(self.utc_offset_secs))
    }
}

/// The time of one engine step: monotonic time for durations and, when the
/// shell knows it, wall time for local days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub mono: Mono,
    pub wall: Option<Wall>,
}

impl Now {
    pub fn new(mono: Mono, wall: Wall) -> Self {
        Self {
            mono,
            wall: Some(wall),
        }
    }
}

impl From<Mono> for Now {
    fn from(mono: Mono) -> Self {
        Self { mono, wall: None }
    }
}

/// Anything that can tell the engine what time it is.
pub trait Clock {
    fn now(&self) -> Mono;
}

/// Monotonic clock backed by `std::time::Instant`.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock {
    origin: std::time::Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: std::time::Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Mono {
        Mono(self.origin.elapsed())
    }
}

/// Hand-driven clock for tests: time only moves when `advance` is called.
#[derive(Debug, Default)]
pub struct FakeClock {
    now: Cell<Mono>,
}

impl FakeClock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn advance(&self, by: Duration) {
        self.now.set(self.now.get() + by);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Mono {
        self.now.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_clock_starts_near_zero_and_never_goes_back() {
        let clock = SystemClock::default();
        let a = clock.now();
        let b = clock.now();
        assert!(a.saturating_since(Mono::ZERO) < Duration::from_secs(1));
        assert!(b >= a);
    }

    #[test]
    fn fake_clock_moves_only_when_advanced() {
        let clock = FakeClock::new();
        assert_eq!(clock.now(), Mono::ZERO);
        clock.advance(Duration::from_secs(5));
        assert_eq!(clock.now(), Mono::from_duration(Duration::from_secs(5)));
        assert_eq!(Mono::ZERO.saturating_since(clock.now()), Duration::ZERO);
    }
}
