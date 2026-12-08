//! What the engine tells the shell to keep: the daily pain check-in
//! (`AskPain`), the progress to save (`Persist`), and whether time counts
//! as sitting. Driven only through `step` and the state's getters.

use std::time::Duration;

use sitless_core::{
    Clock, Config, Effect, Event, FakeClock, LongBreak, Now, Outcome, Progress, State, UserAction,
    Wall, step,
};

const MIN: u64 = 60;
/// 2026-03-28 09:00:00 UTC, a Saturday.
const SAT_0900_UTC: i64 = 1_774_688_400;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn user(action: UserAction) -> Event {
    Event::User(action)
}

/// A clock, a wall time that moves with it, and a started engine.
struct Run {
    clock: FakeClock,
    wall: Wall,
    state: State,
}

impl Run {
    fn new(config: Config) -> Self {
        let clock = FakeClock::new();
        let state = State::new(config, clock.now());
        Self {
            clock,
            wall: Wall::new(SAT_0900_UTC, 0),
            state,
        }
    }

    fn now(&self) -> Now {
        Now::new(self.clock.now(), self.wall)
    }

    fn send(&mut self, event: Event) -> Vec<Effect> {
        let (state, effects) = step(&self.state, &event, self.now());
        self.state = state;
        effects
    }

    fn wait(&mut self, by: Duration) -> Vec<Effect> {
        self.clock.advance(by);
        self.wall = self.wall.plus_secs(by.as_secs() as i64);
        self.send(Event::Tick)
    }

    /// Take a break now and let it run out.
    fn take_a_break(&mut self) -> Vec<Effect> {
        self.send(user(UserAction::TakeBreakNow));
        self.wait(secs(2 * MIN))
    }
}

fn asks(effects: &[Effect]) -> usize {
    effects.iter().filter(|e| **e == Effect::AskPain).count()
}

#[test]
fn the_first_taken_break_of_the_day_asks_about_pain_once() {
    let mut run = Run::new(Config::default());
    run.send(Event::Tick);
    let effects = run.take_a_break();
    assert_eq!(asks(&effects), 1, "{effects:?}");
    let at = |e: &Effect| effects.iter().position(|x| x == e);
    assert!(
        at(&Effect::EndBreak {
            outcome: Outcome::Taken
        }) < at(&Effect::AskPain)
    );
    assert_eq!(asks(&run.take_a_break()), 0, "second break, same day");
}

#[test]
fn a_skipped_or_snoozed_break_does_not_ask_about_pain() {
    let mut run = Run::new(Config::default());
    run.send(user(UserAction::TakeBreakNow));
    assert_eq!(asks(&run.send(user(UserAction::Snooze))), 0);
    run.send(user(UserAction::TakeBreakNow));
    run.send(user(UserAction::Skip));
    assert_eq!(asks(&run.send(user(UserAction::Skip))), 0);
    assert_eq!(asks(&run.take_a_break()), 1);
}

#[test]
fn the_pain_check_in_is_asked_again_the_next_day() {
    let mut run = Run::new(Config::default());
    assert_eq!(asks(&run.take_a_break()), 1);
    run.wait(secs(24 * 60 * MIN));
    assert_eq!(asks(&run.take_a_break()), 1);
}

#[test]
fn an_answer_saved_before_a_restart_is_not_asked_again_that_day() {
    let mut run = Run::new(Config::default());
    run.state = run.state.with_pain_answered(run.wall);
    assert_eq!(asks(&run.take_a_break()), 0);
    run.wait(secs(24 * 60 * MIN));
    assert_eq!(asks(&run.take_a_break()), 1);
}

#[test]
fn without_wall_time_the_engine_never_asks() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &user(UserAction::TakeBreakNow), clock.now());
    clock.advance(secs(2 * MIN));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert_eq!(asks(&effects), 0);
}

#[test]
fn a_finished_break_persists_the_exercise_and_long_break_progress() {
    let mut run = Run::new(Config::default());
    let effects = run.take_a_break();
    let expected = Progress {
        next_exercise: 1,
        breaks_since_long_break: 1,
    };
    assert!(effects.contains(&Effect::Persist(expected)), "{effects:?}");
    assert_eq!(run.state.progress(), expected);

    run.send(user(UserAction::TakeBreakNow));
    run.send(user(UserAction::Skip));
    let effects = run.send(user(UserAction::Skip));
    assert_eq!(
        effects.last(),
        Some(&Effect::Persist(Progress {
            next_exercise: 2,
            breaks_since_long_break: 1,
        }))
    );

    // A snooze brings the same break back later: nothing new to keep.
    run.send(user(UserAction::TakeBreakNow));
    let effects = run.send(user(UserAction::Snooze));
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::Persist(_))),
        "{effects:?}"
    );
}

#[test]
fn restored_progress_continues_the_rotation_and_the_long_break_count() {
    let config = Config {
        long_break: Some(LongBreak {
            after: 4,
            duration: secs(10 * MIN),
        }),
        ..Config::default()
    };
    let clock = FakeClock::new();
    let state = State::new(config, clock.now()).with_progress(Progress {
        next_exercise: 5,
        breaks_since_long_break: 3,
    });
    assert_eq!(state.next_exercise(), 5);
    assert_eq!(state.breaks_until_long(), Some(1));
    // An index past the list (a shorter list since) starts again from the top.
    let state = state.with_progress(Progress {
        next_exercise: 99,
        breaks_since_long_break: 0,
    });
    assert_eq!(state.next_exercise(), 0);
}

#[test]
fn time_counts_as_sitting_only_while_the_schedule_runs() {
    let mut run = Run::new(Config::default());
    run.send(Event::Tick);
    assert!(run.state.is_sitting());

    run.send(Event::IdleFor(secs(2 * MIN)));
    assert!(
        !run.state.is_sitting(),
        "idle at the limit: away from the desk"
    );
    run.send(Event::IdleFor(secs(1)));
    assert!(run.state.is_sitting());

    run.send(user(UserAction::TakeBreakNow));
    assert!(!run.state.is_sitting(), "on a break");
    run.send(user(UserAction::Skip));
    run.send(user(UserAction::Skip));
    assert!(run.state.is_sitting());

    run.send(user(UserAction::Pause));
    assert!(!run.state.is_sitting(), "paused");
    run.send(user(UserAction::Resume));
    assert!(run.state.is_sitting());

    run.send(Event::Lock);
    assert!(!run.state.is_sitting(), "locked");
    run.send(Event::Unlock);
    run.send(Event::Sleep);
    assert!(!run.state.is_sitting(), "asleep");
    run.send(Event::Wake);
    assert!(run.state.is_sitting());

    let quiet = Config {
        active_hours: sitless_core::ActiveHours {
            start: 10 * 60,
            end: 18 * 60,
            days: [true; 7],
        },
        ..Config::default()
    };
    run.send(Event::ConfigChanged(quiet));
    assert!(run.state.is_quiet());
    assert!(!run.state.is_sitting(), "outside active hours");

    let first_run = State::before_first_run(Config::default());
    assert!(!first_run.is_sitting(), "not started");
}
