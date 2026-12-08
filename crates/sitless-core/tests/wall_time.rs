//! Wall time is used only for local days (the midnight reset).
//! Break timing runs on monotonic time and ignores wall-clock jumps.

use std::time::Duration;

use sitless_core::{Clock, Config, Effect, Event, FakeClock, Now, State, UserAction, Wall, step};

const MIN: u64 = 60;
const HOUR: i64 = 3600;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// 2026-03-28 23:00:00 UTC; with offset +1 h that is 2026-03-29 00:00 in
/// Berlin, the night clocks go forward.
const SAT_2300_UTC: i64 = 1_774_738_800;

fn asked(effects: &[Effect]) -> bool {
    effects.contains(&Effect::AskPain)
}

/// Take a break now at `wall` and let it run out 2 minutes later; true if
/// it asked the pain check-in.
fn take_a_break(clock: &FakeClock, state: &mut State, wall: &mut Wall) -> bool {
    let (next, _) = step(
        state,
        &Event::User(UserAction::TakeBreakNow),
        Now::new(clock.now(), *wall),
    );
    clock.advance(secs(2 * MIN));
    *wall = wall.plus_secs(2 * 60);
    let (next, effects) = step(&next, &Event::Tick, Now::new(clock.now(), *wall));
    *state = next;
    asked(&effects)
}

#[test]
fn the_daily_check_in_resets_at_local_midnight() {
    let clock = FakeClock::new();
    // 23:20 local (UTC+0).
    let mut wall = Wall::new(SAT_2300_UTC + 20 * 60, 0);
    let now = |clock: &FakeClock, wall: Wall| Now::new(clock.now(), wall);
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &Event::Tick, now(&clock, wall));
    clock.advance(secs(30 * MIN));
    wall = wall.plus_secs(30 * 60);
    let (state, _) = step(&state, &Event::Tick, now(&clock, wall));
    clock.advance(secs(2 * MIN));
    wall = wall.plus_secs(2 * 60);
    let (mut state, effects) = step(&state, &Event::Tick, now(&clock, wall));
    assert!(asked(&effects), "23:52, the day's first break");
    assert!(
        !take_a_break(&clock, &mut state, &mut wall),
        "23:54, same day"
    );
    clock.advance(secs(8 * MIN));
    wall = wall.plus_secs(8 * 60);
    assert!(
        take_a_break(&clock, &mut state, &mut wall),
        "00:04, a new day"
    );
}

#[test]
fn a_dst_change_within_the_day_does_not_reset_today() {
    let clock = FakeClock::new();
    // 01:30 local at UTC+1.
    let mut wall = Wall::new(SAT_2300_UTC + 30 * 60 + HOUR, HOUR as i32);
    let mut state = State::new(Config::default(), clock.now());
    assert!(take_a_break(&clock, &mut state, &mut wall));
    // Clocks go forward to UTC+2: 03:32 local, the same day.
    let mut wall = Wall::new(wall.unix_secs(), 2 * HOUR as i32);
    assert!(!take_a_break(&clock, &mut state, &mut wall));
}

#[test]
fn a_wall_clock_jump_does_not_move_the_break() {
    let clock = FakeClock::new();
    let wall = Wall::new(SAT_2300_UTC, 0);
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &Event::Tick, Now::new(clock.now(), wall));
    // The user sets the clock 5 hours ahead; only 1 real minute passed.
    clock.advance(secs(MIN));
    let wall = wall.plus_secs(5 * HOUR + 60);
    let (state, effects) = step(&state, &Event::Tick, Now::new(clock.now(), wall));
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(29));
}

#[test]
fn wall_time_gives_the_local_date() {
    use sitless_core::data::Day;
    let day = |s: &str| s.parse::<Day>().unwrap();
    // 2026-03-28 23:00 UTC.
    assert_eq!(Wall::new(SAT_2300_UTC, 0).local_date(), day("2026-03-28"));
    // An hour ahead it is already Sunday.
    assert_eq!(
        Wall::new(SAT_2300_UTC, HOUR as i32).local_date(),
        day("2026-03-29")
    );
    assert_eq!(Wall::new(0, 0).local_date(), day("1970-01-01"));
    assert_eq!(Wall::new(-1, 0).local_date(), day("1969-12-31"));
    assert_eq!(Wall::new(951_782_400, 0).local_date(), day("2000-02-29"));
}
