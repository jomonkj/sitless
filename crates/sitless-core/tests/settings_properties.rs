//! Fuzzing `config.toml`: any input, no panic, the last good settings stay.

use proptest::prelude::*;
use sitless_core::settings::{
    ActiveSettings, ExerciseSetting, Reload, Settings, Theme, encode, parse, update,
};

/// A meeting list as the parser keeps it: trimmed, not blank, no name
/// twice (case ignored), at most 50 names of at most 80 characters.
fn arb_apps() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("\\PC{1,80}", 0..8).prop_map(|names| {
        let mut out: Vec<String> = Vec::new();
        for n in names {
            let n = n.trim().to_string();
            if !n.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
                out.push(n);
            }
        }
        out
    })
}

/// A trimmed text that is not blank, of 1 to `max` characters.
fn arb_text(max: usize) -> impl Strategy<Value = String> {
    proptest::string::string_regex(&format!("\\PC{{1,{max}}}"))
        .expect("a valid regex")
        .prop_filter_map("not blank", |t: String| {
            let t = t.trim().to_string();
            (!t.is_empty()).then_some(t)
        })
}

/// An exercise list as the parser keeps it: trimmed, names not used twice,
/// 1 to 5 steps, at least one exercise on.
fn arb_exercises() -> impl Strategy<Value = Vec<ExerciseSetting>> {
    let exercise = (
        arb_text(60),
        prop_oneof![Just(String::new()), arb_text(200)],
        prop::collection::vec(arb_text(200), 1..=5),
        any::<bool>(),
    )
        .prop_map(|(name, why, steps, on)| ExerciseSetting {
            name,
            why,
            steps,
            on,
        });
    prop::collection::vec(exercise, 1..6).prop_map(|list| {
        let mut out: Vec<ExerciseSetting> = Vec::new();
        for ex in list {
            if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&ex.name)) {
                out.push(ex);
            }
        }
        out[0].on = true;
        out
    })
}

/// A valid shortcut: one or more modifiers and one key.
fn arb_shortcut() -> impl Strategy<Value = String> {
    (
        prop::sample::subsequence(vec!["CmdOrCtrl", "Ctrl", "Alt", "Shift", "Super"], 1..=3),
        prop_oneof!["[A-Z0-9]", (1u8..=24).prop_map(|n| format!("F{n}"))],
    )
        .prop_map(|(mods, key)| format!("{}+{key}", mods.join("+")))
}

fn arb_sound_and_keys() -> impl Strategy<Value = (bool, u32, String, String, Theme)> {
    (
        any::<bool>(),
        0u32..=100,
        arb_shortcut(),
        arb_shortcut(),
        prop_oneof![Just(Theme::System), Just(Theme::Light), Just(Theme::Dark)],
    )
        .prop_filter("two different shortcuts", |(_, _, a, b, _)| a != b)
}

fn arb_settings() -> impl Strategy<Value = Settings> {
    let breaks = (3u32..=18, 1u32..=10, 1u32..=10, any::<bool>());
    let long = (any::<bool>(), 2u32..=8, 5u32..=20);
    let hours = (0u32..24 * 60, 1u32..=24 * 60, any::<[bool; 7]>());
    let exercises = prop_oneof![Just(None), arb_exercises().prop_map(Some)];
    let rest = (any::<bool>(), arb_apps(), arb_sound_and_keys(), exercises);
    (breaks, long, hours, rest).prop_map(
        |(
            (sit, brk, idle, upd),
            (long_on, after, long_time),
            (a, b, days),
            (wait, apps, (sound, volume, take, pause, theme), exercises),
        )| {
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
            s.meetings.wait_during_fullscreen = wait;
            s.meetings.apps = apps;
            if let Some(list) = exercises {
                s.exercises.list = list;
            }
            s.sound_and_keys.sound = sound;
            s.sound_and_keys.volume = volume;
            s.sound_and_keys.take_break_shortcut = take;
            s.sound_and_keys.pause_shortcut = pause;
            s.general.check_for_updates = upd;
            s.general.theme = theme;
            s
        },
    )
}

/// `encode(s)` with comments of the user's between its lines.
fn arb_commented_file() -> impl Strategy<Value = (String, Vec<String>)> {
    (
        arb_settings(),
        prop::collection::vec(any::<prop::sample::Index>(), 1..5),
    )
        .prop_map(|(s, at)| {
            let mut lines: Vec<String> = encode(&s).lines().map(String::from).collect();
            let mut mine = Vec::new();
            for (n, i) in at.into_iter().enumerate() {
                let comment = format!("# my note {n}");
                lines.insert(i.index(lines.len() + 1), comment.clone());
                mine.push(comment);
            }
            (lines.join("\n") + "\n", mine)
        })
}

/// `to` with an exercise list no shorter than `from`'s: `from`'s
/// exercises, keeping their names, with the texts and on/off of `to`'s
/// exercise at the same place, then `to`'s other exercises.
fn keep_exercises(from: Settings, mut to: Settings) -> Settings {
    let theirs = std::mem::take(&mut to.exercises.list);
    let mut list = from.exercises.list;
    for (i, ex) in theirs.into_iter().enumerate() {
        if let Some(mine) = list.get_mut(i) {
            *mine = ExerciseSetting {
                name: mine.name.clone(),
                ..ex
            };
        } else if !list.iter().any(|o| o.name.eq_ignore_ascii_case(&ex.name)) {
            list.push(ex);
        }
    }
    to.exercises.list = list;
    to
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
    fn a_save_writes_the_new_settings_and_keeps_the_users_comments(
        (file, mine) in arb_commented_file(),
        to in arb_settings(),
    ) {
        // Comments inside an exercise the user deletes go with it, so
        // here the save edits, turns on or off and adds exercises only.
        let to = keep_exercises(parse(&file).expect("encoded file"), to);
        let text = update(&file, &to);
        prop_assert_eq!(parse(&text), Ok(to.clone()));
        for comment in &mine {
            prop_assert!(text.contains(comment.as_str()), "lost {comment}:\n{text}");
        }
        // Saving the same settings again changes nothing.
        prop_assert_eq!(update(&text, &to), text);
    }

    #[test]
    fn a_save_into_any_text_gives_a_file_that_loads(src in arb_input(), to in arb_settings()) {
        prop_assert_eq!(parse(&update(&src, &to)), Ok(to));
    }

    #[test]
    fn a_bad_file_keeps_the_last_good_settings(
        start in arb_settings(),
        inputs in prop::collection::vec(arb_input(), 1..8),
    ) {
        let mut live = ActiveSettings::new(start.clone());
        let mut last_good = start;
        for src in inputs {
            let result = live.reload(&src);
            match parse(&src) {
                Ok(s) => {
                    let expected = if s == last_good { Reload::Unchanged } else { Reload::Changed(s.clone()) };
                    prop_assert_eq!(result, expected);
                    prop_assert_eq!(live.error(), None);
                    last_good = s;
                }
                Err(e) => {
                    prop_assert_eq!(live.error(), Some(&e));
                    prop_assert_eq!(result, Reload::Rejected(e));
                }
            }
            prop_assert_eq!(live.settings(), &last_good);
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
    assert_eq!(
        live.reload("breaks.idle_time = 5"),
        Reload::Changed(fixed.clone())
    );
    assert_eq!(live.error(), None);
    assert_eq!(*live.settings(), fixed);
}

#[test]
fn replace_sets_new_settings_and_clears_the_error() {
    let mut live = ActiveSettings::new(Settings::default());
    let _ = live.reload("not toml");
    let mut s = Settings::default();
    s.breaks.break_time = 7;
    live.replace(s.clone());
    assert_eq!(*live.settings(), s);
    assert_eq!(live.error(), None);
}
