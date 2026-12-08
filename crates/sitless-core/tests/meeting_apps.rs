//! Which front apps count as meeting apps.

use sitless_core::meetings::{DEFAULT_APPS, is_meeting_app};

fn defaults() -> Vec<String> {
    DEFAULT_APPS.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_default_list_is_the_one_in_the_spec() {
    assert_eq!(
        DEFAULT_APPS,
        ["Zoom", "Microsoft Teams", "Google Meet", "FaceTime",]
    );
}

#[test]
fn slack_is_not_a_default_but_can_be_added() {
    let apps = defaults();
    assert!(!is_meeting_app(
        &apps,
        "Slack",
        Some("com.tinyspeck.slackmacgap")
    ));
    assert!(!is_meeting_app(&apps, "slack", None));
    let mut apps = apps;
    apps.push("Slack huddle".to_string());
    assert!(is_meeting_app(
        &apps,
        "Slack",
        Some("com.tinyspeck.slackmacgap")
    ));
    assert!(is_meeting_app(&apps, "slack", None));
    assert!(is_meeting_app(&vec!["Slack".to_string()], "Slack", None));
}

#[test]
fn default_apps_match_their_real_mac_names_and_bundle_ids() {
    let apps = defaults();
    for (name, bundle) in [
        ("zoom.us", Some("us.zoom.xos")),
        ("Microsoft Teams", Some("com.microsoft.teams2")),
        ("Microsoft Teams classic", Some("com.microsoft.teams")),
        ("FaceTime", Some("com.apple.FaceTime")),
        // Google Meet installed as an app from Chrome.
        (
            "Google Meet",
            Some("com.google.Chrome.app.kjgfgldnnfoeklkmfkjfagphfepbbdan"),
        ),
    ] {
        assert!(is_meeting_app(&apps, name, bundle), "{name}");
    }
}

#[test]
fn other_apps_do_not_match() {
    let apps = defaults();
    for (name, bundle) in [
        ("Safari", Some("com.apple.Safari")),
        ("Google Chrome", Some("com.google.Chrome")),
        ("Code", Some("com.microsoft.VSCode")),
        ("Finder", Some("com.apple.finder")),
        ("", None),
    ] {
        assert!(!is_meeting_app(&apps, name, bundle), "{name}");
    }
}

#[test]
fn a_removed_default_no_longer_matches() {
    let apps: Vec<String> = defaults().into_iter().filter(|a| a != "Zoom").collect();
    assert!(!is_meeting_app(&apps, "zoom.us", Some("us.zoom.xos")));
}

#[test]
fn an_added_app_matches_by_name_ignoring_case_or_by_bundle_id() {
    let apps = vec!["Webex".to_string(), "com.example.Call".to_string()];
    assert!(is_meeting_app(&apps, "webex", None));
    assert!(is_meeting_app(
        &apps,
        "Example Call",
        Some("com.example.Call")
    ));
    assert!(!is_meeting_app(&apps, "Webexx", None));
}

#[test]
fn default_apps_match_their_windows_program_names() {
    // The Windows adapter reports the program file name without `.exe`.
    let apps = defaults();
    for name in ["Zoom", "ms-teams", "Teams"] {
        assert!(is_meeting_app(&apps, name, None), "{name}");
    }
    for name in ["chrome", "msedge", "explorer", "Code"] {
        assert!(!is_meeting_app(&apps, name, None), "{name}");
    }
}

#[test]
fn default_apps_match_their_linux_window_classes() {
    // The Linux adapter reports the X11 `WM_CLASS` class as the name and
    // the instance as the id.
    let apps = defaults();
    for (class, instance) in [
        ("zoom", "zoom"),
        ("teams-for-linux", "teams-for-linux"),
        // Google Meet installed as an app from Chrome.
        ("Google-chrome", "crx_kjgfgldnnfoeklkmfkjfagphfepbbdan"),
    ] {
        assert!(is_meeting_app(&apps, class, Some(instance)), "{class}");
    }
    assert!(!is_meeting_app(
        &apps,
        "Google-chrome",
        Some("google-chrome")
    ));
    assert!(!is_meeting_app(&apps, "firefox", Some("Navigator")));
}
