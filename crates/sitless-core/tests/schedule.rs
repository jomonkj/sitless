//! Behaviour of the sitting countdown -> short break -> end path,
//! driven only through the public reducer `step` and a fake clock.

use std::time::Duration;

use sitless_core::{
    BreakKind, Clock, Config, Effect, Event, FakeClock, Outcome, Progress, Sound, State, step,
};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[test]
fn fresh_state_shows_full_sitting_time() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn tray_minutes_count_down_while_sitting() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(10 * MIN));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(20));
}

#[test]
fn break_starts_when_sitting_time_runs_out() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(30 * MIN));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert_eq!(
        effects,
        vec![
            Effect::StartBreak {
                kind: BreakKind::Short,
                duration: secs(2 * MIN),
                exercise: 0,
            },
            Effect::PlaySound(Sound::BreakStart),
        ]
    );
    assert_eq!(state.minutes_to_break(clock.now()), None);
    assert_eq!(state.break_seconds_left(clock.now()), Some(120));
}

#[test]
fn no_break_one_second_before_time() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(30 * MIN - 1));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { .. })),
        "{effects:?}"
    );
    assert_eq!(state.minutes_to_break(clock.now()), Some(1));
    assert_eq!(state.break_seconds_left(clock.now()), None);
}

#[test]
fn break_ends_taken_at_zero_and_sitting_restarts() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(30 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());

    clock.advance(secs(2 * MIN - 1));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.break_seconds_left(clock.now()), Some(1));

    clock.advance(secs(1));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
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
            Effect::PlaySound(Sound::BreakEnd),
        ]
    );
    assert_eq!(state.break_seconds_left(clock.now()), None);
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn break_due_is_the_end_of_the_sitting_countdown_and_none_on_a_break() {
    let clock = FakeClock::new();
    let start = clock.now();
    let state = State::new(Config::default(), start);
    assert_eq!(state.break_due(), Some(start + secs(30 * MIN)));
    clock.advance(secs(30 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    assert_eq!(state.break_due(), None);
    clock.advance(secs(2 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    assert_eq!(state.break_due(), Some(clock.now() + secs(30 * MIN)));
}
