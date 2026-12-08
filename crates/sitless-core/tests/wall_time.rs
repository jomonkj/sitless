//! Wall time is used only for local days (the midnight reset).
//! Break timing runs on monotonic time and ignores wall-clock jumps.

use std::time::Duration;

use sitless_core::{Clock, Config, Event, FakeClock, Now, State, Wall, step};

const MIN: u64 = 60;
const HOUR: i64 = 3600;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// 2026-03-28 23:00:00 UTC; with offset +1 h that is 2026-03-29 00:00 in
/// Berlin, the night clocks go forward.
const SAT_2300_UTC: i64 = 1_774_738_800;

#[test]
fn breaks_taken_today_reset_at_local_midnight() {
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
    let (state, _) = step(&state, &Event::Tick, now(&clock, wall));
    assert_eq!(state.breaks_taken_today(), 1, "23:52, one break");
    clock.advance(secs(8 * MIN));
    wall = wall.plus_secs(8 * 60);
    let (state, _) = step(&state, &Event::Tick, now(&clock, wall));
    assert_eq!(state.breaks_taken_today(), 0, "00:00, a new day");
}

#[test]
fn a_dst_change_within_the_day_does_not_reset_today() {
    let clock = FakeClock::new();
    // 01:30 local at UTC+1; clocks go forward to UTC+2 (03:30 local).
    let wall = Wall::new(SAT_2300_UTC + 30 * 60 + HOUR, HOUR as i32);
    let state = State::new(Config::default(), clock.now());
    let (state, _) = step(&state, &Event::Tick, Now::new(clock.now(), wall));
    clock.advance(secs(30 * MIN));
    let wall = Wall::new(wall.unix_secs() + 30 * 60, 2 * HOUR as i32);
    let (state, _) = step(&state, &Event::Tick, Now::new(clock.now(), wall));
    clock.advance(secs(2 * MIN));
    let wall = wall.plus_secs(2 * 60);
    let (state, _) = step(&state, &Event::Tick, Now::new(clock.now(), wall));
    assert_eq!(state.breaks_taken_today(), 1);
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
