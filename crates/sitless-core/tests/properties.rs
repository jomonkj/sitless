//! Property tests for the engine rules. Case count defaults to 256;
//! set `PROPTEST_CASES` to raise it (the spec's target uses 10000).

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{BUILTIN_EXERCISES, Clock, Config, Effect, Event, FakeClock, State, step};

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
