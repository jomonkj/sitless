//! Active hours and days: outside them Sitless shows no warning and starts
//! no break on its own.

use std::time::Duration;

use sitless_core::{
    ActiveHours, Clock, Config, Effect, Event, FakeClock, Now, State, UserAction, Wall, step,
};

const MIN: u64 = 60;
/// Monday 2026-03-30 00:00 UTC.
const MON: i64 = 1_774_828_800;
const DAY: i64 = 86_400;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

const WEEKDAYS: [bool; 7] = [true, true, true, true, true, false, false];

/// 09:00 to 17:00, Monday to Friday.
fn office() -> Config {
    Config {
        active_hours: ActiveHours {
            start: 9 * 60,
            end: 17 * 60,
            days: WEEKDAYS,
        },
        ..Config::default()
    }
}

/// A test run: a fake monotonic clock and a wall clock that move together.
struct Run {
    clock: FakeClock,
    wall: Wall,
    state: State,
}

impl Run {
    fn at(config: Config, wall_secs: i64) -> Self {
        let clock = FakeClock::new();
        let wall = Wall::new(wall_secs, 0);
        let state = State::new(config, clock.now());
        Self { clock, wall, state }
    }

    fn now(&self) -> Now {
        Now::new(self.clock.now(), self.wall)
    }

    fn send(&mut self, event: Event) -> Vec<Effect> {
        let (state, effects) = step(&self.state, &event, self.now());
        self.state = state;
        effects
    }

    /// Tick once a second for `secs`; returns every effect.
    fn run(&mut self, secs: u64) -> Vec<Effect> {
        let mut all = Vec::new();
        for _ in 0..secs {
            self.clock.advance(Duration::from_secs(1));
            self.wall = self.wall.plus_secs(1);
            all.extend(self.send(Event::Tick));
        }
        all
    }
}

fn starts(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| matches!(e, Effect::StartBreak { .. }))
        .count()
}

fn warnings(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| matches!(e, Effect::ShowWarning { .. }))
        .count()
}

#[test]
fn before_start_time_there_is_no_warning_and_no_break() {
    let mut run = Run::at(office(), MON + 8 * 3600);
    let effects = run.run(59 * MIN);
    assert_eq!(starts(&effects), 0);
    assert_eq!(warnings(&effects), 0);
    assert!(run.state.is_quiet());
    assert_eq!(run.state.minutes_to_break(run.clock.now()), None);
}

#[test]
fn the_sitting_countdown_starts_fresh_at_start_time() {
    let mut run = Run::at(office(), MON + 8 * 3600);
    run.run(60 * MIN);
    assert!(!run.state.is_quiet(), "09:00");
    assert_eq!(run.state.minutes_to_break(run.clock.now()), Some(30));
    let effects = run.run(30 * MIN);
    assert_eq!(warnings(&effects), 1);
    assert_eq!(starts(&effects), 1, "the first break at 09:30");
}

#[test]
fn at_end_time_the_warning_closes_and_no_break_starts() {
    // 16:30: the break would be due at 17:00.
    let mut run = Run::at(office(), MON + 16 * 3600 + 30 * 60);
    run.send(Event::Tick);
    let effects = run.run(29 * MIN + 30);
    assert_eq!(warnings(&effects), 1, "16:59");
    let effects = run.run(30);
    assert!(effects.contains(&Effect::HideWarning), "17:00");
    assert_eq!(starts(&effects), 0);
    let effects = run.run(3 * 60 * MIN);
    assert_eq!(starts(&effects), 0);
    assert!(run.state.is_quiet());
}

#[test]
fn a_break_in_progress_at_end_time_runs_to_its_end() {
    let mut run = Run::at(office(), MON + 16 * 3600 + 29 * 60);
    run.send(Event::Tick);
    let effects = run.run(30 * MIN);
    assert_eq!(starts(&effects), 1, "16:59");
    let effects = run.run(2 * MIN);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::EndBreak { .. }))
    );
    assert!(run.state.is_quiet());
}

#[test]
fn no_break_on_an_inactive_day() {
    // Saturday 08:00, all day long.
    let mut run = Run::at(office(), MON + 5 * DAY + 8 * 3600);
    let effects = run.run(12 * 60 * MIN);
    assert_eq!(starts(&effects), 0);
    assert_eq!(warnings(&effects), 0);
}

#[test]
fn reminders_come_back_on_the_next_active_day() {
    // Sunday 23:00 to Monday 09:31.
    let mut run = Run::at(office(), MON - 3600);
    let effects = run.run((10 * 60 + 31) * MIN);
    assert_eq!(starts(&effects), 1);
}

#[test]
fn take_a_break_now_still_works_outside_active_hours() {
    let mut run = Run::at(office(), MON + 20 * 3600);
    run.send(Event::Tick);
    let effects = run.send(Event::User(UserAction::TakeBreakNow));
    assert_eq!(starts(&effects), 1);
}

#[test]
fn widening_the_hours_in_settings_starts_the_countdown_at_once() {
    let mut run = Run::at(office(), MON + 20 * 3600);
    run.send(Event::Tick);
    assert!(run.state.is_quiet());
    let mut config = office();
    config.active_hours.end = 24 * 60;
    run.send(Event::ConfigChanged(config));
    assert!(!run.state.is_quiet());
    assert_eq!(run.state.minutes_to_break(run.clock.now()), Some(30));
}

#[test]
fn sleep_and_wake_outside_active_hours_stay_quiet() {
    let mut run = Run::at(office(), MON + 20 * 3600);
    run.send(Event::Tick);
    run.send(Event::Sleep);
    run.clock.advance(secs(10 * MIN));
    run.wall = run.wall.plus_secs(600);
    run.send(Event::Wake);
    assert!(run.state.is_quiet());
    assert_eq!(starts(&run.run(60 * MIN)), 0);
}

#[test]
fn hours_and_days_use_local_time() {
    let hours = office().active_hours;
    // Monday 08:30 UTC is 10:30 at UTC+2: active.
    assert!(hours.contains(Wall::new(MON + 8 * 3600 + 30 * 60, 2 * 3600)));
    assert!(!hours.contains(Wall::new(MON + 8 * 3600 + 30 * 60, 0)));
    // Friday 23:30 UTC is Saturday 00:30 at UTC+1: a day off.
    let fri = MON + 4 * DAY + 23 * 3600 + 30 * 60;
    let late = ActiveHours {
        start: 0,
        end: 24 * 60,
        ..hours
    };
    assert!(late.contains(Wall::new(fri, 0)));
    assert!(!late.contains(Wall::new(fri, 3600)));
    // The end time itself is outside.
    assert!(!hours.contains(Wall::new(MON + 17 * 3600, 0)));
    assert!(hours.contains(Wall::new(MON + 9 * 3600, 0)));
}

#[test]
fn without_wall_time_reminders_always_run() {
    let clock = FakeClock::new();
    let state = State::new(office(), clock.now());
    clock.advance(secs(30 * MIN));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert_eq!(starts(&effects), 1);
}
