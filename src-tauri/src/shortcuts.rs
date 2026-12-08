//! The global shortcuts from `[sound_and_keys]`. A change in Settings or
//! in `config.toml` takes effect at once. Another app may already own a
//! shortcut; the error is kept for the Settings window, and the tray items
//! still work.

use std::sync::Mutex;

use serde::Serialize;
use sitless_core::settings::SoundAndKeys;
use sitless_core::{Event, UserAction};
use tauri::{AppHandle, Manager};

/// Why a shortcut does not work, for the Settings window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ShortcutErrors {
    pub take_break: Option<String>,
    pub pause: Option<String>,
}

#[derive(Default)]
struct Registered {
    take_break: Option<String>,
    pause: Option<String>,
    errors: ShortcutErrors,
}

/// The shortcuts in use now.
#[derive(Default)]
pub struct Shortcuts(Mutex<Registered>);

/// Problems with the shortcuts in use, if any.
pub fn errors(app: &AppHandle) -> ShortcutErrors {
    app.try_state::<Shortcuts>()
        .map(|s| s.0.lock().expect("shortcut lock").errors.clone())
        .unwrap_or_default()
}

fn problem(shortcut: &str, e: impl std::fmt::Display) -> String {
    eprintln!("sitless: could not register {shortcut}: {e}");
    "This shortcut does not work: another app may use it. Pick other keys.".to_string()
}

/// Use the shortcuts in `keys`, replacing the old ones.
#[cfg(desktop)]
pub fn apply(app: &AppHandle, keys: &SoundAndKeys) {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let Some(state) = app.try_state::<Shortcuts>() else {
        return;
    };
    let mut current = state.0.lock().expect("shortcut lock");
    let unchanged = current.take_break.as_deref() == Some(keys.take_break_shortcut.as_str())
        && current.pause.as_deref() == Some(keys.pause_shortcut.as_str());
    if unchanged && current.errors == ShortcutErrors::default() {
        return;
    }
    let global = app.global_shortcut();
    for old in [current.take_break.take(), current.pause.take()]
        .into_iter()
        .flatten()
    {
        let _ = global.unregister(old.as_str());
    }
    let take = global.on_shortcut(keys.take_break_shortcut.as_str(), |app, _, e| {
        if e.state() == ShortcutState::Pressed {
            crate::send(app, Event::User(UserAction::TakeBreakNow));
        }
    });
    let pause = global.on_shortcut(keys.pause_shortcut.as_str(), |app, _, e| {
        if e.state() == ShortcutState::Pressed {
            crate::toggle_pause(app);
        }
    });
    current.errors = ShortcutErrors {
        take_break: take
            .err()
            .map(|e| problem(&keys.take_break_shortcut, e)),
        pause: pause.err().map(|e| problem(&keys.pause_shortcut, e)),
    };
    current.take_break = Some(keys.take_break_shortcut.clone());
    current.pause = Some(keys.pause_shortcut.clone());
    eprintln!(
        "sitless: shortcuts {} and {}",
        keys.take_break_shortcut, keys.pause_shortcut
    );
}

#[cfg(not(desktop))]
pub fn apply(_app: &AppHandle, _keys: &SoundAndKeys) {}

#[cfg(all(test, desktop))]
mod tests {
    use sitless_core::settings::normalize_shortcut;
    use tauri_plugin_global_shortcut::Shortcut;

    /// Every shortcut the settings accept can be registered.
    #[test]
    fn every_shortcut_the_settings_accept_parses_as_a_global_shortcut() {
        let mods = ["CmdOrCtrl", "Ctrl", "Alt", "Shift", "Super"];
        let keys: Vec<String> = ('A'..='Z')
            .chain('0'..='9')
            .map(String::from)
            .chain((1..=24).map(|n| format!("F{n}")))
            .collect();
        for mask in 1u8..32 {
            let chosen: Vec<&str> = mods
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, m)| *m)
                .collect();
            for key in &keys {
                let text = format!("{}+{key}", chosen.join("+"));
                let Some(normal) = normalize_shortcut(&text) else {
                    panic!("{text} refused")
                };
                assert!(normal.parse::<Shortcut>().is_ok(), "{normal}");
            }
        }
    }
}
