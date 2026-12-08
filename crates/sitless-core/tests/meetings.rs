//! Meetings: a due break waits while a meeting app or a full-screen app
//! is in front, and starts as soon as it leaves the front.

use std::time::Duration;

use sitless_core::{BreakKind, Clock, Config, Effect, Event, FakeClock, State, UserAction, step};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn in_meeting() -> Event {
    Event::FrontApp {
        meeting: true,
        fullscreen: false,
    }
}

fn full_screen() -> Event {
    Event::FrontApp {
        meeting: false,
        fullscreen: true,
    }
}

fn plain_app() -> Event {
    Event::FrontApp {
        meeting: false,
        fullscreen: false,
    }
}

fn starts_break(effects: &[Effect]) -> bool {
    effects
        .iter()
        .any(|e| matches!(e, Effect::StartBreak { .. }))
}

/// Ticks once a second from now until `until` (relative), returning the
/// state and every effect seen.
fn tick_for(clock: &FakeClock, state: State, until: Duration) -> (State, Vec<Effect>) {
    let mut state = state;
    let mut all = Vec::new();
    for _ in 0..until.as_secs() {
        clock.advance(secs(1));
        let (next, effects) = step(&state, &Event::Tick, clock.now());
        state = next;
        all.extend(effects);
    }
    (state, all)
}

#[test]
fn a_due_break_waits_while_a_meeting_app_is_in_front() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &in_meeting(), clock.now());
    let (state, effects) = tick_for(&clock, state, secs(45 * MIN));
    assert!(!starts_break(&effects), "{effects:?}");
    assert!(state.waiting_for_app(clock.now()));
    assert_eq!(state.seconds_to_break(clock.now()), Some(0));
}

#[test]
fn the_held_break_starts_when_the_meeting_app_leaves_the_front() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &in_meeting(), clock.now());
    let (state, _) = tick_for(&clock, state, secs(40 * MIN));
    let (state, effects) = step(&state, &plain_app(), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(
        effects.contains(&Effect::StartBreak {
            kind: BreakKind::Short,
            duration: secs(2 * MIN),
            exercise: 0,
        }),
        "{effects:?}"
    );
    assert!(!state.waiting_for_app(clock.now()));
}

#[test]
fn a_full_screen_app_holds_the_break_when_the_switch_is_on() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &full_screen(), clock.now());
    let (state, effects) = tick_for(&clock, state, secs(31 * MIN));
    assert!(!starts_break(&effects), "{effects:?}");
    assert!(state.waiting_for_app(clock.now()));
}

#[test]
fn a_full_screen_app_does_not_hold_the_break_when_the_switch_is_off() {
    let clock = FakeClock::new();
    let config = Config {
        wait_fullscreen: false,
        ..Config::default()
    };
    let state = State::new(config, clock.now());
    let (state, _) = step(&state, &full_screen(), clock.now());
    let (_, effects) = tick_for(&clock, state, secs(31 * MIN));
    assert!(starts_break(&effects), "{effects:?}");
}

#[test]
fn no_warning_shows_over_a_meeting() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &in_meeting(), clock.now());
    let (_, effects) = tick_for(&clock, state, secs(30 * MIN));
    assert!(effects.is_empty(), "{effects:?}");
}

#[test]
fn a_warning_already_up_hides_when_a_meeting_comes_to_the_front() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, effects) = tick_for(&clock, state, secs(29 * MIN + 30));
    assert!(
        matches!(effects[..], [Effect::ShowWarning { .. }]),
        "{effects:?}"
    );
    let (state, effects) = step(&state, &in_meeting(), clock.now());
    assert_eq!(effects, vec![Effect::HideWarning]);
    let (_, effects) = tick_for(&clock, state, secs(1));
    assert!(effects.is_empty(), "still in the meeting: {effects:?}");
}

#[test]
fn leaving_the_meeting_before_the_break_is_due_brings_the_warning_back() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &in_meeting(), clock.now());
    let (state, effects) = tick_for(&clock, state, secs(29 * MIN + 30));
    assert!(effects.is_empty(), "{effects:?}");
    let (state, _) = step(&state, &plain_app(), clock.now());
    let (_, effects) = tick_for(&clock, state, secs(1));
    assert!(
        matches!(effects[..], [Effect::ShowWarning { .. }]),
        "{effects:?}"
    );
}

#[test]
fn the_user_can_still_take_a_break_during_a_meeting() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &in_meeting(), clock.now());
    let (_, effects) = step(&state, &Event::User(UserAction::TakeBreakNow), clock.now());
    assert!(starts_break(&effects), "{effects:?}");
}

#[test]
fn turning_the_switch_off_releases_a_break_held_by_full_screen() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &full_screen(), clock.now());
    let (state, _) = tick_for(&clock, state, secs(35 * MIN));
    let off = Config {
        wait_fullscreen: false,
        ..Config::default()
    };
    let (state, _) = step(&state, &Event::ConfigChanged(off), clock.now());
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert!(starts_break(&effects), "{effects:?}");
}

#[test]
fn not_waiting_when_the_break_is_not_due_yet() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &in_meeting(), clock.now());
    let (state, _) = tick_for(&clock, state, secs(10 * MIN));
    assert!(!state.waiting_for_app(clock.now()));
    assert_eq!(state.minutes_to_break(clock.now()), Some(20));
}
