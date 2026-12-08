//! Break controls: the warning before a break, snooze, skip, take a break
//! now, pause for an hour, and the sounds. Driven only through `step`.

use std::time::Duration;

use sitless_core::{
    BreakKind, Clock, Config, Effect, Event, FakeClock, Outcome, Sound, State, UserAction, step,
};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn user(action: UserAction) -> Event {
    Event::User(action)
}

/// A fresh engine with the default schedule and a clock at zero.
fn start() -> (FakeClock, State) {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    (clock, state)
}

/// Advance the clock and send one tick.
fn tick_after(clock: &FakeClock, state: &State, by: Duration) -> (State, Vec<Effect>) {
    clock.advance(by);
    step(state, &Event::Tick, clock.now())
}

#[test]
fn warning_shows_60_seconds_before_the_break() {
    let (clock, state) = start();
    let (state, effects) = tick_after(&clock, &state, secs(29 * MIN - 1));
    assert!(effects.is_empty());
    let (_, effects) = tick_after(&clock, &state, secs(1));
    assert_eq!(effects, vec![Effect::ShowWarning { starts_in: secs(60) }]);
}

#[test]
fn warning_shows_once_per_break() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN));
    let (_, effects) = tick_after(&clock, &state, secs(1));
    assert!(effects.is_empty(), "{effects:?}");
}

#[test]
fn ok_hides_the_warning_and_keeps_the_break_time() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN));
    let (state, effects) = step(&state, &user(UserAction::DismissWarning), clock.now());
    assert_eq!(effects, vec![Effect::HideWarning]);
    let (_, effects) = tick_after(&clock, &state, secs(60));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { .. })),
        "break still starts on time: {effects:?}"
    );
}

#[test]
fn sound_plays_at_break_start_and_end() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN));
    let (state, effects) = tick_after(&clock, &state, secs(MIN));
    assert_eq!(
        effects,
        vec![
            Effect::HideWarning,
            Effect::StartBreak {
                kind: BreakKind::Short,
                duration: secs(2 * MIN),
            },
            Effect::PlaySound(Sound::BreakStart),
        ]
    );
    let (_, effects) = tick_after(&clock, &state, secs(2 * MIN));
    assert_eq!(
        effects,
        vec![
            Effect::EndBreak {
                outcome: Outcome::Taken
            },
            Effect::PlaySound(Sound::BreakEnd),
        ]
    );
}

#[test]
fn take_a_break_now_starts_one_at_once() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(5 * MIN));
    let (state, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert_eq!(
        effects,
        vec![
            Effect::StartBreak {
                kind: BreakKind::Short,
                duration: secs(2 * MIN),
            },
            Effect::PlaySound(Sound::BreakStart),
        ]
    );
    assert_eq!(state.break_seconds_left(clock.now()), Some(120));
}

#[test]
fn start_now_on_the_warning_hides_it_and_starts_the_break() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN + 10));
    let (_, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert_eq!(effects.first(), Some(&Effect::HideWarning));
    assert!(effects.contains(&Effect::StartBreak {
        kind: BreakKind::Short,
        duration: secs(2 * MIN),
    }));
}

#[test]
fn take_a_break_now_during_a_break_does_nothing() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    clock.advance(secs(30));
    let (next, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(next.break_seconds_left(clock.now()), Some(90));
}

#[test]
fn warning_can_be_turned_off() {
    let clock = FakeClock::new();
    let config = Config {
        warning: None,
        ..Config::default()
    };
    let state = State::new(config, clock.now());
    let (_, effects) = tick_after(&clock, &state, secs(29 * MIN + 30));
    assert!(effects.is_empty(), "{effects:?}");
}
