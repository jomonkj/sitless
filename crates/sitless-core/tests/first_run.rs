//! First run: no reminder before the user presses **I understand, start**.

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{Clock, Config, Effect, Event, FakeClock, State, UserAction, step};

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[test]
fn nothing_happens_before_start() {
    let clock = FakeClock::new();
    let mut state = State::before_first_run(Config::default());
    assert!(!state.is_started());
    assert_eq!(state.minutes_to_break(clock.now()), None);
    for _ in 0..10 {
        clock.advance(secs(60 * 60));
        let (next, effects) = step(&state, &Event::Tick, clock.now());
        assert!(effects.is_empty(), "{effects:?}");
        state = next;
    }
    let (_, effects) = step(&state, &Event::User(UserAction::TakeBreakNow), clock.now());
    assert!(effects.is_empty());
}

#[test]
fn start_begins_the_first_sitting_period() {
    let clock = FakeClock::new();
    let state = State::before_first_run(Config::default());
    clock.advance(secs(500));
    let (state, effects) = step(&state, &Event::User(UserAction::Start), clock.now());
    assert!(effects.is_empty());
    assert!(state.is_started());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
    clock.advance(secs(30 * 60));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { .. }))
    );
}

#[test]
fn the_preset_chosen_before_start_sets_the_first_break() {
    let clock = FakeClock::new();
    let state = State::before_first_run(Config::default());
    let chosen = Config {
        sitting: secs(45 * 60),
        short_break: secs(5 * 60),
        ..Config::default()
    };
    let (state, _) = step(&state, &Event::ConfigChanged(chosen), clock.now());
    assert!(!state.is_started());
    let (state, _) = step(&state, &Event::User(UserAction::Start), clock.now());
    assert_eq!(state.minutes_to_break(clock.now()), Some(45));
}

#[test]
fn start_does_nothing_once_started() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    clock.advance(secs(10 * 60));
    let (next, effects) = step(&state, &Event::User(UserAction::Start), clock.now());
    assert_eq!(next, state);
    assert!(effects.is_empty());
}

fn arb_event() -> impl Strategy<Value = Event> {
    let action = prop_oneof![
        Just(UserAction::DismissWarning),
        Just(UserAction::TakeBreakNow),
        Just(UserAction::Snooze),
        Just(UserAction::Skip),
        Just(UserAction::Pause),
        Just(UserAction::Resume),
    ];
    prop_oneof![
        4 => Just(Event::Tick),
        1 => (0u64..3 * 60 * 60).prop_map(|s| Event::IdleFor(secs(s))),
        1 => Just(Event::Sleep),
        1 => Just(Event::Wake),
        1 => Just(Event::Lock),
        1 => Just(Event::Unlock),
        1 => (15u64..=90).prop_map(|m| Event::ConfigChanged(Config {
            sitting: secs(m * 60),
            ..Config::default()
        })),
        3 => action.prop_map(Event::User),
    ]
}

proptest! {
    /// Shown once, before the first reminder: until Start, no warning,
    /// break or sound, whatever happens.
    #[test]
    fn no_reminder_before_start(
        inputs in prop::collection::vec((0u64..4 * 60 * 60 * 1000, arb_event()), 0..300)
    ) {
        let clock = FakeClock::new();
        let mut state = State::before_first_run(Config::default());
        for (gap, event) in inputs {
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &event, clock.now());
            prop_assert!(effects.is_empty(), "{event:?} gave {effects:?}");
            prop_assert!(!next.is_started());
            prop_assert_eq!(next.minutes_to_break(clock.now()), None);
            state = next;
        }
    }

    /// Start gives a full sitting period of the chosen length.
    #[test]
    fn start_gives_a_full_sitting_period(minutes in 15u64..=90, wait in 0u64..10_000_000) {
        let clock = FakeClock::new();
        let config = Config { sitting: secs(minutes * 60), ..Config::default() };
        let state = State::before_first_run(config);
        clock.advance(Duration::from_millis(wait));
        let (state, _) = step(&state, &Event::User(UserAction::Start), clock.now());
        prop_assert_eq!(state.minutes_to_break(clock.now()), Some(minutes));
    }
}
