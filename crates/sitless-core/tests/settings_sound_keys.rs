//! `config.toml`: the **Sound and keys** section and the theme.

use sitless_core::settings::{Settings, Theme, encode, parse};

#[test]
fn sound_and_keys_default_to_a_soft_sound_and_the_spec_shortcuts() {
    let s = parse("").unwrap();
    assert!(s.sound_and_keys.sound);
    assert_eq!(s.sound_and_keys.volume, 60);
    assert_eq!(s.sound_and_keys.take_break_shortcut, "CmdOrCtrl+Shift+B");
    assert_eq!(s.sound_and_keys.pause_shortcut, "CmdOrCtrl+Shift+P");
    assert_eq!(s.general.theme, Theme::System);
}

#[test]
fn sound_and_keys_are_read_from_their_table() {
    let s = parse(
        "[sound_and_keys]\nsound = false\nvolume = 25\n\
         take_break_shortcut = \"Alt+Shift+T\"\npause_shortcut = \"Ctrl+F5\"\n",
    )
    .unwrap();
    assert!(!s.sound_and_keys.sound);
    assert_eq!(s.sound_and_keys.volume, 25);
    assert_eq!(s.sound_and_keys.take_break_shortcut, "Alt+Shift+T");
    assert_eq!(s.sound_and_keys.pause_shortcut, "Ctrl+F5");
}

#[test]
fn volume_is_zero_to_one_hundred_percent() {
    assert!(parse("sound_and_keys.volume = 0").is_ok());
    assert!(parse("sound_and_keys.volume = 100").is_ok());
    let e = parse("\nsound_and_keys.volume = 101").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert_eq!(e.message, "volume must be 0 to 100 percent, not 101");
    assert!(parse("sound_and_keys.volume = -1").is_err());
}

#[test]
fn theme_is_system_light_or_dark() {
    assert_eq!(
        parse("general.theme = \"light\"").unwrap().general.theme,
        Theme::Light
    );
    assert_eq!(
        parse("general.theme = \"dark\"").unwrap().general.theme,
        Theme::Dark
    );
    assert_eq!(
        parse("general.theme = \"system\"").unwrap().general.theme,
        Theme::System
    );
    let e = parse("[general]\ntheme = \"blue\"\n").unwrap_err();
    assert_eq!(e.line, Some(2));
    assert!(e.message.contains("system"), "{}", e.message);
}

#[test]
fn shortcuts_are_written_the_same_way_whatever_the_case_or_alias() {
    let s = parse(
        "[sound_and_keys]\ntake_break_shortcut = \"shift + cmd + b\"\n\
         pause_shortcut = \"Option+Control+1\"\n",
    )
    .unwrap();
    assert_eq!(s.sound_and_keys.take_break_shortcut, "CmdOrCtrl+Shift+B");
    assert_eq!(s.sound_and_keys.pause_shortcut, "Ctrl+Alt+1");
}

#[test]
fn a_shortcut_needs_a_modifier_and_one_known_key() {
    for bad in [
        "B",
        "Shift",
        "Shift+B+C",
        "Ctrl+Shift+",
        "Ctrl+Enter",
        "Ctrl+Ctrl+B",
        "",
    ] {
        let src = format!("[sound_and_keys]\npause_shortcut = \"{bad}\"\n");
        let e = parse(&src).unwrap_err();
        assert_eq!(e.line, Some(2), "{bad}");
        assert!(
            e.message.starts_with("pause_shortcut"),
            "{bad}: {}",
            e.message
        );
    }
    for ok in ["Ctrl+A", "Super+Z", "Alt+0", "CmdOrCtrl+F12", "Shift+F24"] {
        let src = format!("sound_and_keys.take_break_shortcut = \"{ok}\"");
        assert!(parse(&src).is_ok(), "{ok}");
    }
}

#[test]
fn the_two_shortcuts_must_differ() {
    let e = parse(
        "[sound_and_keys]\ntake_break_shortcut = \"Ctrl+B\"\npause_shortcut = \"control+b\"\n",
    )
    .unwrap_err();
    assert_eq!(e.line, Some(3));
    assert!(e.message.contains("same"), "{}", e.message);

    let mut s = Settings::default();
    s.sound_and_keys.pause_shortcut = s.sound_and_keys.take_break_shortcut.clone();
    assert!(s.validate().is_err());
}

#[test]
fn validate_refuses_a_bad_volume_or_shortcut() {
    let mut s = Settings::default();
    s.sound_and_keys.volume = 101;
    assert!(s.validate().is_err());
    let mut s = Settings::default();
    s.sound_and_keys.take_break_shortcut = "B".into();
    assert!(s.validate().is_err());
}

#[test]
fn volume_for_playing_is_none_when_muted_or_at_zero() {
    let mut s = Settings::default();
    assert_eq!(s.sound_volume(), Some(0.6));
    s.sound_and_keys.volume = 0;
    assert_eq!(s.sound_volume(), None);
    s.sound_and_keys.volume = 100;
    s.sound_and_keys.sound = false;
    assert_eq!(s.sound_volume(), None);
}

#[test]
fn encode_writes_every_new_key_and_reads_back() {
    let mut s = Settings::default();
    s.sound_and_keys.sound = false;
    s.sound_and_keys.volume = 35;
    s.sound_and_keys.pause_shortcut = "Alt+Shift+9".into();
    s.general.theme = Theme::Dark;
    let text = encode(&s);
    assert!(text.contains("[sound_and_keys]"), "{text}");
    assert!(text.contains("volume = 35"), "{text}");
    assert!(text.contains("theme = \"dark\""), "{text}");
    assert_eq!(parse(&text), Ok(s));
}
