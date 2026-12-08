//! Long breaks: after N completed short breaks the next break is a long one.

use std::time::Duration;

use sitless_core::{
    BreakKind, Clock, Config, Effect, Event, FakeClock, LongBreak, State, UserAction, step,
};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn config(after: u32) -> Config {
    Config {
        long_break: Some(LongBreak {
            after,
            duration: secs(10 * MIN),
        }),
        ..Config::default()
    }
}

/// Sit until the break starts; return the kind and length it started with.
fn sit_until_break(clock: &FakeClock, state: State) -> (State, BreakKind, Duration) {
    clock.advance(state.config().sitting);
    let (state, effects) = step(&state, &Event::Tick, clock.now());
    let (kind, duration) = effects
        .iter()
        .find_map(|e| match e {
            Effect::StartBreak { kind, duration, .. } => Some((*kind, *duration)),
            _ => None,
        })
        .expect("a break starts");
    (state, kind, duration)
}

fn finish_break(clock: &FakeClock, state: State, length: Duration) -> State {
    clock.advance(length);
    step(&state, &Event::Tick, clock.now()).0
}

#[test]
fn a_long_walking_break_follows_four_taken_short_breaks() {
    let clock = FakeClock::new();
    let mut state = State::new(config(4), clock.now());
    let mut kinds = Vec::new();
    for _ in 0..10 {
        let (s, kind, duration) = sit_until_break(&clock, state);
        kinds.push((kind, duration));
        state = finish_break(&clock, s, duration);
    }
    let short = (BreakKind::Short, secs(2 * MIN));
    let long = (BreakKind::Long, secs(10 * MIN));
    assert_eq!(
        kinds,
        vec![
            short, short, short, short, long, short, short, short, short, long
        ]
    );
}

#[test]
fn skipped_short_breaks_do_not_count() {
    let clock = FakeClock::new();
    let mut state = State::new(config(2), clock.now());
    for _ in 0..3 {
        let (s, kind, _) = sit_until_break(&clock, state);
        assert_eq!(kind, BreakKind::Short);
        let s = step(&s, &Event::User(UserAction::Skip), clock.now()).0;
        state = step(&s, &Event::User(UserAction::Skip), clock.now()).0;
    }
    assert_eq!(state.breaks_until_long(), Some(2));
}

#[test]
fn a_skipped_long_break_comes_back_as_the_next_break() {
    let clock = FakeClock::new();
    let mut state = State::new(config(2), clock.now());
    for _ in 0..2 {
        let (s, _, d) = sit_until_break(&clock, state);
        state = finish_break(&clock, s, d);
    }
    let (s, kind, _) = sit_until_break(&clock, state);
    assert_eq!(kind, BreakKind::Long);
    let s = step(&s, &Event::User(UserAction::Skip), clock.now()).0;
    let s = step(&s, &Event::User(UserAction::Skip), clock.now()).0;
    let (_, kind, _) = sit_until_break(&clock, s);
    assert_eq!(kind, BreakKind::Long);
}

#[test]
fn breaks_until_long_counts_down_and_is_none_when_off() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    assert_eq!(state.breaks_until_long(), None);

    let mut state = State::new(config(3), clock.now());
    assert_eq!(state.breaks_until_long(), Some(3));
    for left in [2, 1, 0] {
        let (s, _, d) = sit_until_break(&clock, state);
        state = finish_break(&clock, s, d);
        assert_eq!(state.breaks_until_long(), Some(left));
    }
    let (s, kind, _) = sit_until_break(&clock, state);
    assert_eq!(kind, BreakKind::Long);
    assert_eq!(s.current_break_kind(), Some(BreakKind::Long));
    assert_eq!(
        s.breaks_until_long(),
        Some(3),
        "during the long break, the next one is 3 breaks away"
    );
}

#[test]
fn the_warning_and_next_break_kind_say_a_long_break_is_next() {
    let clock = FakeClock::new();
    let mut state = State::new(config(1), clock.now());
    assert_eq!(state.next_break_kind(), BreakKind::Short);
    let (s, _, d) = sit_until_break(&clock, state);
    state = finish_break(&clock, s, d);
    assert_eq!(state.next_break_kind(), BreakKind::Long);
}

#[test]
fn a_long_break_does_not_use_up_the_next_exercise() {
    let clock = FakeClock::new();
    let mut state = State::new(config(1), clock.now());
    let (s, _, d) = sit_until_break(&clock, state);
    state = finish_break(&clock, s, d);
    let before = state.next_exercise();
    let (s, kind, d) = sit_until_break(&clock, state);
    assert_eq!(kind, BreakKind::Long);
    state = finish_break(&clock, s, d);
    assert_eq!(state.next_exercise(), before);
}

#[test]
fn a_snoozed_long_break_comes_back_long() {
    let clock = FakeClock::new();
    let mut state = State::new(config(1), clock.now());
    let (s, _, d) = sit_until_break(&clock, state);
    state = finish_break(&clock, s, d);
    let (s, kind, _) = sit_until_break(&clock, state);
    assert_eq!(kind, BreakKind::Long);
    let s = step(&s, &Event::User(UserAction::Snooze), clock.now()).0;
    clock.advance(s.config().snooze);
    let (_, effects) = step(&s, &Event::Tick, clock.now());
    assert!(effects.contains(&Effect::StartBreak {
        kind: BreakKind::Long,
        duration: secs(10 * MIN),
        exercise: 1,
    }));
}

#[test]
fn a_long_break_shows_the_walking_break_and_a_short_one_its_exercise() {
    use sitless_core::{BUILTIN_EXERCISES, exercise_for};
    assert_eq!(exercise_for(BreakKind::Long, 3).name, "Walking break");
    assert_eq!(exercise_for(BreakKind::Short, 3), &BUILTIN_EXERCISES[3]);
    assert_eq!(exercise_for(BreakKind::Short, 99), &BUILTIN_EXERCISES[0]);
}

#[test]
fn turning_long_breaks_off_keeps_every_break_short() {
    let clock = FakeClock::new();
    let mut state = State::new(config(1), clock.now());
    let (s, _, d) = sit_until_break(&clock, state);
    state = finish_break(&clock, s, d);
    let state = step(
        &state,
        &Event::ConfigChanged(Config::default()),
        clock.now(),
    )
    .0;
    let (_, kind, _) = sit_until_break(&clock, state);
    assert_eq!(kind, BreakKind::Short);
}
