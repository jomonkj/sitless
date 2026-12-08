//! Property: no break starts while a meeting app, or a full-screen app
//! with the switch on, is in front. Only the user's own **Take a break
//! now** may start one then, so it is left out of the inputs.

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{Clock, Config, Effect, Event, FakeClock, State, UserAction, step};

fn arb_config() -> impl Strategy<Value = Config> {
    (1u64..=40 * 60, 1u64..=10 * 60, any::<bool>()).prop_map(|(sit, brk, wait)| Config {
        sitting: Duration::from_secs(sit),
        short_break: Duration::from_secs(brk),
        wait_fullscreen: wait,
        ..Config::default()
    })
}

fn arb_event() -> impl Strategy<Value = Event> {
    let action = prop_oneof![
        Just(UserAction::DismissWarning),
        Just(UserAction::Snooze),
        Just(UserAction::Skip),
        Just(UserAction::Pause),
        Just(UserAction::Resume),
    ];
    prop_oneof![
        12 => Just(Event::Tick),
        3 => (any::<bool>(), any::<bool>())
            .prop_map(|(meeting, fullscreen)| Event::FrontApp { meeting, fullscreen }),
        2 => (0u64..300).prop_map(|s| Event::IdleFor(Duration::from_secs(s))),
        1 => prop_oneof![
            Just(Event::Sleep),
            Just(Event::Wake),
            Just(Event::Lock),
            Just(Event::Unlock),
        ],
        2 => action.prop_map(Event::User),
        1 => (arb_config()).prop_map(Event::ConfigChanged),
    ]
}

proptest! {
    #[test]
    fn no_break_starts_while_a_meeting_or_full_screen_app_is_in_front(
        config in arb_config(),
        steps in prop::collection::vec((arb_event(), 0u64..120_000), 0..400),
    ) {
        let clock = FakeClock::new();
        let mut state = State::new(config, clock.now());
        let (mut meeting, mut fullscreen, mut wait) = (false, false, config.wait_fullscreen);
        for (event, gap_ms) in steps {
            clock.advance(Duration::from_millis(gap_ms));
            match event {
                Event::FrontApp { meeting: m, fullscreen: f } => {
                    meeting = m;
                    fullscreen = f;
                }
                Event::ConfigChanged(c) => wait = c.wait_fullscreen,
                _ => {}
            }
            let (next, effects) = step(&state, &event, clock.now());
            let held = meeting || (fullscreen && wait);
            if held {
                prop_assert!(
                    !effects.iter().any(|e| matches!(
                        e,
                        Effect::StartBreak { .. } | Effect::ShowWarning { .. }
                    )),
                    "{event:?} started a break or warning while held: {effects:?}"
                );
            }
            state = next;
        }
    }

    #[test]
    fn a_held_break_starts_on_the_first_tick_after_the_app_leaves(
        config in arb_config(),
        extra in 0u64..3600,
    ) {
        let clock = FakeClock::new();
        let state = State::new(config, clock.now());
        let meeting = Event::FrontApp { meeting: true, fullscreen: false };
        let (state, _) = step(&state, &meeting, clock.now());
        clock.advance(config.sitting + Duration::from_secs(extra));
        let (state, effects) = step(&state, &Event::Tick, clock.now());
        prop_assert!(effects.is_empty());
        prop_assert!(state.waiting_for_app(clock.now()));
        let gone = Event::FrontApp { meeting: false, fullscreen: false };
        let (state, _) = step(&state, &gone, clock.now());
        let (_, effects) = step(&state, &Event::Tick, clock.now());
        prop_assert!(
            effects.iter().any(|e| matches!(e, Effect::StartBreak { .. })),
            "{effects:?}"
        );
    }
}
