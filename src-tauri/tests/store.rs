//! The data file on disk: load, record, atomic save, crash safety.

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

use sitless_core::Outcome;
use sitless_core::data::{Day, DayStats, PainAnswer, Progress};
use sitless_lib::store::{self, Store};

fn day(s: &str) -> Day {
    s.parse().unwrap()
}

#[test]
fn a_missing_file_opens_as_empty_history() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("data.json"));
    assert_eq!(store.today(day("2026-12-08")), DayStats::default());
    assert!(store.problem().is_none());
}

#[test]
fn finishing_the_first_run_is_saved_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let mut store = Store::open(path.clone());
    assert!(!store.first_run_done());
    store.finish_first_run().unwrap();
    assert!(store.first_run_done());
    drop(store);
    assert!(Store::open(path).first_run_done());
}

#[test]
fn delete_all_data_is_saved_at_once_and_keeps_the_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let mut store = Store::open(path.clone());
    store.finish_first_run().unwrap();
    store.record(day("2026-12-08"), Outcome::Taken).unwrap();
    store
        .answer_pain(day("2026-12-08"), PainAnswer::Score(6))
        .unwrap();
    store.delete_all_data().unwrap();
    assert_eq!(store.today(day("2026-12-08")), DayStats::default());
    drop(store);
    let reopened = Store::open(path);
    assert_eq!(reopened.today(day("2026-12-08")), DayStats::default());
    assert!(reopened.first_run_done());
}

#[test]
fn recorded_breaks_survive_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let mut store = Store::open(path.clone());
    store.record(day("2026-12-08"), Outcome::Taken).unwrap();
    store.record(day("2026-12-08"), Outcome::Skipped).unwrap();
    store.record(day("2026-12-08"), Outcome::Taken).unwrap();
    drop(store);

    let reopened = Store::open(path.clone());
    assert_eq!(
        reopened.today(day("2026-12-08")),
        DayStats {
            breaks_taken: 2,
            breaks_skipped: 1,
            ..DayStats::default()
        }
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schema_version\": 3"), "{text}");
}

#[test]
fn pain_answers_are_saved_at_once_and_asked_once_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let mut store = Store::open(path.clone());
    let d = day("2026-12-08");
    store.record(d, Outcome::Taken).unwrap();
    assert!(store.should_ask_pain(d));
    store.answer_pain(d, PainAnswer::Score(6)).unwrap();
    let reopened = Store::open(path);
    assert!(!reopened.should_ask_pain(d));
    assert_eq!(reopened.today(d).pain, Some(6));
}

#[test]
fn sitting_time_is_kept_in_memory_until_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let mut store = Store::open(path.clone());
    let d = day("2026-12-08");
    store.add_sitting(d, Duration::from_secs(120));
    assert_eq!(store.today(d).sitting_secs, 120);
    assert!(!path.exists(), "adding sitting time does not write");
    store.save().unwrap();
    assert_eq!(Store::open(path).today(d).sitting_secs, 120);
}

#[test]
fn days_ending_reads_the_range_for_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path().join("data.json"));
    store.record(day("2026-12-07"), Outcome::Taken).unwrap();
    let days = store.days_ending(day("2026-12-08"), 7);
    assert_eq!(days.len(), 7);
    assert_eq!(days[5], (day("2026-12-07"), store.today(day("2026-12-07"))));
}

#[test]
fn the_data_folder_is_created_when_missing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not").join("yet").join("data.json");
    let mut store = Store::open(path.clone());
    store.record(day("2026-12-08"), Outcome::Taken).unwrap();
    assert_eq!(Store::open(path).today(day("2026-12-08")).breaks_taken, 1);
}

#[test]
fn an_old_unversioned_file_is_migrated_and_rewritten_at_the_current_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    fs::write(
        &path,
        r#"{ "days": { "2026-12-08": { "breaks_taken": 4 } } }"#,
    )
    .unwrap();
    let mut store = Store::open(path.clone());
    assert_eq!(store.today(day("2026-12-08")).breaks_taken, 4);
    store.record(day("2026-12-08"), Outcome::Taken).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schema_version\": 3"), "{text}");
    assert!(text.contains("\"breaks_taken\": 5"), "{text}");
}

#[test]
fn a_corrupt_file_is_kept_aside_and_a_fresh_one_started() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    fs::write(&path, "{ not json").unwrap();
    let mut store = Store::open(path.clone());
    assert!(store.problem().unwrap().contains("invalid data file"));
    assert_eq!(store.today(day("2026-12-08")), DayStats::default());
    store.record(day("2026-12-08"), Outcome::Taken).unwrap();

    let kept: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("data.json.corrupt-"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        fs::read_to_string(dir.path().join(&kept[0])).unwrap(),
        "{ not json"
    );
}

#[test]
fn a_file_from_a_newer_sitless_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let newer = r#"{ "schema_version": 99, "days": {} }"#;
    fs::write(&path, newer).unwrap();
    let mut store = Store::open(path.clone());
    assert!(store.problem().unwrap().contains("schema_version 99"));
    assert!(store.record(day("2026-12-08"), Outcome::Taken).is_err());
    // Still counted for this session, but the newer file is untouched.
    assert_eq!(store.today(day("2026-12-08")).breaks_taken, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), newer);
}

#[test]
fn leftover_temp_files_from_a_crash_are_removed_on_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let leftover = dir.path().join(".data.json.abc123.tmp");
    fs::write(&leftover, "{ half").unwrap();
    let unrelated = dir.path().join("notes.tmp");
    fs::write(&unrelated, "keep").unwrap();
    Store::open(path);
    assert!(!leftover.exists());
    assert!(unrelated.exists());
}

#[test]
fn write_atomic_replaces_the_whole_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    store::write_atomic(&path, b"a much longer first version").unwrap();
    store::write_atomic(&path, b"short").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"short");
    let names: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(names.len(), 1, "no temp files left behind");
}

// ---- Crash safety: kill a writer process mid-write, then reload. ----

const CHILD_ENV: &str = "SITLESS_TEST_CHILD_WRITER";
const TODAY: &str = "2026-12-08";

/// Runs only as the child: records a taken break and saves, forever,
/// printing each count once its save has returned.
#[test]
fn child_writer() {
    let Ok(path) = std::env::var(CHILD_ENV) else {
        return;
    };
    let mut store = Store::open(path.into());
    loop {
        store.record(day(TODAY), Outcome::Taken).unwrap();
        println!("saved {}", store.today(day(TODAY)).breaks_taken);
    }
}

#[test]
fn killing_a_writer_mid_write_never_loses_saved_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let exe = std::env::current_exe().unwrap();
    let mut confirmed = 0u32;
    for round in 0..200u64 {
        let mut child = Command::new(&exe)
            .args(["--exact", "child_writer", "--nocapture", "--test-threads=1"])
            .env(CHILD_ENV, &path)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        // Wait until the child is writing, then kill it 1-50 ms later.
        let first = lines.find_map(|l| l.unwrap().strip_prefix("saved ").map(str::to_owned));
        assert!(first.is_some(), "child never saved");
        std::thread::sleep(Duration::from_millis(1 + (round * 37) % 50));
        child.kill().unwrap();
        child.wait().unwrap();
        for line in lines {
            if let Some(n) = line.unwrap().strip_prefix("saved ") {
                confirmed = n.parse().unwrap();
            }
        }
        if let Some(n) = first {
            confirmed = confirmed.max(n.parse().unwrap());
        }

        let reopened = Store::open(path.clone());
        assert!(
            reopened.problem().is_none(),
            "round {round}: {:?}",
            reopened.problem()
        );
        let on_disk = reopened.today(day(TODAY)).breaks_taken;
        // Every confirmed save is on disk; at most one more save was in
        // flight when the kill landed.
        assert!(
            on_disk == confirmed || on_disk == confirmed + 1,
            "round {round}: confirmed {confirmed}, on disk {on_disk}"
        );
        confirmed = on_disk;
    }
    assert!(confirmed >= 200);
}

#[test]
fn persist_saves_counted_breaks_and_the_progress_for_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    let mut store = Store::open(path.clone());
    store.count(day("2026-12-08"), Outcome::Taken);
    let progress = Progress {
        next_exercise: 4,
        breaks_since_long_break: 3,
    };
    store.persist(progress).unwrap();
    drop(store);
    let reopened = Store::open(path);
    assert_eq!(reopened.progress(), progress);
    assert_eq!(reopened.today(day("2026-12-08")).breaks_taken, 1);
}
