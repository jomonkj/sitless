//! Property tests for idle, sleep, lock and wall time. Case count defaults
//! to 256; `PROPTEST_CASES=10000` raises it (spec target #2).

use std::time::Duration;

use proptest::prelude::*;
use sitless_core::{Config, Effect, Event, Mono, Now, Outcome, State, Wall, step};

fn arb_config() -> impl Strategy<Value = Config> {
    (1u64..=120 * 60, 1u64..=30 * 60, 1u64..=30 * 60).prop_map(|(sit, brk, idle)| Config {
        sitting: Duration::from_secs(sit),
        short_break: Duration::from_secs(brk),
        idle_limit: Duration::from_secs(idle),
        ..Config::default()
    })
}

fn arb_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        12 => Just(Event::Tick),
        // Idle in seconds, scaled against the limit in the test.
        3 => (0u64..=3600).prop_map(|s| Event::IdleFor(Duration::from_secs(s))),
        1 => Just(Event::Sleep),
        1 => Just(Event::Wake),
        1 => Just(Event::Lock),
        1 => Just(Event::Unlock),
    ]
}

/// How the wall clock moves before one step, on top of real time passing.
#[derive(Clone, Copy, Debug)]
enum WallMove {
    Steady,
    /// Manual change or NTP correction, either direction, up to 3 days.
    Jump(i64),
    /// DST or a time-zone change: a new UTC offset.
    Offset(i32),
}

fn arb_wall_move() -> impl Strategy<Value = WallMove> {
    prop_oneof![
        16 => Just(WallMove::Steady),
        1 => (-3 * 86_400i64..=3 * 86_400).prop_map(WallMove::Jump),
        1 => prop_oneof![
            Just(3600i32),
            Just(-3600),
            (-12 * 3600i32..=14 * 3600),
        ]
        .prop_map(WallMove::Offset),
    ]
}

/// One step: an event, the real time before it (ms), and a wall move.
fn arb_steps() -> impl Strategy<Value = Vec<(Event, u64, WallMove)>> {
    prop::collection::vec(
        (
            arb_event(),
            prop_oneof![
                8 => 900u64..1100,
                1 => Just(0u64),
                1 => 0u64..4 * 60 * 60 * 1000,
            ],
            arb_wall_move(),
        ),
        0..400,
    )
}

/// Any start time from 1970 to 2100, any offset.
fn arb_wall() -> impl Strategy<Value = Wall> {
    (0i64..4_102_444_800, -12 * 3600i32..=14 * 3600).prop_map(|(t, o)| Wall::new(t, o))
}

fn apply(wall: Wall, gap_ms: u64, mv: WallMove) -> Wall {
    let wall = wall.plus_secs((gap_ms / 1000) as i64);
    match mv {
        WallMove::Steady => wall,
        WallMove::Jump(s) => wall.plus_secs(s),
        WallMove::Offset(o) => Wall::new(wall.unix_secs(), o),
    }
}

fn mono_ms(ms: u64) -> Mono {
    Mono::from_duration(Duration::from_millis(ms))
}

proptest! {
    #[test]
    fn idle_at_or_over_the_limit_resets_the_countdown(
        config in arb_config(),
        steps in arb_steps(),
    ) {
        let mut t = 0u64;
        let mut state = State::new(config, mono_ms(0));
        let full = config.sitting.as_secs().div_ceil(60);
        for (event, gap, _) in steps {
            t += gap;
            let now = mono_ms(t);
            let was_sitting = state.minutes_to_break(now).is_some() && !state.is_stopped();
            let (next, effects) = step(&state, &event, now);
            if let Event::IdleFor(idle) = event
                && idle >= config.idle_limit
                && was_sitting
            {
                // Only the warning, if it was up, goes away; no break is recorded.
                prop_assert!(
                    effects.iter().all(|e| *e == Effect::HideWarning),
                    "idle reset emitted {effects:?}"
                );
                prop_assert_eq!(next.minutes_to_break(now), Some(full));
                prop_assert_eq!(next.breaks_since_long_break(), state.breaks_since_long_break());
            }
            state = next;
        }
    }

    /// Sleep and lock stop the countdown until both are undone, and a break
    /// never starts sooner than the full sitting time after the countdown
    /// last (re)started: start, end of a break, idle reset, wake or unlock.
    #[test]
    fn sleep_and_lock_never_start_a_break_early(
        config in arb_config(),
        steps in arb_steps(),
    ) {
        let mut t = 0u64;
        let mut state = State::new(config, mono_ms(0));
        let (mut asleep, mut locked) = (false, false);
        let mut on_break = false;
        let mut started = mono_ms(0);
        for (event, gap, _) in steps {
            t += gap;
            let now = mono_ms(t);
            let (next, effects) = step(&state, &event, now);
            let was_away = asleep || locked;
            match event {
                Event::Sleep => asleep = true,
                Event::Wake => asleep = false,
                Event::Lock => locked = true,
                Event::Unlock => locked = false,
                Event::IdleFor(idle) if idle >= config.idle_limit && !on_break && !was_away => {
                    started = now;
                }
                _ => {}
            }
            let away = asleep || locked;
            if was_away && !away {
                started = now;
            }
            for effect in &effects {
                match effect {
                    Effect::StartBreak { .. } => {
                        prop_assert!(!away, "break started while asleep or locked");
                        let sat = now.saturating_since(started);
                        prop_assert!(sat >= config.sitting, "break after {sat:?} of {:?}", config.sitting);
                        on_break = true;
                    }
                    Effect::EndBreak { .. } => {
                        on_break = false;
                        started = now;
                    }
                    _ => {}
                }
            }
            if matches!(event, Event::Wake | Event::Unlock) && !away && !on_break {
                started = now;
            }
            prop_assert_eq!(next.is_stopped(), away);
            prop_assert_eq!(next.break_seconds_left(now).is_some(), on_break);
            state = next;
        }
    }

    /// Wall-clock jumps, DST and time-zone changes do not change when any
    /// break starts or ends: the same steps with a steady wall clock give
    /// the same effects and the same countdown.
    #[test]
    fn wall_clock_changes_never_move_a_break(
        config in arb_config(),
        start in arb_wall(),
        steps in arb_steps(),
    ) {
        let mut t = 0u64;
        let mut steady = State::new(config, mono_ms(0));
        let mut jumpy = steady;
        let (mut wall_a, mut wall_b) = (start, start);
        for (event, gap, mv) in steps {
            t += gap;
            wall_a = apply(wall_a, gap, WallMove::Steady);
            wall_b = apply(wall_b, gap, mv);
            let (a, ea) = step(&steady, &event, Now::new(mono_ms(t), wall_a));
            let (b, eb) = step(&jumpy, &event, Now::new(mono_ms(t), wall_b));
            // The pain check-in follows the local day by design; every
            // other effect must not move.
            let not_pain = |e: &Vec<Effect>| -> Vec<Effect> {
                e.iter().copied().filter(|e| *e != Effect::AskPain).collect()
            };
            prop_assert_eq!(not_pain(&ea), not_pain(&eb));
            prop_assert_eq!(a.minutes_to_break(mono_ms(t)), b.minutes_to_break(mono_ms(t)));
            prop_assert_eq!(a.break_seconds_left(mono_ms(t)), b.break_seconds_left(mono_ms(t)));
            (steady, jumpy) = (a, b);
        }
    }

    /// Whenever the local date changes (midnight, a jump, DST, a new time
    /// zone), the daily check-in is due again: it is asked once, after the
    /// first taken break of each local day, and never carried over.
    #[test]
    fn the_daily_reset_is_never_skipped(
        config in arb_config(),
        start in arb_wall(),
        steps in arb_steps(),
    ) {
        let mut t = 0u64;
        let mut wall = start;
        let mut state = State::new(config, mono_ms(0));
        let mut asked_on = None;
        for (event, gap, mv) in steps {
            t += gap;
            wall = apply(wall, gap, mv);
            let local_day = (wall.unix_secs() + i64::from(wall.utc_offset_secs())).div_euclid(86_400);
            let (next, effects) = step(&state, &event, Now::new(mono_ms(t), wall));
            let taken = effects
                .iter()
                .any(|e| matches!(e, Effect::EndBreak { outcome: Outcome::Taken }));
            let asks = effects.iter().filter(|e| **e == Effect::AskPain).count();
            let due = taken && asked_on != Some(local_day);
            prop_assert_eq!(asks, usize::from(due));
            if due {
                asked_on = Some(local_day);
            }
            state = next;
        }
    }
}
