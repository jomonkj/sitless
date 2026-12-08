//! Built-in exercises and how breaks rotate through them.

use std::time::Duration;

use sitless_core::{
    BUILTIN_EXERCISES, Clock, Config, Effect, Event, FakeClock, SAFETY_LINE, State, step,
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

/// Runs `n` full breaks and returns the exercise index each one started with.
fn exercises_of_first_breaks(n: usize) -> Vec<usize> {
    let config = Config {
        sitting: Duration::from_secs(60),
        short_break: Duration::from_secs(10),
        ..Config::default()
    };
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
