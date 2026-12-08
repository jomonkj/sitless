//! Saving from the Settings window into a `config.toml` the user wrote:
//! only the changed values change; comments, blank lines and key order stay.

use sitless_core::settings::{Settings, Theme, encode, parse, update};

const HAND_WRITTEN: &str = "\
# My Sitless setup. Do not lose this line.

[general]
theme = \"dark\"   # easier on the eyes at night
check_for_updates = true

# Short breaks, my physio said 45.
[breaks]
idle_time = 3
sitting_time = 45 # was 30
break_time = 2

[meetings]
apps = [
  \"Zoom\",   # work
  \"Webex\",
]
";

fn hand_written() -> Settings {
    parse(HAND_WRITTEN).unwrap()
}

#[test]
fn an_unchanged_save_leaves_the_text_as_it_is() {
    assert_eq!(update(HAND_WRITTEN, &hand_written()), HAND_WRITTEN);
}

#[test]
fn a_changed_value_keeps_every_comment_and_the_key_order() {
    let mut s = hand_written();
    s.breaks.sitting_time = 50;
    let text = update(HAND_WRITTEN, &s);
    assert_eq!(parse(&text), Ok(s));
    assert!(text.contains("sitting_time = 50 # was 30\n"), "{text}");
    for line in [
        "# My Sitless setup. Do not lose this line.",
        "theme = \"dark\"   # easier on the eyes at night",
        "# Short breaks, my physio said 45.",
        "idle_time = 3\nsitting_time = 50",
        "  \"Zoom\",   # work",
    ] {
        assert!(text.contains(line), "lost {line:?} in:\n{text}");
    }
    // [general] still comes before [breaks].
    assert!(text.find("[general]") < text.find("[breaks]"));
}

#[test]
fn keys_the_file_lacks_are_added_with_their_comments() {
    let mut s = hand_written();
    s.general.start_at_login = false;
    s.sound_and_keys.volume = 30;
    let text = update(HAND_WRITTEN, &s);
    assert_eq!(parse(&text), Ok(s));
    assert!(text.contains("start_at_login = false"), "{text}");
    assert!(text.contains("[sound_and_keys]"), "{text}");
    assert!(text.contains("# Sound volume in percent"), "{text}");
    assert!(text.starts_with("# My Sitless setup."), "{text}");
}

#[test]
fn a_changed_list_is_written_and_the_comment_above_it_stays() {
    let src = "[meetings]\n# Apps I call from.\napps = [\"Zoom\"]\n";
    let mut s = parse(src).unwrap();
    s.meetings.apps.push("Webex".into());
    let text = update(src, &s);
    assert_eq!(parse(&text), Ok(s));
    assert!(text.contains("# Apps I call from.\napps = "), "{text}");
}

#[test]
fn dotted_and_inline_keys_are_updated_in_place() {
    let src = "breaks.sitting_time = 45 # dotted\ngeneral = { theme = \"light\" }\n";
    let mut s = parse(src).unwrap();
    s.breaks.sitting_time = 60;
    s.general.theme = Theme::Dark;
    let text = update(src, &s);
    assert_eq!(parse(&text), Ok(s));
    assert!(text.contains("# dotted"), "{text}");
}

#[test]
fn a_file_that_would_not_load_is_fixed_by_a_save() {
    // An unknown key and a value out of range: the file is refused today.
    let src = "# keep me\n[breaks]\nsitting_time = 7\noops = 1\n";
    assert!(parse(src).is_err());
    let s = Settings::default();
    let text = update(src, &s);
    assert_eq!(parse(&text), Ok(s));
    assert!(text.contains("# keep me"), "{text}");
    assert!(!text.contains("oops"), "{text}");
}

#[test]
fn text_that_is_not_toml_or_is_empty_gets_the_commented_file() {
    let mut s = Settings::default();
    s.breaks.break_time = 4;
    assert_eq!(update("[breaks\nnot toml", &s), encode(&s));
    assert_eq!(update("", &s), encode(&s));
    assert_eq!(update("\n  \n", &s), encode(&s));
}
