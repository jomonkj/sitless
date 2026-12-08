//! Which front apps are meeting apps.
//!
//! The list holds names the user reads and edits ("Zoom"). The OS reports
//! the front app's own name ("zoom.us") and bundle id ("us.zoom.xos"), so
//! the default names carry the names and ids their apps really use. Any
//! other entry matches an app with that name (case ignored) or that
//! bundle id.
//!
//! Only the front app is known, never window titles or the camera or
//! microphone, so one default is approximate: **Google Meet** matches
//! Meet installed as an app from Chrome or Edge (Meet in a browser tab
//! looks like the browser). Slack is not a default, because only Slack
//! itself can be seen, not a huddle in it; a user who adds **Slack huddle**
//! (or **Slack**) holds breaks whenever Slack is in front.

/// The list a new install starts with.
pub const DEFAULT_APPS: [&str; 4] = ["Zoom", "Microsoft Teams", "Google Meet", "FaceTime"];

/// A known entry (the defaults, and Slack huddle): the app names and
/// bundle ids it stands for.
struct Known {
    entry: &'static str,
    names: &'static [&'static str],
    bundle_ids: &'static [&'static str],
}

const KNOWN: [Known; 5] = [
    Known {
        entry: "Zoom",
        names: &["zoom.us", "Zoom", "Zoom Workplace"],
        bundle_ids: &["us.zoom.xos"],
    },
    Known {
        entry: "Microsoft Teams",
        names: &[
            "Microsoft Teams",
            "Microsoft Teams classic",
            "Microsoft Teams (work or school)",
            // Windows program names (new and classic Teams).
            "ms-teams",
            "Teams",
            // The community Linux client's window class.
            "teams-for-linux",
        ],
        bundle_ids: &["com.microsoft.teams2", "com.microsoft.teams"],
    },
    Known {
        entry: "Google Meet",
        names: &["Google Meet", "Meet"],
        // The Chrome app's X11 window instance on Linux.
        bundle_ids: &["crx_kjgfgldnnfoeklkmfkjfagphfepbbdan"],
    },
    Known {
        entry: "FaceTime",
        names: &["FaceTime"],
        bundle_ids: &["com.apple.FaceTime"],
    },
    Known {
        entry: "Slack huddle",
        names: &["Slack"],
        bundle_ids: &["com.tinyspeck.slackmacgap"],
    },
];

/// Is the front app, with this `name` and `bundle_id`, on the `apps` list?
pub fn is_meeting_app(apps: &[String], name: &str, bundle_id: Option<&str>) -> bool {
    let name = name.trim();
    let same_name = |a: &str| !name.is_empty() && a.trim().eq_ignore_ascii_case(name);
    let same_id = |a: &str| bundle_id.is_some_and(|id| a.trim() == id);
    apps.iter().any(|entry| {
        let known = KNOWN
            .iter()
            .find(|k| k.entry.eq_ignore_ascii_case(entry.trim()));
        same_name(entry)
            || same_id(entry)
            || known.is_some_and(|k| {
                k.names.iter().any(|n| same_name(n)) || k.bundle_ids.iter().any(|b| same_id(b))
            })
    })
}
