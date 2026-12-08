//! Property tests for long breaks. Case count defaults to 256;
//! `PROPTEST_CASES=10000` raises it (spec target #2).

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{
    BreakKind, Clock, Config, Effect, Event, FakeClock, LongBreak, Outcome, State, UserAction,
    step,
};

fn arb_config() -> impl Strategy<Value = Config> {
    (1u64..=60 * 60, 1u64..=10 * 60, 1u64..=20 * 60, 1u32..=8).prop_map(
        |(sit, brk, long, after)| Config {
            sitting: Duration::from_secs(sit),
            short_break: Duration::from_secs(brk),
            long_break: Some(LongBreak {
                after,
                duration: Duration::from_secs(long),
            }),
            ..Config::default()
        },
    )
}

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
        8 => Just(Event::Tick),
        3 => action.prop_map(Event::User),
        1 => (0u64..=600).prop_map(|s| Event::IdleFor(Duration::from_secs(s))),
        1 => Just(Event::Sleep),
        1 => Just(Event::Wake),
        1 => Just(Event::Lock),
        1 => Just(Event::Unlock),
    ];
    let gap = prop_oneof![
        6 => 0u64..2000,
        2 => 0u64..30 * 60 * 1000,
    ];
    prop::collection::vec((gap, event), 0..600)
}

proptest! {
    /// Model: count short breaks that ran to the end (taken); a long break
    /// starts exactly when that count reaches N, and a taken long break
    /// starts the count again.
    #[test]
    fn a_long_break_follows_exactly_every_n_completed_short_breaks(
        config in arb_config(),
        inputs in arb_inputs(),
    ) {
        let after = config.long_break.unwrap().after;
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let mut completed_short = 0u32;
        let mut running: Option<BreakKind> = None;
        for (gap, event) in inputs {
            clock.advance(Duration::from_millis(gap));
            let (next, effects) = step(&state, &event, clock.now());
            for effect in effects {
                match effect {
                    Effect::StartBreak { kind, duration, .. } => {
                        let want = if completed_short >= after { BreakKind::Long } else { BreakKind::Short };
                        prop_assert_eq!(kind, want, "after {} completed short breaks (N = {})", completed_short, after);
                        let want_len = match kind {
                            BreakKind::Long => config.long_break.unwrap().duration,
                            BreakKind::Short => config.short_break,
                        };
                        prop_assert_eq!(duration, want_len);
                        running = Some(kind);
                    }
                    Effect::EndBreak { outcome } => {
                        let kind = running.take().expect("a break was running");
                        if outcome == Outcome::Taken {
                            match kind {
                                BreakKind::Long => completed_short = 0,
                                BreakKind::Short => completed_short += 1,
                            }
                        }
                    }
                    _ => {}
                }
            }
            state = next;
        }
    }
}
