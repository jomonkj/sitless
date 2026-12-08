//! Break controls: the warning before a break, snooze, skip, take a break
//! now, pause for an hour, and the sounds. Driven only through `step`.

use std::time::Duration;

use sitless_core::{
    BreakKind, Clock, Config, Effect, Event, FakeClock, Outcome, Progress, Sound, State,
    UserAction, step,
};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn user(action: UserAction) -> Event {
    Event::User(action)
}

/// A fresh engine with the default schedule and a clock at zero.
fn start() -> (FakeClock, State) {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    (clock, state)
}

/// Advance the clock and send one tick.
fn tick_after(clock: &FakeClock, state: &State, by: Duration) -> (State, Vec<Effect>) {
    clock.advance(by);
    step(state, &Event::Tick, clock.now())
}

#[test]
fn warning_shows_60_seconds_before_the_break() {
    let (clock, state) = start();
    let (state, effects) = tick_after(&clock, &state, secs(29 * MIN - 1));
    assert!(effects.is_empty());
    let (_, effects) = tick_after(&clock, &state, secs(1));
    assert_eq!(
        effects,
        vec![Effect::ShowWarning {
            starts_in: secs(60),
            exercise: 0
        }]
    );
}

#[test]
fn warning_counts_down_in_seconds() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN + 15));
    assert_eq!(state.seconds_to_break(clock.now()), Some(45));
    let (paused, _) = step(&state, &user(UserAction::Pause), clock.now());
    assert_eq!(paused.seconds_to_break(clock.now()), None);
}

#[test]
fn warning_shows_once_per_break() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN));
    let (_, effects) = tick_after(&clock, &state, secs(1));
    assert!(effects.is_empty(), "{effects:?}");
}

#[test]
fn ok_hides_the_warning_and_keeps_the_break_time() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN));
    let (state, effects) = step(&state, &user(UserAction::DismissWarning), clock.now());
    assert_eq!(effects, vec![Effect::HideWarning]);
    let (_, effects) = tick_after(&clock, &state, secs(60));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { .. })),
        "break still starts on time: {effects:?}"
    );
}

#[test]
fn sound_plays_at_break_start_and_end() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN));
    let (state, effects) = tick_after(&clock, &state, secs(MIN));
    assert_eq!(
        effects,
        vec![
            Effect::HideWarning,
            Effect::StartBreak {
                kind: BreakKind::Short,
                duration: secs(2 * MIN),
                exercise: 0,
            },
            Effect::PlaySound(Sound::BreakStart),
        ]
    );
    let (_, effects) = tick_after(&clock, &state, secs(2 * MIN));
    assert_eq!(
        effects,
        vec![
            Effect::EndBreak {
                outcome: Outcome::Taken
            },
            Effect::Persist(Progress {
                next_exercise: 1,
                breaks_since_long_break: 1,
            }),
            Effect::PlaySound(Sound::BreakEnd),
        ]
    );
}

#[test]
fn take_a_break_now_starts_one_at_once() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(5 * MIN));
    let (state, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert_eq!(
        effects,
        vec![
            Effect::StartBreak {
                kind: BreakKind::Short,
                duration: secs(2 * MIN),
                exercise: 0,
            },
            Effect::PlaySound(Sound::BreakStart),
        ]
    );
    assert_eq!(state.break_seconds_left(clock.now()), Some(120));
}

#[test]
fn start_now_on_the_warning_hides_it_and_starts_the_break() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN + 10));
    let (_, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert_eq!(effects.first(), Some(&Effect::HideWarning));
    assert!(effects.contains(&Effect::StartBreak {
        kind: BreakKind::Short,
        duration: secs(2 * MIN),
        exercise: 0,
    }));
}

#[test]
fn take_a_break_now_during_a_break_does_nothing() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    clock.advance(secs(30));
    let (next, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(next.break_seconds_left(clock.now()), Some(90));
}

/// A state 10 s into a short break.
fn on_break(clock: &FakeClock) -> State {
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    clock.advance(secs(10));
    state
}

#[test]
fn snooze_closes_the_break_and_brings_it_back_in_5_minutes() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    assert!(!state.snooze_used());
    let (state, effects) = step(&state, &user(UserAction::Snooze), clock.now());
    assert_eq!(
        effects,
        vec![Effect::EndBreak {
            outcome: Outcome::Snoozed
        }]
    );
    assert_eq!(state.minutes_to_break(clock.now()), Some(5));
    assert!(state.snooze_used());
    let (state, _) = tick_after(&clock, &state, secs(5 * MIN - 1));
    assert_eq!(state.break_seconds_left(clock.now()), None);
    let (state, effects) = tick_after(&clock, &state, secs(1));
    assert!(effects.contains(&Effect::PlaySound(Sound::BreakStart)));
    assert!(
        state.snooze_used(),
        "the snoozed break shows snooze as used"
    );
}

#[test]
fn snooze_works_only_once_per_break() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    let (state, _) = step(&state, &user(UserAction::Snooze), clock.now());
    let (state, _) = tick_after(&clock, &state, secs(5 * MIN));
    let (next, effects) = step(&state, &user(UserAction::Snooze), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(next, state);
}

#[test]
fn the_next_break_can_be_snoozed_again() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    let (state, _) = step(&state, &user(UserAction::Snooze), clock.now());
    let (state, _) = tick_after(&clock, &state, secs(5 * MIN));
    let (state, _) = tick_after(&clock, &state, secs(2 * MIN));
    assert!(!state.snooze_used());
    let (state, _) = tick_after(&clock, &state, secs(30 * MIN));
    let (_, effects) = step(&state, &user(UserAction::Snooze), clock.now());
    assert!(effects.contains(&Effect::EndBreak {
        outcome: Outcome::Snoozed
    }));
}

#[test]
fn snooze_while_sitting_does_nothing() {
    let (clock, state) = start();
    let (next, effects) = step(&state, &user(UserAction::Snooze), clock.now());
    assert!(effects.is_empty());
    assert_eq!(next, state);
}

#[test]
fn first_skip_press_only_arms_the_confirm() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    assert!(!state.skip_armed());
    let (state, effects) = step(&state, &user(UserAction::Skip), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert!(state.skip_armed());
    assert_eq!(state.break_seconds_left(clock.now()), Some(110));
}

#[test]
fn second_skip_press_in_the_same_break_skips_it() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    let (state, _) = step(&state, &user(UserAction::Skip), clock.now());
    clock.advance(secs(3));
    let (state, effects) = step(&state, &user(UserAction::Skip), clock.now());
    assert_eq!(
        effects,
        vec![
            Effect::EndBreak {
                outcome: Outcome::Skipped
            },
            Effect::Persist(Progress {
                next_exercise: 1,
                breaks_since_long_break: 0,
            }),
        ]
    );
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
    assert!(!state.skip_armed());
}

#[test]
fn an_armed_skip_does_not_carry_into_the_next_break() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    let (state, _) = step(&state, &user(UserAction::Skip), clock.now());
    let (state, _) = tick_after(&clock, &state, secs(2 * MIN));
    let (state, _) = tick_after(&clock, &state, secs(30 * MIN));
    assert!(!state.skip_armed());
    let (state, effects) = step(&state, &user(UserAction::Skip), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert!(state.break_seconds_left(clock.now()).is_some());
}

#[test]
fn skip_while_sitting_does_nothing() {
    let (clock, state) = start();
    let (next, effects) = step(&state, &user(UserAction::Skip), clock.now());
    assert!(effects.is_empty());
    assert_eq!(next, state);
}

#[test]
fn pause_stops_reminders_and_ends_on_its_own_after_an_hour() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(10 * MIN));
    let (state, effects) = step(&state, &user(UserAction::Pause), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert!(state.is_paused());
    assert_eq!(state.minutes_to_break(clock.now()), None);
    assert_eq!(state.break_seconds_left(clock.now()), None);

    // Well past the old break time, nothing happens while paused.
    let (state, effects) = tick_after(&clock, &state, secs(60 * MIN - 1));
    assert!(effects.is_empty(), "{effects:?}");
    assert!(state.is_paused());

    let (state, effects) = tick_after(&clock, &state, secs(1));
    assert!(effects.is_empty(), "{effects:?}");
    assert!(!state.is_paused());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn resume_restarts_the_sitting_countdown() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::Pause), clock.now());
    clock.advance(secs(20 * MIN));
    let (state, effects) = step(&state, &user(UserAction::Resume), clock.now());
    assert!(effects.is_empty(), "{effects:?}");
    assert!(!state.is_paused());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn pause_hides_a_visible_warning() {
    let (clock, state) = start();
    let (state, _) = tick_after(&clock, &state, secs(29 * MIN + 30));
    let (_, effects) = step(&state, &user(UserAction::Pause), clock.now());
    assert_eq!(effects, vec![Effect::HideWarning]);
}

#[test]
fn pause_during_a_break_does_nothing() {
    let clock = FakeClock::new();
    let state = on_break(&clock);
    let (next, effects) = step(&state, &user(UserAction::Pause), clock.now());
    assert!(effects.is_empty());
    assert_eq!(next, state);
}

#[test]
fn take_a_break_now_while_paused_ends_the_pause_and_starts_a_break() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::Pause), clock.now());
    clock.advance(secs(MIN));
    let (state, effects) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert!(effects.contains(&Effect::PlaySound(Sound::BreakStart)));
    assert!(!state.is_paused());
    assert_eq!(state.break_seconds_left(clock.now()), Some(120));
}

#[test]
fn snooze_skip_and_resume_do_nothing_when_they_do_not_apply() {
    let (clock, state) = start();
    let (next, effects) = step(&state, &user(UserAction::Resume), clock.now());
    assert!(effects.is_empty());
    assert_eq!(next, state);
    let (paused, _) = step(&state, &user(UserAction::Pause), clock.now());
    for action in [UserAction::Snooze, UserAction::Skip, UserAction::Pause] {
        let (next, effects) = step(&paused, &user(action), clock.now());
        assert!(effects.is_empty(), "{action:?}: {effects:?}");
        assert_eq!(next, paused, "{action:?}");
    }
}

#[test]
fn warning_can_be_turned_off() {
    let clock = FakeClock::new();
    let config = Config {
        warning: None,
        ..Config::default()
    };
    let state = State::new(config, clock.now());
    let (_, effects) = tick_after(&clock, &state, secs(29 * MIN + 30));
    assert!(effects.is_empty(), "{effects:?}");
}

#[test]
fn warning_names_the_exercise_of_the_coming_break() {
    let (clock, state) = start();
    // First break runs to the end, so the second uses exercise 1.
    let (state, _) = tick_after(&clock, &state, secs(30 * MIN));
    let (state, _) = tick_after(&clock, &state, secs(2 * MIN));
    assert_eq!(state.next_exercise(), 1);
    let (_, effects) = tick_after(&clock, &state, secs(29 * MIN));
    assert_eq!(
        effects,
        vec![Effect::ShowWarning {
            starts_in: secs(60),
            exercise: 1
        }]
    );
}

#[test]
fn a_snoozed_break_keeps_its_exercise_and_a_skipped_one_moves_on() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    assert_eq!(state.current_exercise(), Some(0));
    let (state, _) = step(&state, &user(UserAction::Snooze), clock.now());
    assert_eq!(state.current_exercise(), None);
    assert_eq!(state.next_exercise(), 0);
    let (state, _) = tick_after(&clock, &state, secs(5 * MIN));
    assert_eq!(state.current_exercise(), Some(0));
    let (state, _) = step(&state, &user(UserAction::Skip), clock.now());
    let (state, _) = step(&state, &user(UserAction::Skip), clock.now());
    assert_eq!(state.next_exercise(), 1);
}

#[test]
fn sleep_or_lock_hides_the_warning() {
    for away in [Event::Sleep, Event::Lock] {
        let (clock, state) = start();
        let (state, _) = tick_after(&clock, &state, secs(29 * MIN + 10));
        let (_, effects) = step(&state, &away, clock.now());
        assert_eq!(effects, vec![Effect::HideWarning], "{away:?}");
    }
}

#[test]
fn an_idle_reset_hides_the_warning_and_frees_the_snooze() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    let (state, _) = step(&state, &user(UserAction::Snooze), clock.now());
    assert!(state.snooze_used());
    let (state, effects) = tick_after(&clock, &state, secs(4 * MIN + 10));
    assert!(
        matches!(effects[..], [Effect::ShowWarning { .. }]),
        "{effects:?}"
    );
    let (state, effects) = step(&state, &Event::IdleFor(secs(2 * MIN)), clock.now());
    assert_eq!(effects, vec![Effect::HideWarning]);
    assert!(!state.snooze_used());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn a_pause_is_not_ended_by_sleep_wake_lock_or_idle() {
    let (clock, state) = start();
    let (mut state, _) = step(&state, &user(UserAction::Pause), clock.now());
    for event in [
        Event::Sleep,
        Event::Wake,
        Event::Lock,
        Event::Unlock,
        Event::IdleFor(secs(10 * MIN)),
    ] {
        let (next, effects) = step(&state, &event, clock.now());
        assert!(effects.is_empty(), "{event:?}: {effects:?}");
        assert!(next.is_paused(), "{event:?} ended the pause");
        state = next;
    }
    let (state, _) = tick_after(&clock, &state, secs(60 * MIN));
    assert!(!state.is_paused());
}

#[test]
fn leaving_during_a_break_counts_it_as_taken_and_moves_the_exercise_on() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    let (state, effects) = step(&state, &Event::Lock, clock.now());
    assert_eq!(
        effects,
        vec![
            Effect::EndBreak {
                outcome: Outcome::Taken
            },
            Effect::Persist(Progress {
                next_exercise: 1,
                breaks_since_long_break: 1,
            }),
        ]
    );
    assert_eq!(state.breaks_since_long_break(), 1);
    assert_eq!(state.next_exercise(), 1);
}

#[test]
fn a_skipped_break_is_not_counted_as_taken() {
    let (clock, state) = start();
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    let (state, _) = step(&state, &user(UserAction::Skip), clock.now());
    let (state, _) = step(&state, &user(UserAction::Skip), clock.now());
    assert_eq!(state.breaks_since_long_break(), 0);
}
