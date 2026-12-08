//! Time away from the computer: idle, sleep and lock.
//! Driven only through the public reducer `step` and a fake clock.

use std::time::Duration;

use sitless_core::{Clock, Config, Effect, Event, FakeClock, Outcome, Progress, State, step};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[test]
fn idle_at_the_limit_resets_the_sitting_countdown() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(20 * MIN));
    let (state, effects) = step(&state, &Event::IdleFor(secs(2 * MIN)), clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn idle_under_the_limit_changes_nothing() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(20 * MIN));
    let (state, effects) = step(&state, &Event::IdleFor(secs(2 * MIN - 1)), clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(10));
}

#[test]
fn idle_reset_does_not_count_toward_the_long_break() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    assert_eq!(state.breaks_since_long_break(), 0);
    // One real break...
    clock.advance(secs(30 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    clock.advance(secs(2 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    assert_eq!(state.breaks_since_long_break(), 1);
    // ...then an idle reset, which is not one.
    clock.advance(secs(10 * MIN));
    let (state, _) = step(&state, &Event::IdleFor(secs(5 * MIN)), clock.now());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
    assert_eq!(state.breaks_since_long_break(), 1);
}

#[test]
fn idle_during_a_break_does_not_end_or_restart_it() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(30 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    clock.advance(secs(MIN));
    let (state, effects) = step(&state, &Event::IdleFor(secs(10 * MIN)), clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.break_seconds_left(clock.now()), Some(60));
}

#[test]
fn sleep_stops_the_countdown_and_wake_restarts_it_from_full() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(25 * MIN));
    let (state, effects) = step(&state, &Event::Sleep, clock.now());
    assert!(effects.is_empty());
    // Asleep for longer than the sitting time: ticks start no break.
    clock.advance(secs(60 * MIN));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.is_empty());
    let (state, effects) = step(&state, &Event::Wake, clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
    clock.advance(secs(30 * MIN - 1));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { .. })),
        "break started early: {effects:?}"
    );
}

#[test]
fn lock_stops_the_countdown_and_unlock_restarts_it_from_full() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(10 * MIN));
    let (state, _) = step(&state, &Event::Lock, clock.now());
    assert!(state.is_stopped());
    clock.advance(secs(45 * MIN));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.is_empty());
    let (state, effects) = step(&state, &Event::Unlock, clock.now());
    assert!(effects.is_empty());
    assert!(!state.is_stopped());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn waking_to_a_locked_screen_keeps_the_countdown_stopped_until_unlock() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(10 * MIN));
    let (state, _) = step(&state, &Event::Lock, clock.now());
    let (state, _) = step(&state, &Event::Sleep, clock.now());
    clock.advance(secs(5 * MIN));
    let (state, _) = step(&state, &Event::Wake, clock.now());
    assert!(state.is_stopped(), "countdown runs on the lock screen");
    // The user takes 40 minutes to come back and unlock.
    clock.advance(secs(40 * MIN));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.is_empty());
    let (state, _) = step(&state, &Event::Unlock, clock.now());
    assert!(!state.is_stopped());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn idle_while_stopped_changes_nothing() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &Event::Lock, clock.now());
    clock.advance(secs(10 * MIN));
    let (state, effects) = step(&state, &Event::IdleFor(secs(10 * MIN)), clock.now());
    assert!(effects.is_empty());
    assert!(state.is_stopped());
}

#[test]
fn sleep_during_a_break_ends_it_as_taken() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(30 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    clock.advance(secs(30));
    let (state, effects) = step(&state, &Event::Sleep, clock.now());
    assert_eq!(
        effects,
        vec![
            Effect::EndBreak {
                outcome: Outcome::Taken
            },
            Effect::Persist(Progress {
                next_exercise: 1,
                breaks_since_long_break: 1,
            }),
        ]
    );
    assert!(state.is_stopped());
    assert_eq!(state.break_seconds_left(clock.now()), None);
    let (state, effects) = step(&state, &Event::Wake, clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}
