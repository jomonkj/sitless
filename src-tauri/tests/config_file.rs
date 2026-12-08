//! `config.toml` on disk: first run, hand edits, bad edits, save, import, export.

use std::fs;

use sitless_core::settings::{ExerciseSetting, Reload, Settings};
use sitless_lib::config_file::ConfigFile;

fn with_sitting(minutes: u32) -> Settings {
    let mut s = Settings::default();
    s.breaks.sitting_time = minutes;
    s
}

#[test]
fn first_run_writes_a_commented_default_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let file = ConfigFile::open(path.clone());
    assert_eq!(*file.settings(), Settings::default());
    assert_eq!(file.error(), None);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("sitting_time = 30"));
    assert!(text.starts_with("# Sitless settings"));
}

#[test]
fn an_existing_file_is_read_and_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let text = "# mine\n[breaks]\nsitting_time = 60\n";
    fs::write(&path, text).unwrap();
    let file = ConfigFile::open(path.clone());
    assert_eq!(*file.settings(), with_sitting(60));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_bad_file_at_start_uses_defaults_reports_the_line_and_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[breaks]\nsitting_time = 7\n").unwrap();
    let file = ConfigFile::open(path.clone());
    assert_eq!(*file.settings(), Settings::default());
    assert_eq!(file.error().and_then(|e| e.line), Some(2));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[breaks]\nsitting_time = 7\n"
    );
}

#[test]
fn hand_edits_reload_and_bad_edits_keep_the_last_good_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());

    fs::write(&path, "breaks.sitting_time = 45\n").unwrap();
    assert_eq!(file.reload(), Reload::Changed(with_sitting(45)));

    fs::write(&path, "breaks.sitting_time = 45\nbreaks.oops = 1\n").unwrap();
    let Reload::Rejected(e) = file.reload() else {
        panic!("bad file accepted")
    };
    assert_eq!(e.line, Some(2));
    assert_eq!(*file.settings(), with_sitting(45));

    // Nothing new on disk: nothing to do.
    fs::write(&path, "breaks.sitting_time = 45\n").unwrap();
    assert_eq!(file.reload(), Reload::Unchanged);
    assert_eq!(file.error(), None);
    assert_eq!(file.reload(), Reload::Unchanged);
}

#[test]
fn a_deleted_file_keeps_the_settings_and_is_written_again_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    fs::remove_file(&path).unwrap();
    assert_eq!(file.reload(), Reload::Unchanged);
    file.save(with_sitting(20)).unwrap();
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("sitting_time = 20")
    );
}

#[test]
fn save_writes_the_file_and_a_reload_of_our_own_write_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    file.save(with_sitting(50)).unwrap();
    assert_eq!(*file.settings(), with_sitting(50));
    assert_eq!(file.reload(), Reload::Unchanged);
    let reopened = ConfigFile::open(path);
    assert_eq!(*reopened.settings(), with_sitting(50));
}

#[test]
fn a_settings_save_keeps_the_users_comments_and_key_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mine = "# My own notes about Sitless.\n\n\
                [general]\n\
                check_for_updates = false # no network at work\n\n\
                # 45 minutes, my physio said.\n\
                [breaks]\n\
                sitting_time = 45\n\
                break_time = 3 # short ones\n";
    fs::write(&path, mine).unwrap();
    let mut file = ConfigFile::open(path.clone());
    let mut s = file.settings().clone();
    s.breaks.break_time = 5;
    s.sound_and_keys.volume = 40;
    file.save(s.clone()).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    for kept in [
        "# My own notes about Sitless.\n\n[general]\n",
        "check_for_updates = false # no network at work\n",
        "# 45 minutes, my physio said.\n[breaks]\nsitting_time = 45\n",
        "break_time = 5 # short ones\n",
    ] {
        assert!(text.contains(kept), "lost {kept:?} in:\n{text}");
    }
    assert!(text.contains("volume = 40"), "{text}");
    assert_eq!(*ConfigFile::open(path).settings(), s);
}

#[test]
fn save_refuses_values_out_of_range() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    let before = fs::read_to_string(&path).unwrap();
    let err = file.save(with_sitting(91)).unwrap_err();
    assert!(err.contains("sitting_time"), "{err}");
    assert_eq!(*file.settings(), Settings::default());
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn export_writes_the_settings_and_import_reads_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = ConfigFile::open(dir.path().join("config.toml"));
    file.save(with_sitting(70)).unwrap();
    let exported = dir.path().join("export").join("sitless-settings.toml");
    file.export(&exported).unwrap();

    let other_dir = tempfile::tempdir().unwrap();
    let mut other = ConfigFile::open(other_dir.path().join("config.toml"));
    assert_eq!(other.import(&exported), Ok(with_sitting(70)));
    assert_eq!(*other.settings(), with_sitting(70));
    let reopened = ConfigFile::open(other_dir.path().join("config.toml"));
    assert_eq!(*reopened.settings(), with_sitting(70));
}

#[test]
fn importing_a_bad_file_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    let before = fs::read_to_string(&path).unwrap();
    let bad = dir.path().join("bad.toml");
    fs::write(&bad, "[breaks]\nbreak_time = 0\n").unwrap();
    let err = file.import(&bad).unwrap_err();
    assert!(err.contains("line 2"), "{err}");
    assert!(file.import(&dir.path().join("missing.toml")).is_err());
    assert_eq!(*file.settings(), Settings::default());
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn a_custom_exercise_survives_a_restart_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    let mut s = Settings::default();
    s.exercises.list[0].on = false;
    s.exercises.list.push(ExerciseSetting {
        name: " Pelvic tilt ".into(),
        why: "From my physio.".into(),
        steps: vec![
            "Flatten your back on a wall. ".into(),
            "Hold 5 seconds.".into(),
        ],
        on: true,
    });
    file.save(s).unwrap();
    drop(file);
    let again = ConfigFile::open(path);
    let list = &again.settings().exercises.list;
    assert_eq!(list.len(), 9);
    assert!(!list[0].on);
    assert_eq!(list[8].name, "Pelvic tilt");
    assert_eq!(list[8].steps[0], "Flatten your back on a wall.");
    assert_eq!(again.error(), None);
}

#[test]
fn save_refuses_turning_off_every_exercise() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = ConfigFile::open(dir.path().join("config.toml"));
    let mut s = Settings::default();
    for ex in &mut s.exercises.list {
        ex.on = false;
    }
    assert_eq!(file.save(s), Err("keep at least 1 exercise on".into()));
    assert_eq!(*file.settings(), Settings::default());
}

#[test]
fn a_settings_save_keeps_the_users_own_exercises_and_their_comments() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mine = "# My own notes about Sitless.\n\n\
                [breaks]\n\
                sitting_time = 45\n\n\
                [exercises]\n\
                # From my physio, March.\n\n\
                [[exercises.list]]\n\
                name = \"Pelvic tilt\"\n\
                why = \"Eases the lower back.\"\n\
                steps = [\"Flatten your back on a wall.\", \"Hold 5 seconds.\"]\n\
                on = true # every break\n\n\
                [[exercises.list]]\n\
                name = \"Knee hug\"\n\
                why = \"Stretches the lower back.\"\n\
                steps = [\"Sit back.\", \"Hug one knee to your chest.\"]\n\
                on = false # too sore for now\n";
    fs::write(&path, mine).unwrap();
    let mut file = ConfigFile::open(path.clone());
    assert_eq!(file.error(), None);
    let mut s = file.settings().clone();
    s.sound_and_keys.volume = 40;
    file.save(s).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    for kept in [
        "# My own notes about Sitless.\n",
        "# From my physio, March.\n",
        "name = \"Pelvic tilt\"\n",
        "on = true # every break\n",
        "name = \"Knee hug\"\n",
        "on = false # too sore for now\n",
    ] {
        assert!(text.contains(kept), "lost {kept:?} in:\n{text}");
    }
    assert!(text.contains("volume = 40"), "{text}");
    let again = ConfigFile::open(path);
    let list = &again.settings().exercises.list;
    let names: Vec<(&str, bool)> = list.iter().map(|e| (e.name.as_str(), e.on)).collect();
    assert_eq!(names, [("Pelvic tilt", true), ("Knee hug", false)]);
}

#[test]
fn a_bad_file_at_start_keeps_the_last_good_settings_from_before_the_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[breaks]\nsitting_time = 45\n").unwrap();
    drop(ConfigFile::open(path.clone()));

    // Edited while Sitless was not running, then Sitless starts again.
    let bad = "[breaks]\nsitting_time = 45\nbreak_time = 99\n";
    fs::write(&path, bad).unwrap();
    let file = ConfigFile::open(path.clone());
    assert_eq!(*file.settings(), with_sitting(45));
    assert_eq!(file.error().and_then(|e| e.line), Some(3));
    assert_eq!(fs::read_to_string(&path).unwrap(), bad);

    // And again: the last good settings are still there.
    let file = ConfigFile::open(path);
    assert_eq!(*file.settings(), with_sitting(45));
}

#[test]
fn the_last_good_settings_follow_hand_edits_and_saves() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    fs::write(&path, "breaks.sitting_time = 60\n").unwrap();
    assert_eq!(file.reload(), Reload::Changed(with_sitting(60)));
    fs::write(&path, "breaks.sitting_time = oops\n").unwrap();
    assert!(matches!(file.reload(), Reload::Rejected(_)));
    drop(file);
    assert_eq!(*ConfigFile::open(path.clone()).settings(), with_sitting(60));

    fs::write(&path, "").unwrap();
    let mut file = ConfigFile::open(path.clone());
    file.save(with_sitting(20)).unwrap();
    fs::write(&path, "[breaks\n").unwrap();
    drop(file);
    assert_eq!(*ConfigFile::open(path).settings(), with_sitting(20));
}

#[test]
fn save_never_rewrites_a_file_with_an_error_and_names_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut file = ConfigFile::open(path.clone());
    let bad = "# my notes\n[breaks]\nsitting_time = = 45\n";
    fs::write(&path, bad).unwrap();
    assert!(matches!(file.reload(), Reload::Rejected(_)));

    let err = file.save(with_sitting(50)).unwrap_err();
    assert!(err.contains("line 3"), "{err}");
    assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    assert_eq!(*file.settings(), Settings::default());
    assert_eq!(file.error().and_then(|e| e.line), Some(3));

    // An import is a save too.
    let good = dir.path().join("good.toml");
    fs::write(&good, "[breaks]\nsitting_time = 70\n").unwrap();
    assert!(file.import(&good).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), bad);
}

#[test]
fn save_refuses_a_bad_file_seen_only_at_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let bad = "[breaks]\nsitting_time = 7\n";
    fs::write(&path, bad).unwrap();
    let mut file = ConfigFile::open(path.clone());
    assert!(file.save(with_sitting(50)).unwrap_err().contains("line 2"));
    assert_eq!(fs::read_to_string(&path).unwrap(), bad);
}
