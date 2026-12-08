//! `config.toml`: parsing, validation with line numbers, and writing.

use std::time::Duration;

use sitless_core::settings::{PRESETS, Preset, Settings, encode, parse};
use sitless_core::{ActiveHours, Config, LongBreak};

#[test]
fn an_empty_file_gives_the_defaults() {
    let s = parse("").unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(s.breaks.sitting_time, 30);
    assert_eq!(s.breaks.break_time, 2);
    assert_eq!(s.breaks.idle_time, 2);
    assert!(s.general.check_for_updates);
}

#[test]
fn keys_use_the_settings_names() {
    let src = "[breaks]\nsitting_time = 45\nbreak_time = 5\nidle_time = 3\n\n[general]\ncheck_for_updates = false\n";
    let s = parse(src).unwrap();
    assert_eq!(s.breaks.sitting_time, 45);
    assert_eq!(s.breaks.break_time, 5);
    assert_eq!(s.breaks.idle_time, 3);
    assert!(!s.general.check_for_updates);
}

#[test]
fn a_syntax_error_names_its_line_and_column() {
    let e = parse("[breaks]\nsitting_time = \n").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert_eq!(e.column, Some(16));
    assert!(!e.message.is_empty());
}

#[test]
fn a_wrong_type_names_its_line() {
    let e = parse("[breaks]\nbreak_time = 2\nidle_time = \"two\"\n").unwrap_err();
    assert_eq!(e.line, Some(3));
    assert_eq!(e.column, Some(13));
}

#[test]
fn an_unknown_key_is_refused() {
    let e = parse("[breaks]\nsitting_minutes = 30\n").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert!(e.message.contains("sitting_minutes"), "{}", e.message);
}

#[test]
fn values_out_of_range_name_the_line_and_the_limits() {
    let e = parse("[breaks]\n\nsitting_time = 95\n").unwrap_err();
    assert_eq!(e.line, Some(3));
    assert_eq!(e.column, Some(16));
    assert_eq!(
        e.message,
        "sitting_time must be 15 to 90 minutes, in steps of 5, not 95"
    );
    assert_eq!(e.to_string(), format!("line 3: {}", e.message));
}

#[test]
fn sitting_time_moves_in_steps_of_five() {
    assert!(parse("breaks.sitting_time = 15").is_ok());
    assert!(parse("breaks.sitting_time = 90").is_ok());
    assert!(parse("breaks.sitting_time = 32").is_err());
    assert!(parse("breaks.sitting_time = 10").is_err());
}

#[test]
fn break_and_idle_time_are_one_to_ten_minutes() {
    for key in ["break_time", "idle_time"] {
        for ok in [1, 7, 10] {
            assert!(parse(&format!("breaks.{key} = {ok}")).is_ok(), "{key}={ok}");
        }
        for bad in [-1, 0, 11, 9_999_999_999i64] {
            let e = parse(&format!("breaks.{key} = {bad}")).unwrap_err();
            assert_eq!(
                e.message,
                format!("{key} must be 1 to 10 minutes, not {bad}")
            );
        }
    }
}

#[test]
fn validate_applies_the_same_limits_without_a_line() {
    let mut s = Settings::default();
    assert_eq!(s.validate(), Ok(()));
    s.breaks.idle_time = 0;
    let e = s.validate().unwrap_err();
    assert_eq!(e.line, None);
    assert_eq!(e.to_string(), "idle_time must be 1 to 10 minutes, not 0");
}

#[test]
fn the_written_file_reads_back_the_same() {
    let mut s = Settings::default();
    s.breaks.sitting_time = 55;
    s.breaks.break_time = 4;
    s.breaks.idle_time = 9;
    s.general.check_for_updates = false;
    let text = encode(&s);
    assert!(text.contains("sitting_time = 55\n"));
    assert!(text.contains("check_for_updates = false\n"));
    assert_eq!(parse(&text), Ok(s));
    assert_eq!(
        parse(&encode(&Settings::default())),
        Ok(Settings::default())
    );
}

#[test]
fn settings_set_the_engine_schedule() {
    let mut s = Settings::default();
    s.breaks.sitting_time = 45;
    s.breaks.break_time = 5;
    s.breaks.idle_time = 4;
    s.breaks.long_breaks = false;
    s.active_hours.start_time = 0;
    assert_eq!(
        s.schedule(),
        Config {
            sitting: Duration::from_secs(45 * 60),
            short_break: Duration::from_secs(5 * 60),
            idle_limit: Duration::from_secs(4 * 60),
            ..Config::default()
        }
    );
    assert_eq!(
        Settings::default().schedule(),
        Config {
            long_break: Some(LongBreak {
                after: 4,
                duration: Duration::from_secs(10 * 60),
            }),
            active_hours: ActiveHours {
                start: 8 * 60,
                end: 24 * 60,
                days: [true; 7],
            },
            ..Config::default()
        }
    );
}

#[test]
fn long_breaks_default_to_ten_minutes_after_four_short_breaks() {
    let s = parse("").unwrap();
    assert!(s.breaks.long_breaks);
    assert_eq!(s.breaks.long_break_after, 4);
    assert_eq!(s.breaks.long_break_time, 10);
}

#[test]
fn long_break_keys_use_the_settings_names() {
    let s = parse("[breaks]\nlong_breaks = false\nlong_break_after = 6\nlong_break_time = 15\n")
        .unwrap();
    assert!(!s.breaks.long_breaks);
    assert_eq!(s.breaks.long_break_after, 6);
    assert_eq!(s.breaks.long_break_time, 15);
    assert_eq!(s.schedule().long_break, None, "the switch turns them off");
}

#[test]
fn long_break_values_have_limits() {
    let e = parse("[breaks]\nlong_break_after = 9\n").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert_eq!(e.message, "long_break_after must be 2 to 8 breaks, not 9");
    let e = parse("[breaks]\nlong_break_time = 4\n").unwrap_err();
    assert_eq!(e.message, "long_break_time must be 5 to 20 minutes, not 4");
}

#[test]
fn active_hours_default_to_8_until_midnight_every_day() {
    let s = parse("").unwrap();
    assert_eq!(s.active_hours.start_time, 8 * 60);
    assert_eq!(s.active_hours.end_time, 24 * 60);
    assert_eq!(s.active_hours.active_days, [true; 7]);
}

#[test]
fn active_hours_are_local_times_and_day_names() {
    let src = "[active_hours]\nstart_time = \"07:30\"\nend_time = \"18:00\"\nactive_days = [\"mon\", \"Tue\", \"fri\"]\n";
    let s = parse(src).unwrap();
    assert_eq!(s.active_hours.start_time, 7 * 60 + 30);
    assert_eq!(s.active_hours.end_time, 18 * 60);
    assert_eq!(
        s.active_hours.active_days,
        [true, true, false, false, true, false, false]
    );
    let hours = s.schedule().active_hours;
    assert_eq!((hours.start, hours.end), (450, 1080));
}

#[test]
fn a_bad_time_names_its_line() {
    let e = parse("[active_hours]\nstart_time = \"8 am\"\n").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert_eq!(
        e.message,
        "start_time must be a time from 00:00 to 23:59, like \"08:00\", not \"8 am\""
    );
    for bad in ["24:00", "12:60", "-1:00", "7"] {
        assert!(
            parse(&format!("active_hours.start_time = \"{bad}\"")).is_err(),
            "{bad}"
        );
    }
    let e = parse("active_hours.end_time = \"00:00\"").unwrap_err();
    assert_eq!(
        e.message,
        "end_time must be a time from 00:01 to 24:00, like \"18:00\", not \"00:00\""
    );
    assert!(parse("active_hours.end_time = \"24:00\"").is_ok());
    assert!(parse("active_hours.start_time = \"9:05\"").is_ok());
}

#[test]
fn end_time_must_be_after_start_time() {
    let e = parse("[active_hours]\nstart_time = \"18:00\"\nend_time = \"09:00\"\n").unwrap_err();
    assert_eq!(e.line, Some(3));
    assert_eq!(
        e.message,
        "end_time must be later than start_time (18:00), not 09:00"
    );
}

#[test]
fn an_unknown_day_names_its_line_and_column() {
    let e = parse("[active_hours]\nactive_days = [\"mon\", \"funday\"]\n").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert_eq!(e.column, Some(23));
    assert_eq!(
        e.message,
        "active_days takes mon, tue, wed, thu, fri, sat, sun, not \"funday\""
    );
}

#[test]
fn no_active_days_is_allowed() {
    let s = parse("active_hours.active_days = []").unwrap();
    assert_eq!(s.active_hours.active_days, [false; 7]);
}

#[test]
fn the_new_sections_read_back_the_same() {
    let mut s = Settings::default();
    s.breaks.long_breaks = false;
    s.breaks.long_break_after = 3;
    s.breaks.long_break_time = 20;
    s.active_hours.start_time = 9 * 60 + 15;
    s.active_hours.end_time = 17 * 60;
    s.active_hours.active_days = [true, true, true, true, true, false, false];
    let text = encode(&s);
    assert!(text.contains("[active_hours]\n"), "{text}");
    assert!(text.contains("start_time = \"09:15\"\n"), "{text}");
    assert!(text.contains("end_time = \"17:00\"\n"), "{text}");
    assert!(
        text.contains("active_days = [\"mon\", \"tue\", \"wed\", \"thu\", \"fri\"]\n"),
        "{text}"
    );
    assert!(text.contains("long_breaks = false\n"), "{text}");
    assert_eq!(parse(&text), Ok(s));
}

#[test]
fn validate_checks_the_new_values() {
    let mut s = Settings::default();
    s.active_hours.start_time = 10 * 60;
    s.active_hours.end_time = 10 * 60;
    assert!(s.validate().is_err());
    let mut s = Settings::default();
    s.breaks.long_break_after = 1;
    assert!(s.validate().is_err());
    let mut s = Settings::default();
    s.active_hours.end_time = 24 * 60 + 1;
    assert!(s.validate().is_err());
}

#[test]
fn start_at_login_is_on_by_default_and_has_a_key() {
    assert!(Settings::default().general.start_at_login);
    assert!(parse("").unwrap().general.start_at_login);
    let s = parse("[general]\nstart_at_login = false\n").unwrap();
    assert!(!s.general.start_at_login);
    let mut off = Settings::default();
    off.general.start_at_login = false;
    let text = encode(&off);
    assert!(text.contains("start_at_login = false\n"), "{text}");
    assert_eq!(parse(&text), Ok(off));
}

#[test]
fn first_run_presets_are_30_2_then_45_5_then_60_5() {
    let got: Vec<(u32, u32, bool)> = PRESETS
        .iter()
        .map(|p| (p.sitting_time, p.break_time, p.recommended))
        .collect();
    assert_eq!(got, vec![(30, 2, true), (45, 5, false), (60, 5, false)]);
}

#[test]
fn choosing_a_preset_sets_sitting_and_break_time_only() {
    let mut s = Settings::default();
    s.breaks.idle_time = 7;
    s.general.check_for_updates = false;
    let chosen = PRESETS[2].apply(s.clone());
    assert_eq!(chosen.breaks.sitting_time, 60);
    assert_eq!(chosen.breaks.break_time, 5);
    assert_eq!(chosen.breaks.idle_time, 7);
    assert!(!chosen.general.check_for_updates);
    assert_eq!(chosen.validate(), Ok(()));
    assert_eq!(Preset::matching(&chosen).map(|p| p.sitting_time), Some(60));
    s.breaks.sitting_time = 35;
    assert_eq!(Preset::matching(&s), None);
}

#[test]
fn the_warning_is_on_by_default_and_can_be_turned_off() {
    let s = parse("").unwrap();
    assert!(s.breaks.warn_before_break);
    assert_eq!(s.schedule().warning, Some(Duration::from_secs(60)));
    let off = parse("[breaks]\nwarn_before_break = false\n").unwrap();
    assert!(!off.breaks.warn_before_break);
    assert_eq!(off.schedule().warning, None);
    let text = encode(&off);
    assert!(text.contains("warn_before_break = false"), "{text}");
    assert_eq!(parse(&text).unwrap(), off);
}
