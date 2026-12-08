//! The shell's tick loop: platform events and idle time, then `Tick`,
//! driven with the fake platform and a fake clock.

use std::time::Duration;

use sitless_core::{
    Clock, Config, Effect, Event, FakeClock, FakePlatform, FrontApp, State, SystemEvent, step,
    tick_events,
};

const MIN: u64 = 60;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// One scheduler tick, the way the shell runs it.
fn run_tick(state: State, platform: &mut FakePlatform, clock: &FakeClock) -> (State, Vec<Effect>) {
    let mut state = state;
    let mut all = Vec::new();
    for event in tick_events(platform, &[]) {
        let (next, effects) = step(&state, &event, clock.now());
        state = next;
        all.extend(effects);
    }
    (state, all)
}

#[test]
fn a_tick_sends_platform_events_then_idle_then_tick() {
    let mut platform = FakePlatform::new();
    platform.set_idle(Some(secs(5)));
    platform.push(SystemEvent::Lock);
    platform.push(SystemEvent::Unlock);
    assert_eq!(
        tick_events(&mut platform, &[]),
        vec![
            Event::Lock,
            Event::Unlock,
            Event::IdleFor(secs(5)),
            Event::Tick
        ]
    );
    // Pushed events are delivered once.
    assert_eq!(
        tick_events(&mut platform, &[]),
        vec![Event::IdleFor(secs(5)), Event::Tick]
    );
}

#[test]
fn without_idle_time_only_tick_is_sent() {
    let mut platform = FakePlatform::new();
    assert_eq!(tick_events(&mut platform, &[]), vec![Event::Tick]);
}

#[test]
fn coming_back_from_a_long_lock_starts_a_full_sitting_period() {
    let clock = FakeClock::new();
    let mut platform = FakePlatform::new();
    platform.set_idle(Some(Duration::ZERO));
    let mut state = State::new(Config::default(), clock.now());
    clock.advance(secs(20 * MIN));
    platform.push(SystemEvent::Lock);
    // An hour on the lock screen with no input: one tick a minute.
    for _ in 0..60 {
        platform.set_idle(Some(clock.now().saturating_since(Default::default())));
        let (next, effects) = run_tick(state, &mut platform, &clock);
        assert!(effects.is_empty(), "{effects:?} while locked");
        state = next;
        clock.advance(secs(MIN));
    }
    platform.push(SystemEvent::Unlock);
    platform.set_idle(Some(Duration::ZERO));
    let (state, effects) = run_tick(state, &mut platform, &clock);
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn walking_away_without_locking_counts_as_a_break() {
    let clock = FakeClock::new();
    let mut platform = FakePlatform::new();
    platform.set_idle(Some(Duration::ZERO));
    let mut state = State::new(Config::default(), clock.now());
    clock.advance(secs(25 * MIN));
    state = run_tick(state, &mut platform, &clock).0;
    // Away 3 minutes; the idle limit is 2.
    for idle in 1..=3 {
        clock.advance(secs(MIN));
        platform.set_idle(Some(secs(idle * MIN)));
        state = run_tick(state, &mut platform, &clock).0;
    }
    platform.set_idle(Some(Duration::ZERO));
    let (state, effects) = run_tick(state, &mut platform, &clock);
    assert!(effects.is_empty());
    assert_eq!(state.minutes_to_break(clock.now()), Some(30));
}

#[test]
fn the_front_app_is_sent_before_idle_and_tick() {
    let mut platform = FakePlatform::new();
    platform.set_front(Some(FrontApp {
        name: "zoom.us".into(),
        bundle_id: Some("us.zoom.xos".into()),
        fullscreen: true,
    }));
    platform.set_idle(Some(secs(1)));
    let apps = vec!["Zoom".to_string()];
    assert_eq!(
        tick_events(&mut platform, &apps),
        vec![
            Event::FrontApp {
                meeting: true,
                fullscreen: true
            },
            Event::IdleFor(secs(1)),
            Event::Tick
        ]
    );
    assert_eq!(
        tick_events(&mut platform, &[])[0],
        Event::FrontApp {
            meeting: false,
            fullscreen: true
        }
    );
}

#[test]
fn a_platform_that_cannot_see_the_front_app_sends_no_front_app_event() {
    let mut platform = FakePlatform::new();
    platform.set_front(None);
    assert_eq!(tick_events(&mut platform, &[]), vec![Event::Tick]);
}
