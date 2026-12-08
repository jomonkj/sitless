//! Time source for the engine. The reducer never reads the system clock;
//! callers pass in `Mono` values from a `Clock`.

use std::cell::Cell;
use std::ops::Add;
use std::time::Duration;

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
