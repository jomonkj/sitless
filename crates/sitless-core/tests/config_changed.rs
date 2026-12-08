//! `ConfigChanged`: new settings take effect without a restart.

use std::time::Duration;

use sitless_core::{Clock, Config, Effect, Event, FakeClock, State, step};

const MIN: u64 = 60;

fn config(sit_min: u64, break_min: u64) -> Config {
    Config {
        sitting: Duration::from_secs(sit_min * MIN),
        short_break: Duration::from_secs(break_min * MIN),
        idle_limit: Duration::from_secs(2 * MIN),
        ..Config::default()
    }
}

#[test]
fn a_longer_sitting_time_hides_a_warning_already_shown() {
    let clock = FakeClock::new();
    let state = State::new(config(30, 2), clock.now());
    clock.advance(Duration::from_secs(29 * MIN + 30));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(matches!(effects.as_slice(), [Effect::ShowWarning { .. }]));
    let (state, effects) = step(&state, &Event::ConfigChanged(config(45, 2)), clock.now());
    assert_eq!(effects, vec![Effect::HideWarning]);
    // The warning comes back a minute before the new break time.
    clock.advance(Duration::from_secs(14 * MIN + 30));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert!(matches!(effects.as_slice(), [Effect::ShowWarning { .. }]));
}

#[test]
fn a_change_that_keeps_the_break_close_keeps_the_warning() {
    let clock = FakeClock::new();
    let state = State::new(config(30, 2), clock.now());
    clock.advance(Duration::from_secs(29 * MIN + 30));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    let (state, effects) = step(&state, &Event::ConfigChanged(config(30, 5)), clock.now());
    assert!(effects.is_empty());
    clock.advance(Duration::from_secs(10));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.is_empty(), "no second warning: {effects:?}");
}

#[test]
fn a_longer_sitting_time_counts_from_when_sitting_started() {
    let clock = FakeClock::new();
    let state = State::new(config(30, 2), clock.now());
    clock.advance(Duration::from_secs(10 * MIN));
    let (state, effects) = step(&state, &Event::ConfigChanged(config(45, 2)), clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(35));
}

#[test]
fn a_sitting_time_already_used_up_starts_the_break_on_the_next_tick() {
    let clock = FakeClock::new();
    let state = State::new(config(30, 2), clock.now());
    clock.advance(Duration::from_secs(20 * MIN));
    let (state, effects) = step(&state, &Event::ConfigChanged(config(15, 3)), clock.now());
    assert!(effects.is_empty());
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.iter().any(|e| matches!(
        e,
        Effect::StartBreak { duration, .. } if *duration == Duration::from_secs(3 * MIN)
    )));
    assert_eq!(state.break_seconds_left(clock.now()), Some(3 * MIN));
}

#[test]
fn a_break_in_progress_keeps_its_length_and_the_next_sitting_uses_the_new_time() {
    let clock = FakeClock::new();
    let state = State::new(config(30, 2), clock.now());
    clock.advance(Duration::from_secs(30 * MIN));
    let (state, _) = step(&state, &Event::Tick, clock.now());
    let (state, effects) = step(&state, &Event::ConfigChanged(config(50, 9)), clock.now());
    assert!(effects.is_empty());
    assert_eq!(state.break_seconds_left(clock.now()), Some(2 * MIN));
    clock.advance(Duration::from_secs(2 * MIN));
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    assert!(effects.iter().any(|e| matches!(e, Effect::EndBreak { .. })));
    assert_eq!(state.minutes_to_break(clock.now()), Some(50));
}

#[test]
fn a_new_idle_time_decides_what_counts_as_a_break() {
    let clock = FakeClock::new();
    let state = State::new(config(30, 2), clock.now());
    let longer_idle = Config {
        idle_limit: Duration::from_secs(5 * MIN),
        ..config(30, 2)
    };
    let (state, _) = step(&state, &Event::ConfigChanged(longer_idle), clock.now());
    clock.advance(Duration::from_secs(10 * MIN));
    let (state, _) = step(
        &state,
        &Event::IdleFor(Duration::from_secs(3 * MIN)),
        clock.now(),
    );
    assert_eq!(state.minutes_to_break(clock.now()), Some(20));
    let (state, _) = step(
        &state,
        &Event::IdleFor(Duration::from_secs(5 * MIN)),
        clock.now(),
    );
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

mod properties {
    use super::*;
    use proptest::prelude::*;

    fn arb_config() -> impl Strategy<Value = Config> {
        (3u64..=18, 1u64..=10).prop_map(|(sit, brk)| config(sit * 5, brk))
    }

    #[derive(Clone, Debug)]
    enum Step {
        Wait(u64),
        Change(Config),
    }

    fn arb_steps() -> impl Strategy<Value = Vec<Step>> {
        prop::collection::vec(
            prop_oneof![
                8 => (0u64..20 * MIN).prop_map(Step::Wait),
                1 => arb_config().prop_map(Step::Change),
            ],
            0..200,
        )
    }

    proptest! {
        /// Settings changes never leave a 0-minute countdown after a tick,
        /// and a break never runs longer than the break time it started with.
        #[test]
        fn config_changes_keep_the_schedule_sane(start in arb_config(), steps in arb_steps()) {
            let clock = FakeClock::new();
            let mut state = State::new(start, clock.now());
            let mut break_len = None;
            for s in steps {
                let event = match s {
                    Step::Wait(secs) => {
                        clock.advance(Duration::from_secs(secs));
                        Event::Tick
                    }
                    Step::Change(c) => Event::ConfigChanged(c),
                };
                let (next, effects) = step(&state, &event, clock.now());
                state = next;
                for e in effects {
                    match e {
                        Effect::StartBreak { duration, .. } => break_len = Some(duration.as_secs()),
                        Effect::EndBreak { .. } => break_len = None,
                        _ => {}
                    }
                }
                if event == Event::Tick && let Some(m) = state.minutes_to_break(clock.now()) {
                    prop_assert!(m >= 1);
                }
                if let Some(left) = state.break_seconds_left(clock.now()) {
                    prop_assert!(left <= break_len.expect("a break started"));
                }
            }
        }
    }
}
