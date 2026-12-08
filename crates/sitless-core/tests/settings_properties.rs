//! Fuzzing `config.toml`: any input, no panic, the last good settings stay.

use proptest::prelude::*;
use sitless_core::settings::{ActiveSettings, Reload, Settings, encode, parse};

fn arb_settings() -> impl Strategy<Value = Settings> {
    let breaks = (3u32..=18, 1u32..=10, 1u32..=10, any::<bool>());
    let long = (any::<bool>(), 2u32..=8, 5u32..=20);
    let hours = (0u32..24 * 60, 1u32..=24 * 60, any::<[bool; 7]>());
    (breaks, long, hours).prop_map(
        |((sit, brk, idle, upd), (long_on, after, long_time), (a, b, days))| {
            let mut s = Settings::default();
            s.breaks.sitting_time = sit * 5;
            s.breaks.break_time = brk;
            s.breaks.idle_time = idle;
            s.breaks.long_breaks = long_on;
            s.breaks.long_break_after = after;
            s.breaks.long_break_time = long_time;
            let (start, end) = if a < b { (a, b) } else { (b - 1, a + 1) };
            s.active_hours.start_time = start;
            s.active_hours.end_time = end;
            s.active_hours.active_days = days;
            s.general.check_for_updates = upd;
            s
        },
    )
}

/// A valid file with some bytes deleted, replaced or inserted: closer to
/// a real bad edit than random text.
fn arb_damaged_file() -> impl Strategy<Value = String> {
    (
        arb_settings(),
        prop::collection::vec((any::<prop::sample::Index>(), 0u8..3, "\\PC{0,3}"), 1..6),
    )
        .prop_map(|(s, edits)| {
            let mut chars: Vec<char> = encode(&s).chars().collect();
            for (at, kind, text) in edits {
                let i = at.index(chars.len() + 1);
                match kind {
                    0 if i < chars.len() => {
                        chars.remove(i);
                    }
                    1 if i < chars.len() => chars[i] = text.chars().next().unwrap_or('='),
                    _ => {
                        for (k, c) in text.chars().enumerate() {
                            chars.insert(i + k, c);
                        }
                    }
                }
            }
            chars.into_iter().collect()
        })
}

fn arb_input() -> impl Strategy<Value = String> {
    prop_oneof![
        "\\PC*",
        arb_damaged_file(),
        arb_settings().prop_map(|s| encode(&s)),
    ]
}

proptest! {
    #[test]
    fn parse_never_panics(src in arb_input()) {
        if let Err(e) = parse(&src) {
            let lines = src.split('\n').count();
            if let Some(line) = e.line {
                prop_assert!((1..=lines).contains(&line), "line {line} of {lines}");
            }
            prop_assert!(!e.message.is_empty());
        }
    }

    #[test]
    fn encode_then_parse_is_identity(s in arb_settings()) {
        prop_assert_eq!(parse(&encode(&s)), Ok(s));
    }

    #[test]
    fn a_bad_file_keeps_the_last_good_settings(
        start in arb_settings(),
        inputs in prop::collection::vec(arb_input(), 1..8),
    ) {
        let mut live = ActiveSettings::new(start);
        let mut last_good = start;
        for src in inputs {
            let result = live.reload(&src);
            match parse(&src) {
                Ok(s) => {
                    let expected = if s == last_good { Reload::Unchanged } else { Reload::Changed(s) };
                    prop_assert_eq!(result, expected);
                    prop_assert_eq!(live.error(), None);
                    last_good = s;
                }
                Err(e) => {
                    prop_assert_eq!(live.error(), Some(&e));
                    prop_assert_eq!(result, Reload::Rejected(e));
                }
            }
            prop_assert_eq!(*live.settings(), last_good);
        }
    }
}

#[test]
fn a_fixed_file_clears_the_error() {
    let mut live = ActiveSettings::new(Settings::default());
    assert!(matches!(
        live.reload("breaks.idle_time = 0"),
        Reload::Rejected(_)
    ));
    assert_eq!(*live.settings(), Settings::default());
    assert!(live.error().is_some());
    let mut fixed = Settings::default();
    fixed.breaks.idle_time = 5;
    assert_eq!(live.reload("breaks.idle_time = 5"), Reload::Changed(fixed));
    assert_eq!(live.error(), None);
    assert_eq!(*live.settings(), fixed);
}

#[test]
fn replace_sets_new_settings_and_clears_the_error() {
    let mut live = ActiveSettings::new(Settings::default());
    let _ = live.reload("not toml");
    let mut s = Settings::default();
    s.breaks.break_time = 7;
    live.replace(s);
    assert_eq!(*live.settings(), s);
    assert_eq!(live.error(), None);
}
