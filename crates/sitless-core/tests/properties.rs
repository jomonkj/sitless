//! Property tests for the engine rules. Case count defaults to 256;
//! set `PROPTEST_CASES` to raise it (the spec's target uses 10000).

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{
    BUILTIN_EXERCISES, Clock, Config, Effect, Event, FakeClock, Outcome, Rotation, State, UserAction,
    step,
};

fn arb_config() -> impl Strategy<Value = Config> {
    (1u64..=120 * 60, 1u64..=30 * 60).prop_map(|(sit, brk)| Config {
        sitting: Duration::from_secs(sit),
        short_break: Duration::from_secs(brk),
        ..Config::default()
    })
}

/// Gaps between ticks in milliseconds: mostly about a second, sometimes
/// zero, sometimes long (a stalled or late timer).
fn arb_gaps() -> impl Strategy<Value = Vec<u64>> {
    prop::collection::vec(
        prop_oneof![
            8 => 900u64..1100,
            1 => Just(0u64),
            1 => 0u64..4 * 60 * 60 * 1000,
        ],
        0..500,
    )
}

/// A run of inputs: a gap in milliseconds, then either a tick or a user
/// action, in any order the user might press things.
fn arb_inputs() -> impl Strategy<Value = Vec<(u64, Event)>> {
    let action = prop_oneof![
        Just(UserAction::DismissWarning),
        Just(UserAction::TakeBreakNow),
        Just(UserAction::Snooze),
        Just(UserAction::Skip),
        Just(UserAction::Pause),
        Just(UserAction::Resume),
    ];
    let event = prop_oneof![
        4 => Just(Event::Tick),
        3 => action.prop_map(Event::User),
    ];
    let gap = prop_oneof![
        6 => 0u64..2000,
        1 => 0u64..2 * 60 * 60 * 1000,
    ];
    prop::collection::vec((gap, event), 0..400)
}

proptest! {
    #[test]
    fn remaining_sitting_time_never_below_zero(config in arb_config(), gaps in arb_gaps()) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let full = config.sitting.as_secs().div_ceil(60);
        for gap in gaps {
            clock.advance(Duration::from_millis(gap));
            state = step(&state, &Event::Tick, clock.now()).0;
            // After a tick, a sitting countdown that reached zero has turned
            // into a break, so the tray never shows 0 or less.
            if let Some(m) = state.minutes_to_break(clock.now()) {
                prop_assert!(m >= 1, "tray shows {m} min");
                prop_assert!(m <= full, "tray shows {m} min, more than the {full} min sitting time");
            }
        }
    }

    #[test]
    fn at_most_one_break_active(config in arb_config(), gaps in arb_gaps()) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut active = 0i32;
        for gap in gaps {
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &Event::Tick, clock.now());
            for effect in &effects {
                match effect {
                    Effect::StartBreak { .. } => active += 1,
                    Effect::EndBreak { .. } => active -= 1,
                    _ => {}
                }
                prop_assert!((0..=1).contains(&active), "{active} breaks active");
            }
            prop_assert_eq!(next.break_seconds_left(clock.now()).is_some(), active == 1);
            prop_assert_eq!(next.minutes_to_break(clock.now()).is_some(), active == 0);
            state = next;
        }
    }

    #[test]
    fn breaks_use_the_exercises_in_turn(config in arb_config(), gaps in arb_gaps()) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut started = 0usize;
        for gap in gaps {
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &Event::Tick, clock.now());
            for effect in &effects {
                if let Effect::StartBreak { exercise, .. } = *effect {
                    prop_assert_eq!(exercise, started % BUILTIN_EXERCISES.len());
                    prop_assert_eq!(next.current_exercise(), Some(exercise));
                    started += 1;
                }
            }
            state = next;
        }
    }
}

/// A list of 1 to 64 exercises with at least one on.
fn arb_rotation() -> impl Strategy<Value = Rotation> {
    prop::collection::vec(any::<bool>(), 1..=Rotation::MAX).prop_filter_map(
        "at least one exercise on",
        |on| Rotation::new(&on),
    )
}

proptest! {
    #[test]
    fn breaks_and_warnings_only_use_exercises_that_are_on(
        first in arb_rotation(),
        inputs in arb_inputs(),
        changes in prop::collection::vec((0usize..400, arb_rotation()), 0..6),
    ) {
        let config = Config {
            sitting: Duration::from_secs(60),
            short_break: Duration::from_secs(20),
            exercises: first,
            ..Config::default()
        };
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut current = config;
        // Breaks taken in a row with no settings change in between.
        let mut run: Vec<usize> = Vec::new();
        for (i, (gap, event)) in inputs.into_iter().enumerate() {
            for (at, rotation) in &changes {
                if *at == i {
                    current = Config { exercises: *rotation, ..current };
                    state = step(&state, &Event::ConfigChanged(current), clock.now()).0;
                    run.clear();
                }
            }
            prop_assert!(current.exercises.is_on(state.next_exercise()));
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &event, clock.now());
            for effect in &effects {
                match *effect {
                    Effect::StartBreak { exercise, .. } => {
                        prop_assert!(current.exercises.is_on(exercise), "exercise {} is off", exercise);
                        // Between changes, a new break uses the next exercise on.
                        if let Some(&last) = run.last()
                            && last != exercise
                        {
                            prop_assert_eq!(exercise, current.exercises.next_after(last));
                        }
                        run.push(exercise);
                    }
                    Effect::ShowWarning { exercise, .. } => {
                        prop_assert!(current.exercises.is_on(exercise), "exercise {} is off", exercise);
                    }
                    _ => {}
                }
            }
            state = next;
        }
    }

    #[test]
    fn snooze_succeeds_at_most_once_per_break(config in arb_config(), inputs in arb_inputs()) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut snoozes = 0;
        for (gap, event) in inputs {
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &event, clock.now());
            for effect in &effects {
                match effect {
                    Effect::EndBreak { outcome: Outcome::Snoozed } => {
                        prop_assert_eq!(event, Event::User(UserAction::Snooze));
                        snoozes += 1;
                        prop_assert!(snoozes <= 1, "break snoozed {} times", snoozes);
                    }
                    // Taken or skipped: the next break is a new one.
                    Effect::EndBreak { .. } => snoozes = 0,
                    _ => {}
                }
            }
            // A pause gives up the coming break.
            if next.is_paused() {
                snoozes = 0;
            }
            prop_assert_eq!(next.snooze_used(), snoozes == 1);
            state = next;
        }
    }

    #[test]
    fn a_skip_needs_two_presses_in_the_same_break(config in arb_config(), inputs in arb_inputs()) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut presses = 0;
        for (gap, event) in inputs {
            clock.advance(Duration::from_millis(gap));
            let on_break = state.break_seconds_left(clock.now()).is_some();
            if on_break && event == Event::User(UserAction::Skip) {
                presses += 1;
            }
            let (next, effects) = step(&state, &event, clock.now());
            for effect in &effects {
                match effect {
                    Effect::EndBreak { outcome: Outcome::Skipped } => {
                        prop_assert_eq!(presses, 2, "skipped after {} presses", presses);
                        presses = 0;
                    }
                    Effect::EndBreak { .. } | Effect::StartBreak { .. } => presses = 0,
                    _ => {}
                }
            }
            prop_assert_eq!(next.skip_armed(), presses == 1);
            state = next;
        }
    }

    #[test]
    fn at_most_one_break_active_whatever_the_user_presses(
        config in arb_config(),
        inputs in arb_inputs(),
    ) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut active = 0i32;
        for (gap, event) in inputs {
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &event, clock.now());
            for effect in &effects {
                match effect {
                    Effect::StartBreak { .. } => active += 1,
                    Effect::EndBreak { .. } => active -= 1,
                    _ => {}
                }
                prop_assert!((0..=1).contains(&active), "{active} breaks active");
            }
            prop_assert_eq!(next.break_seconds_left(clock.now()).is_some(), active == 1);
            state = next;
        }
    }
}
