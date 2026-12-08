//! The **Meetings** section of `config.toml`.

use sitless_core::settings::{Settings, encode, parse};

fn apps(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn defaults_wait_during_full_screen_and_list_the_spec_apps() {
    let s = parse("").unwrap();
    assert!(s.meetings.wait_during_fullscreen);
    assert_eq!(
        s.meetings.apps,
        apps(&[
            "Zoom",
            "Microsoft Teams",
            "Google Meet",
            "FaceTime",
            "Slack huddle"
        ])
    );
    assert!(s.schedule().wait_fullscreen);
}

#[test]
fn the_meetings_table_sets_the_switch_and_the_list() {
    let s = parse("[meetings]\nwait_during_fullscreen = false\napps = [\"Webex\", \"Zoom\"]\n")
        .unwrap();
    assert!(!s.meetings.wait_during_fullscreen);
    assert_eq!(s.meetings.apps, apps(&["Webex", "Zoom"]));
    assert!(!s.schedule().wait_fullscreen);
}

#[test]
fn an_empty_list_is_allowed() {
    let s = parse("meetings.apps = []").unwrap();
    assert!(s.meetings.apps.is_empty());
}

#[test]
fn names_are_trimmed() {
    let s = parse("meetings.apps = [\"  Webex \"]").unwrap();
    assert_eq!(s.meetings.apps, apps(&["Webex"]));
}

#[test]
fn a_blank_name_names_its_line_and_column() {
    let e = parse("[meetings]\napps = [\"Zoom\",\n  \" \"]\n").unwrap_err();
    assert_eq!(e.line, Some(3));
    assert_eq!(e.column, Some(3));
    assert_eq!(e.message, "an app name in apps is empty");
}

#[test]
fn a_repeated_name_is_refused_whatever_its_case() {
    let e = parse("meetings.apps = [\"Zoom\", \"zoom\"]").unwrap_err();
    assert_eq!(e.line, Some(1));
    assert_eq!(e.message, "zoom is in apps twice");
}

#[test]
fn a_very_long_name_is_refused() {
    let long = "x".repeat(81);
    let e = parse(&format!("meetings.apps = [\"{long}\"]")).unwrap_err();
    assert_eq!(
        e.message,
        "an app name in apps is longer than 80 characters"
    );
}

#[test]
fn the_list_has_at_most_fifty_apps() {
    let many: Vec<String> = (0..51).map(|i| format!("\"App {i}\"")).collect();
    let e = parse(&format!("meetings.apps = [{}]", many.join(", "))).unwrap_err();
    assert_eq!(e.message, "apps can list at most 50 apps, not 51");
}

#[test]
fn wrong_types_are_refused() {
    assert!(parse("meetings.apps = \"Zoom\"").is_err());
    assert!(parse("meetings.apps = [1]").is_err());
    assert!(parse("meetings.wait_during_fullscreen = 1").is_err());
    assert!(parse("meetings.camera = true").is_err());
}

#[test]
fn validate_checks_the_list_like_the_file() {
    let mut s = Settings::default();
    s.meetings.apps.push("Zoom".into());
    assert_eq!(s.validate().unwrap_err().message, "Zoom is in apps twice");
    s.meetings.apps = apps(&[""]);
    assert!(s.validate().is_err());
}

#[test]
fn names_with_quotes_and_unicode_read_back_the_same() {
    let mut s = Settings::default();
    s.meetings.wait_during_fullscreen = false;
    s.meetings.apps = apps(&["Zoom", "Bob's \"Call\" app", "Réunion\\Teams"]);
    let text = encode(&s);
    assert!(text.contains("[meetings]\n"), "{text}");
    assert!(text.contains("wait_during_fullscreen = false\n"), "{text}");
    assert_eq!(parse(&text), Ok(s));
}
