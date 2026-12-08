//! The data file model: today's counts, JSON encoding, schema migrations.

use sitless_core::Outcome;
use sitless_core::data::{self, Day, DayStats, DecodeError, History, Progress, SCHEMA_VERSION};

fn day(s: &str) -> Day {
    s.parse().expect("valid day")
}

#[test]
fn recording_outcomes_counts_them_per_day() {
    let mut h = History::default();
    h.record(day("2026-12-08"), Outcome::Taken);
    h.record(day("2026-12-08"), Outcome::Taken);
    h.record(day("2026-12-08"), Outcome::Skipped);
    h.record(day("2026-12-09"), Outcome::Taken);
    assert_eq!(
        h.day(day("2026-12-08")),
        DayStats {
            breaks_taken: 2,
            breaks_skipped: 1,
            ..DayStats::default()
        }
    );
    assert_eq!(
        h.day(day("2026-12-09")),
        DayStats {
            breaks_taken: 1,
            breaks_skipped: 0,
            ..DayStats::default()
        }
    );
    assert_eq!(h.day(day("2026-12-10")), DayStats::default());
}

#[test]
fn deleting_all_data_removes_breaks_sitting_time_and_pain_but_not_the_first_run() {
    let mut h = History::default();
    h.mark_first_run_done();
    h.record(day("2026-12-08"), Outcome::Taken);
    h.record(day("2026-11-02"), Outcome::Skipped);
    h.add_sitting(day("2026-12-08"), std::time::Duration::from_secs(600));
    h.answer_pain(day("2026-12-08"), data::PainAnswer::Score(4));
    h.delete_all_data();
    assert_eq!(h.day(day("2026-12-08")), DayStats::default());
    assert_eq!(h.day(day("2026-11-02")), DayStats::default());
    assert!(h.first_run_done());
    // The check-in is asked again after the next break.
    h.record(day("2026-12-08"), Outcome::Taken);
    assert!(h.should_ask_pain(day("2026-12-08")));
}

#[test]
fn encoded_history_decodes_to_the_same_history() {
    let mut h = History::default();
    h.record(day("2026-12-08"), Outcome::Taken);
    h.record(day("2026-01-31"), Outcome::Skipped);
    let bytes = data::encode(&h);
    assert_eq!(data::decode(&bytes), Ok(h));
}

#[test]
fn encoded_file_is_readable_json_with_a_schema_version() {
    let mut h = History::default();
    h.record(day("2026-12-08"), Outcome::Taken);
    let json: serde_json::Value = serde_json::from_slice(&data::encode(&h)).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "schema_version": 3,
            "days": { "2026-12-08": { "breaks_taken": 1, "breaks_skipped": 0, "sitting_secs": 0 } },
            "progress": { "next_exercise": 0, "breaks_since_long_break": 0 }
        })
    );
    assert_eq!(SCHEMA_VERSION, 3);
}

#[test]
fn the_exercise_and_long_break_progress_survive_a_restart() {
    let mut h = History::default();
    let progress = Progress {
        next_exercise: 3,
        breaks_since_long_break: 2,
    };
    h.set_progress(progress);
    let again = data::decode(&data::encode(&h)).unwrap();
    assert_eq!(again.progress(), progress);
}

#[test]
fn a_version_2_file_is_migrated_to_version_3_with_progress_from_the_start() {
    let src = br#"{ "schema_version": 2, "days": { "2026-12-08": { "breaks_taken": 5 } }, "first_run_done": true }"#;
    let h = data::decode(src).unwrap();
    assert_eq!(h.progress(), Progress::default());
    assert_eq!(h.day(day("2026-12-08")).breaks_taken, 5);
    assert!(h.first_run_done());
    let json: serde_json::Value = serde_json::from_slice(&data::encode(&h)).unwrap();
    assert_eq!(json["schema_version"], 3);
    assert_eq!(
        json["progress"],
        serde_json::json!({ "next_exercise": 0, "breaks_since_long_break": 0 })
    );
    // The migration step itself writes the progress a version 2 file lacks.
    let v3 = data::migrate(
        serde_json::json!({ "schema_version": 2, "days": {} }),
        data::MIGRATIONS,
    )
    .unwrap();
    assert_eq!(
        v3,
        serde_json::json!({
            "schema_version": 3,
            "days": {},
            "progress": { "next_exercise": 0, "breaks_since_long_break": 0 }
        })
    );
}

#[test]
fn a_file_without_schema_version_is_migrated_from_version_0() {
    // Version 0: an unversioned file that only had "days".
    let src = br#"{ "days": { "2026-12-08": { "breaks_taken": 3 } } }"#;
    let h = data::decode(src).unwrap();
    assert_eq!(
        h.day(day("2026-12-08")),
        DayStats {
            breaks_taken: 3,
            breaks_skipped: 0,
            ..DayStats::default()
        }
    );
    let json: serde_json::Value = serde_json::from_slice(&data::encode(&h)).unwrap();
    assert_eq!(json["schema_version"], 3);
}

#[test]
fn migrations_run_in_order_from_the_file_version_to_the_current_one() {
    use serde_json::{Value, json};
    fn first(mut v: Value) -> Value {
        v["trail"].as_array_mut().unwrap().push(json!("0->1"));
        v
    }
    fn second(mut v: Value) -> Value {
        v["trail"].as_array_mut().unwrap().push(json!("1->2"));
        v
    }
    let chain: &[data::Migration] = &[first, second];
    let from_0 = data::migrate(json!({ "trail": [] }), chain).unwrap();
    assert_eq!(
        from_0,
        json!({ "schema_version": 2, "trail": ["0->1", "1->2"] })
    );
    let from_1 = data::migrate(json!({ "schema_version": 1, "trail": [] }), chain).unwrap();
    assert_eq!(from_1, json!({ "schema_version": 2, "trail": ["1->2"] }));
    let current = data::migrate(json!({ "schema_version": 2, "trail": [] }), chain).unwrap();
    assert_eq!(current, json!({ "schema_version": 2, "trail": [] }));
    assert_eq!(
        data::migrate(json!({ "schema_version": 3 }), chain),
        Err(DecodeError::TooNew {
            found: 3,
            supported: 2
        })
    );
}

#[test]
fn a_file_from_a_newer_version_is_refused() {
    let src = br#"{ "schema_version": 99, "days": {} }"#;
    assert_eq!(
        data::decode(src),
        Err(DecodeError::TooNew {
            found: 99,
            supported: SCHEMA_VERSION
        })
    );
}

#[test]
fn broken_files_are_errors_not_panics() {
    for src in [
        &b""[..],
        b"{",
        b"[]",
        b"null",
        br#"{ "schema_version": "one" }"#,
        br#"{ "schema_version": -1 }"#,
        br#"{ "schema_version": 1, "days": { "2026-13-01": {} } }"#,
        br#"{ "schema_version": 1, "days": { "2026-02-29": {} } }"#,
        br#"{ "schema_version": 1, "days": { "today": {} } }"#,
        br#"{ "schema_version": 1, "days": [] }"#,
    ] {
        let result = data::decode(src);
        assert!(result.is_err(), "{}", String::from_utf8_lossy(src));
        assert!(!result.unwrap_err().to_string().is_empty());
    }
}

#[test]
fn missing_fields_default_to_zero() {
    let src = br#"{ "schema_version": 1, "days": { "2024-02-29": {} } }"#;
    assert_eq!(
        data::decode(src).unwrap().day(day("2024-02-29")),
        DayStats::default()
    );
    let src = br#"{ "schema_version": 1 }"#;
    assert_eq!(data::decode(src).unwrap(), History::default());
}

#[test]
fn the_first_run_screen_is_shown_until_it_is_done() {
    let src = br#"{ "schema_version": 2, "days": {} }"#;
    assert!(!data::decode(src).unwrap().first_run_done());
    assert!(!History::default().first_run_done());

    let mut h = History::default();
    h.mark_first_run_done();
    assert!(h.first_run_done());
    let back = data::decode(&data::encode(&h)).unwrap();
    assert!(back.first_run_done());
    assert_eq!(back, h);
}

#[test]
fn days_parse_and_print_as_iso_dates() {
    assert_eq!(day("2026-03-07").to_string(), "2026-03-07");
    assert_eq!(Day::new(2026, 3, 7), Some(day("2026-03-07")));
    assert_eq!(Day::new(2026, 4, 31), None);
    assert_eq!(Day::new(2100, 2, 29), None);
    assert_eq!(Day::new(2000, 2, 29), Some(day("2000-02-29")));
    assert_eq!(Day::new(10000, 1, 1), None);
    for bad in [
        "2026-3-7",
        "26-03-07",
        "2026/03/07",
        "2026-00-01",
        "2026-01-32",
        "x",
        "+026-01-01",
    ] {
        assert!(bad.parse::<Day>().is_err(), "{bad}");
    }
}

#[test]
fn days_order_by_date() {
    assert!(day("2025-12-31") < day("2026-01-01"));
    assert!(day("2026-01-31") < day("2026-02-01"));
}

#[test]
fn counts_saturate_instead_of_overflowing() {
    let src = format!(
        r#"{{ "schema_version": 1, "days": {{ "2026-12-08": {{ "breaks_taken": {} }} }} }}"#,
        u32::MAX
    );
    let mut h = data::decode(src.as_bytes()).unwrap();
    h.record(day("2026-12-08"), Outcome::Taken);
    assert_eq!(h.day(day("2026-12-08")).breaks_taken, u32::MAX);
}

#[test]
fn a_snoozed_break_is_not_counted_because_it_comes_back() {
    let mut h = History::default();
    h.record(day("2026-12-08"), Outcome::Snoozed);
    assert_eq!(h, History::default());
}

mod properties {
    use super::*;
    use proptest::prelude::*;

    fn arb_day() -> impl Strategy<Value = Day> {
        (0u16..=9999, 1u8..=12, 1u8..=31)
            .prop_filter_map("valid date", |(y, m, d)| Day::new(y, m, d))
    }

    fn outcome(taken: bool) -> Outcome {
        if taken {
            Outcome::Taken
        } else {
            Outcome::Skipped
        }
    }

    fn arb_history() -> impl Strategy<Value = History> {
        prop::collection::vec((arb_day(), any::<bool>()), 0..200).prop_map(|records| {
            let mut h = History::default();
            for (d, taken) in records {
                h.record(d, outcome(taken));
            }
            h
        })
    }

    proptest! {
        #[test]
        fn encode_then_decode_round_trips(h in arb_history()) {
            prop_assert_eq!(data::decode(&data::encode(&h)), Ok(h));
        }

        #[test]
        fn a_day_round_trips_through_its_text(d in arb_day()) {
            prop_assert_eq!(d.to_string().parse::<Day>(), Ok(d));
        }

        #[test]
        fn recording_adds_exactly_one_to_one_counter(
            h in arb_history(), d in arb_day(), taken in any::<bool>()
        ) {
            let before = h.day(d);
            let mut h = h;
            h.record(d, outcome(taken));
            let after = h.day(d);
            let added = (
                after.breaks_taken - before.breaks_taken,
                after.breaks_skipped - before.breaks_skipped,
            );
            prop_assert_eq!(added, if taken { (1, 0) } else { (0, 1) });
        }

        #[test]
        fn decode_never_panics_on_any_bytes(bytes in prop::collection::vec(any::<u8>(), 0..256)) {
            let _ = data::decode(&bytes);
        }

        #[test]
        fn decode_never_panics_on_json_like_text(
            src in r#"\{ ?("schema_version": ?-?[0-9]{1,3},? ?)?("days": ?\{("[0-9]{4}-[0-9]{2}-[0-9]{2}": ?\{("breaks_(taken|skipped)": ?[0-9]{1,11})?\},?)*\})?\}"#
        ) {
            let _ = data::decode(src.as_bytes());
        }
    }
}
