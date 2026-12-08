//! Property tests for active hours and days. Case count defaults to 256;
//! `PROPTEST_CASES=10000` raises it (spec target #2).

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{
    ActiveHours, Clock, Config, DAY_MINUTES, Effect, Event, FakeClock, LongBreak, Now, State,
    UserAction, Wall, step,
};

fn arb_hours() -> impl Strategy<Value = ActiveHours> {
    (0u32..DAY_MINUTES, 1u32..=DAY_MINUTES, any::<[bool; 7]>()).prop_map(|(a, b, days)| {
        let (start, end) = if a < b { (a, b) } else { (b - 1, a + 1) };
        ActiveHours { start, end, days }
    })
}

fn arb_config() -> impl Strategy<Value = Config> {
    (1u64..=60 * 60, 1u64..=10 * 60, any::<bool>(), arb_hours()).prop_map(
        |(sit, brk, long, active_hours)| Config {
            sitting: Duration::from_secs(sit),
            short_break: Duration::from_secs(brk),
            long_break: long.then_some(LongBreak {
                after: 2,
                duration: Duration::from_secs(brk * 3),
            }),
            active_hours,
            ..Config::default()
        },
    )
}

/// A step: real time passing (ms), an extra wall-clock jump (s; a clock
/// change or a new time zone), and an event.
fn arb_inputs() -> impl Strategy<Value = Vec<(u64, i64, Event)>> {
    let action = prop_oneof![
        Just(UserAction::DismissWarning),
        Just(UserAction::TakeBreakNow),
        Just(UserAction::Snooze),
        Just(UserAction::Skip),
        Just(UserAction::Pause),
        Just(UserAction::Resume),
    ];
    let event = prop_oneof![
        10 => Just(Event::Tick),
        2 => action.prop_map(Event::User),
        1 => (0u64..=600).prop_map(|s| Event::IdleFor(Duration::from_secs(s))),
        1 => Just(Event::Sleep),
        1 => Just(Event::Wake),
        1 => Just(Event::Lock),
        1 => Just(Event::Unlock),
        1 => arb_config().prop_map(Event::ConfigChanged),
    ];
    let gap = prop_oneof![
        6 => 0u64..2000,
        2 => 0u64..2 * 60 * 60 * 1000,
    ];
    let jump = prop_oneof![
        20 => Just(0i64),
        1 => -12 * 3600i64..=12 * 3600,
    ];
    prop::collection::vec((gap, jump, event), 0..600)
}

proptest! {
    #[test]
    fn no_warning_or_break_starts_outside_active_hours_or_on_inactive_days(
        config in arb_config(),
        start in 1_700_000_000i64..1_900_000_000,
        offset in -12 * 3600i32..=14 * 3600,
        inputs in arb_inputs(),
    ) {
        let clock = FakeClock::new();
        let mut wall = Wall::new(start, offset);
        let mut state = State::new(config, clock.now());
        for (gap, jump, event) in inputs {
            clock.advance(Duration::from_millis(gap));
            wall = wall.plus_secs(gap as i64 / 1000 + jump);
            let (next, effects) = step(&state, &event, Now::new(clock.now(), wall));
            // The hours in force at this step: a config change applies at once.
            let hours = match event {
                Event::ConfigChanged(c) => c.active_hours,
                _ => state.config().active_hours,
            };
            let asked = event == Event::User(UserAction::TakeBreakNow);
            for effect in &effects {
                let starts = match effect {
                    Effect::ShowWarning { .. } => true,
                    Effect::StartBreak { .. } => !asked,
                    _ => false,
                };
                if starts {
                    prop_assert!(
                        hours.contains(wall),
                        "{:?} at local minute {} on weekday {} with {:?}",
                        effect, wall.local_minute(), wall.weekday(), hours
                    );
                }
            }
            state = next;
        }
    }
}
