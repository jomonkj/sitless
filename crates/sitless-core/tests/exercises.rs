//! Built-in exercises and how breaks rotate through them.

use std::time::Duration;

use sitless_core::{
    BUILTIN_EXERCISES, Clock, Config, Effect, Event, FakeClock, Rotation, SAFETY_LINE, State, step,
};

#[test]
fn eight_builtin_exercises_each_with_name_reason_and_three_steps() {
    assert_eq!(BUILTIN_EXERCISES.len(), 8);
    for ex in BUILTIN_EXERCISES.iter() {
        assert!(!ex.name.trim().is_empty());
        assert!(!ex.why.trim().is_empty(), "{} has no reason", ex.name);
        assert_eq!(ex.steps.len(), 3, "{} needs 3 steps", ex.name);
        for s in ex.steps {
            assert!(!s.trim().is_empty(), "{} has an empty step", ex.name);
        }
    }
    assert_eq!(BUILTIN_EXERCISES[0].name, "Stand and walk");
    assert_eq!(BUILTIN_EXERCISES[7].name, "Chest opener");
}

#[test]
fn exercise_names_are_unique() {
    let mut names: Vec<_> = BUILTIN_EXERCISES.iter().map(|e| e.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 8);
}

#[test]
fn safety_line_names_the_stop_signs() {
    let line = SAFETY_LINE.to_lowercase();
    for sign in ["sharp pain", "numbness", "pain down your leg"] {
        assert!(line.contains(sign), "safety line misses {sign:?}");
    }
}

fn quick(exercises: Rotation) -> Config {
    Config {
        sitting: Duration::from_secs(60),
        short_break: Duration::from_secs(10),
        exercises,
        ..Config::default()
    }
}

/// Runs `n` full breaks and returns the exercise index each one started with.
fn exercises_of_first_breaks(n: usize) -> Vec<usize> {
    exercises_with(quick(Rotation::default()), n)
}

fn exercises_with(config: Config, n: usize) -> Vec<usize> {
    let clock = FakeClock::new();
    let mut state = State::new(config, clock.now());
    let mut seen = Vec::new();
    while seen.len() < n {
        clock.advance(Duration::from_secs(1));
        let (next, effects) = step(&state, &Event::Tick, clock.now());
        for e in effects {
            if let Effect::StartBreak { exercise, .. } = e {
                seen.push(exercise);
            }
        }
        state = next;
    }
    seen
}

#[test]
fn breaks_rotate_through_the_exercises_in_order_and_wrap() {
    assert_eq!(
        exercises_of_first_breaks(10),
        vec![0, 1, 2, 3, 4, 5, 6, 7, 0, 1]
    );
}

#[test]
fn state_reports_the_exercise_of_the_current_break_only() {
    let clock = FakeClock::new();
    let state = State::new(Config::default(), clock.now());
    assert_eq!(state.current_exercise(), None);
    clock.advance(Config::default().sitting);
    let (state, _) = step(&state, &Event::Tick, clock.now());
    assert_eq!(state.current_exercise(), Some(0));
    clock.advance(Config::default().short_break);
    let (state, _) = step(&state, &Event::Tick, clock.now());
    assert_eq!(state.current_exercise(), None);
}

fn rotation(on: &[bool]) -> Rotation {
    Rotation::new(on).expect("a valid rotation")
}

#[test]
fn rotation_skips_disabled_exercises() {
    // 5 exercises; the 1st, 3rd and 4th are off.
    let config = quick(rotation(&[false, true, false, false, true]));
    assert_eq!(exercises_with(config, 5), vec![1, 4, 1, 4, 1]);
}

#[test]
fn one_exercise_on_is_used_for_every_break() {
    let config = quick(rotation(&[false, false, true]));
    assert_eq!(exercises_with(config, 3), vec![2, 2, 2]);
}

#[test]
fn a_rotation_needs_at_least_one_exercise_on() {
    assert_eq!(Rotation::new(&[]), None);
    assert_eq!(Rotation::new(&[false, false]), None);
    assert_eq!(Rotation::new(&[true; 64]).map(|r| r.len()), Some(64));
    assert_eq!(Rotation::new(&[true; 65]), None);
    assert_eq!(Rotation::default().len(), BUILTIN_EXERCISES.len());
}

#[test]
fn turning_off_the_next_exercise_moves_the_warning_to_the_next_one_on() {
    let clock = FakeClock::new();
    let state = State::new(quick(Rotation::default()), clock.now());
    assert_eq!(state.next_exercise(), 0);
    let mut on = [true; 8];
    on[0] = false;
    on[1] = false;
    let (state, _) = step(
        &state,
        &Event::ConfigChanged(quick(rotation(&on))),
        clock.now(),
    );
    assert_eq!(state.next_exercise(), 2);
    clock.advance(Duration::from_secs(60));
    let (_, effects) = step(&state, &Event::Tick, clock.now());
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { exercise: 2, .. })),
        "{effects:?}"
    );
}

#[test]
fn a_shorter_list_wraps_the_next_exercise_to_the_first_on() {
    let clock = FakeClock::new();
    let mut state = State::new(quick(Rotation::default()), clock.now());
    for _ in 0..6 {
        clock.advance(Duration::from_secs(60));
        state = step(&state, &Event::Tick, clock.now()).0;
        clock.advance(Duration::from_secs(10));
        state = step(&state, &Event::Tick, clock.now()).0;
    }
    assert_eq!(state.next_exercise(), 6);
    let (state, _) = step(
        &state,
        &Event::ConfigChanged(quick(rotation(&[false, true, true]))),
        clock.now(),
    );
    assert_eq!(state.next_exercise(), 1);
}

#[test]
fn the_first_break_uses_the_first_exercise_on() {
    let clock = FakeClock::new();
    let state = State::new(quick(rotation(&[false, false, true, true])), clock.now());
    assert_eq!(state.next_exercise(), 2);
    let state = State::before_first_run(quick(rotation(&[false, true])));
    assert_eq!(state.next_exercise(), 1);
}
