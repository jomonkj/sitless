//! The Settings window checks values with its own copy of the limits
//! (`src/settings.ts`, `src/exercises.ts`) so it can answer as you type.
//! This test fails when that copy drifts from `sitless_core::settings`.

use sitless_core::settings::{
    BREAK_TIME, IDLE_TIME, LONG_BREAK_AFTER, LONG_BREAK_TIME, Limits, MAX_APP_NAME, MAX_APPS,
    MAX_EXERCISE_NAME, MAX_EXERCISE_TEXT, MAX_EXERCISES, MAX_STEPS, SITTING_TIME, VOLUME,
};

const SETTINGS_TS: &str = include_str!("../../src/settings.ts");
const EXERCISES_TS: &str = include_str!("../../src/exercises.ts");

/// The text after `export const {name}` up to its `;`.
fn declaration<'a>(src: &'a str, name: &str) -> &'a str {
    let start = src
        .find(&format!("export const {name}"))
        .unwrap_or_else(|| panic!("{name} is not exported"));
    let rest = &src[start..];
    &rest[..rest.find(';').expect("ends with ;")]
}

/// The number after `key:` (or after `=` when `key` is empty).
fn number(decl: &str, key: &str) -> u64 {
    let after = match key {
        "" => decl.split('=').nth(1),
        k => decl.split(&format!("{k}:")).nth(1),
    }
    .unwrap_or_else(|| panic!("no {key} in {decl}"));
    let digits: String = after
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("no number for {key} in {decl}"))
}

fn ts_limits(name: &str) -> (u64, u64, u64) {
    let d = declaration(SETTINGS_TS, name);
    (number(d, "min"), number(d, "max"), number(d, "step"))
}

fn rust(l: Limits) -> (u64, u64, u64) {
    (l.min.into(), l.max.into(), l.step.into())
}

#[test]
fn number_limits_match_the_engine() {
    for (name, limits) in [
        ("SITTING_TIME", SITTING_TIME),
        ("BREAK_TIME", BREAK_TIME),
        ("IDLE_TIME", IDLE_TIME),
        ("LONG_BREAK_AFTER", LONG_BREAK_AFTER),
        ("LONG_BREAK_TIME", LONG_BREAK_TIME),
        ("VOLUME", VOLUME),
    ] {
        assert_eq!(ts_limits(name), rust(limits), "{name} in src/settings.ts");
    }
}

#[test]
fn list_and_text_limits_match_the_engine() {
    for (src, name, value) in [
        (SETTINGS_TS, "MAX_APPS", MAX_APPS),
        (SETTINGS_TS, "MAX_APP_NAME", MAX_APP_NAME),
        (EXERCISES_TS, "MAX_EXERCISES", MAX_EXERCISES),
        (EXERCISES_TS, "MAX_STEPS", MAX_STEPS),
        (EXERCISES_TS, "MAX_EXERCISE_NAME", MAX_EXERCISE_NAME),
        (EXERCISES_TS, "MAX_EXERCISE_TEXT", MAX_EXERCISE_TEXT),
    ] {
        assert_eq!(
            number(declaration(src, name), ""),
            value as u64,
            "{name} in the UI"
        );
    }
}
