//! Daily pain check-in and the per-day history the History window reads.

use std::time::Duration;

use sitless_core::Outcome;
use sitless_core::data::{self, Day, History, PainAnswer};

fn day(s: &str) -> Day {
    s.parse().expect("valid day")
}

#[test]
fn asks_after_the_first_taken_break_of_the_day() {
    let mut h = History::default();
    let d = day("2026-12-08");
    assert!(!h.should_ask_pain(d), "no break yet");
    h.record(d, Outcome::Skipped);
    assert!(
        !h.should_ask_pain(d),
        "a skipped break is not a completed break"
    );
    h.record(d, Outcome::Taken);
    assert!(h.should_ask_pain(d));
}

#[test]
fn a_score_or_not_today_ends_the_question_for_that_day_only() {
    let mut h = History::default();
    let (mon, tue, wed) = (day("2026-12-07"), day("2026-12-08"), day("2026-12-09"));
    for d in [mon, tue, wed] {
        h.record(d, Outcome::Taken);
    }
    h.answer_pain(mon, PainAnswer::Score(4));
    h.answer_pain(tue, PainAnswer::NotToday);
    assert!(!h.should_ask_pain(mon));
    assert!(!h.should_ask_pain(tue));
    assert!(h.should_ask_pain(wed), "a new local day asks again");
    assert_eq!(h.day(mon).pain, Some(4));
    assert_eq!(h.day(tue).pain, None);
}

#[test]
fn one_entry_per_day_the_first_answer_wins() {
    let mut h = History::default();
    let d = day("2026-12-08");
    h.record(d, Outcome::Taken);
    h.answer_pain(d, PainAnswer::Score(7));
    h.answer_pain(d, PainAnswer::Score(2));
    h.answer_pain(d, PainAnswer::NotToday);
    assert_eq!(h.day(d).pain, Some(7));
}

#[test]
fn scores_above_ten_are_kept_at_ten() {
    let mut h = History::default();
    let d = day("2026-12-08");
    h.answer_pain(d, PainAnswer::Score(42));
    assert_eq!(h.day(d).pain, Some(10));
}

#[test]
fn sitting_time_adds_up_per_day() {
    let mut h = History::default();
    let d = day("2026-12-08");
    h.add_sitting(d, Duration::from_secs(90));
    h.add_sitting(d, Duration::from_millis(1500));
    h.add_sitting(day("2026-12-09"), Duration::from_secs(5));
    assert_eq!(h.day(d).sitting_secs, 91);
    assert_eq!(h.day(day("2026-12-09")).sitting_secs, 5);
}

#[test]
fn pain_and_sitting_survive_a_save_and_load() {
    let mut h = History::default();
    let d = day("2026-12-08");
    h.record(d, Outcome::Taken);
    h.add_sitting(d, Duration::from_secs(3600));
    h.answer_pain(d, PainAnswer::Score(3));
    h.answer_pain(day("2026-12-09"), PainAnswer::NotToday);
    let back = data::decode(&data::encode(&h)).unwrap();
    assert_eq!(back, h);
    assert!(!back.should_ask_pain(day("2026-12-09")));
}

#[test]
fn a_version_1_file_loads_with_no_pain_and_no_sitting_time() {
    let src = br#"{ "schema_version": 1, "days": { "2026-12-08": { "breaks_taken": 2 } } }"#;
    let h = data::decode(src).unwrap();
    let stats = h.day(day("2026-12-08"));
    assert_eq!(
        (stats.breaks_taken, stats.sitting_secs, stats.pain),
        (2, 0, None)
    );
    assert!(h.should_ask_pain(day("2026-12-08")));
}

#[test]
fn days_ending_lists_every_day_in_the_range_with_zeros_for_gaps() {
    let mut h = History::default();
    h.record(day("2026-12-07"), Outcome::Taken);
    h.record(day("2026-12-01"), Outcome::Taken);
    let list = h.days_ending(day("2026-12-08"), 3);
    let dates: Vec<String> = list.iter().map(|(d, _)| d.to_string()).collect();
    assert_eq!(dates, ["2026-12-06", "2026-12-07", "2026-12-08"]);
    assert_eq!(list[1].1.breaks_taken, 1);
    assert_eq!(list[0].1.breaks_taken, 0);
    let across_year = h.days_ending(day("2026-01-01"), 2);
    assert_eq!(across_year[0].0, day("2025-12-31"));
    let leap = h.days_ending(day("2024-03-01"), 2);
    assert_eq!(leap[0].0, day("2024-02-29"));
    let not_leap = h.days_ending(day("2100-03-01"), 2);
    assert_eq!(not_leap[0].0, day("2100-02-28"));
    assert!(h.days_ending(day("0000-01-01"), 5).len() == 1);
}

mod properties {
    use super::*;
    use proptest::prelude::*;

    #[derive(Clone, Debug)]
    enum Op {
        Break(u8, bool),
        Answer(u8, Option<u8>),
        Sit(u8, u32),
    }

    /// Ops on 5 consecutive days in December 2026.
    fn arb_ops() -> impl Strategy<Value = Vec<Op>> {
        let op = prop_oneof![
            (0u8..5, any::<bool>()).prop_map(|(d, t)| Op::Break(d, t)),
            (0u8..5, prop::option::of(0u8..=20)).prop_map(|(d, s)| Op::Answer(d, s)),
            (0u8..5, 0u32..100_000).prop_map(|(d, s)| Op::Sit(d, s)),
        ];
        prop::collection::vec(op, 0..100)
    }

    fn dec(n: u8) -> Day {
        Day::new(2026, 12, 1 + n).unwrap()
    }

    fn arb_day() -> impl Strategy<Value = Day> {
        (0u16..=9999, 1u8..=12, 1u8..=31)
            .prop_filter_map("valid date", |(y, m, d)| Day::new(y, m, d))
    }

    proptest! {
        /// Asked iff the day has a taken break and no answer yet; the
        /// stored score is the first one given, within 0..=10.
        #[test]
        fn pain_rules_hold_for_any_sequence(ops in arb_ops()) {
            let mut h = History::default();
            let mut taken = [false; 5];
            let mut first: [Option<Option<u8>>; 5] = [None; 5];
            for op in ops {
                match op {
                    Op::Break(d, t) => {
                        h.record(dec(d), if t { Outcome::Taken } else { Outcome::Skipped });
                        taken[d as usize] |= t;
                    }
                    Op::Answer(d, s) => {
                        let a = s.map_or(PainAnswer::NotToday, PainAnswer::Score);
                        h.answer_pain(dec(d), a);
                        first[d as usize].get_or_insert(s);
                    }
                    Op::Sit(d, s) => h.add_sitting(dec(d), Duration::from_secs(s.into())),
                }
                for i in 0..5u8 {
                    let idx = i as usize;
                    prop_assert_eq!(
                        h.should_ask_pain(dec(i)),
                        taken[idx] && first[idx].is_none()
                    );
                    prop_assert_eq!(h.day(dec(i)).pain, first[idx].flatten().map(|s| s.min(10)));
                }
            }
            prop_assert_eq!(data::decode(&data::encode(&h)), Ok(h));
        }

        /// `days_ending` gives consecutive, increasing days ending on `end`.
        #[test]
        fn days_ending_is_consecutive(end in arb_day(), n in 1usize..40) {
            let list = History::default().days_ending(end, n);
            prop_assert!(!list.is_empty() && list.len() <= n);
            prop_assert_eq!(list.last().unwrap().0, end);
            for pair in list.windows(2) {
                prop_assert!(pair[0].0 < pair[1].0);
                prop_assert_eq!(pair[0].0.next(), Some(pair[1].0));
            }
        }
    }
}
