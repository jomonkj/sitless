//! Sitting time for History, measured on the engine's clock.

use std::time::Duration;

use sitless_core::{Clock, FakeClock, SittingTime};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn counts_whole_seconds_while_sitting_and_keeps_the_parts() {
    let clock = FakeClock::new();
    let mut sitting = SittingTime::new();
    assert_eq!(
        sitting.tick(clock.now(), true),
        Duration::ZERO,
        "first tick"
    );
    let mut total = Duration::ZERO;
    for _ in 0..4 {
        clock.advance(ms(1_500));
        total += sitting.tick(clock.now(), true);
    }
    assert_eq!(total, Duration::from_secs(6));
}

#[test]
fn time_not_sitting_is_not_counted() {
    let clock = FakeClock::new();
    let mut sitting = SittingTime::new();
    sitting.tick(clock.now(), true);
    clock.advance(ms(1_000));
    assert_eq!(sitting.tick(clock.now(), false), Duration::ZERO);
    clock.advance(ms(1_000));
    assert_eq!(sitting.tick(clock.now(), true), Duration::from_secs(1));
}

#[test]
fn a_long_gap_between_ticks_is_not_sitting() {
    let clock = FakeClock::new();
    let mut sitting = SittingTime::new();
    sitting.tick(clock.now(), true);
    clock.advance(Duration::from_secs(60));
    assert_eq!(sitting.tick(clock.now(), true), Duration::ZERO);
    clock.advance(Duration::from_secs(1));
    assert_eq!(sitting.tick(clock.now(), true), Duration::from_secs(1));
}
