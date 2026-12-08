//! Self-update from GitHub Releases, driven by `sitless_core::update`.
//!
//! The shell checks at start and once a day (only while updates are on),
//! asks the user in a native dialog, and installs only after a yes. The
//! update itself is verified by the Tauri updater against the public key in
//! `tauri.conf.json`.

use std::sync::Mutex;
use std::time::Duration;

use sitless_core::update::{Check, UpdateEffect, UpdateEvent, UpdateFlow};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::{Update, UpdaterExt};

const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Shell-side update state: the reducer plus what the reducer cannot hold.
pub struct Updates {
    flow: UpdateFlow,
    /// The update found by the last check, kept until the user answers.
    pending: Option<Update>,
    /// Whether the check in flight was started from the menu, so the user
    /// hears back even when there is nothing new.
    manual: bool,
}

impl Updates {
    pub fn new(enabled: bool) -> Self {
        Self {
            flow: UpdateFlow::new(enabled),
            pending: None,
            manual: false,
        }
    }
}

/// `check_for_updates` setting. Until `config.toml` exists, it comes from
/// `SITLESS_CHECK_FOR_UPDATES` (`0`, `false` or `off` turn it off).
pub fn enabled_from_env() -> bool {
    parse_enabled(std::env::var("SITLESS_CHECK_FOR_UPDATES").ok().as_deref())
}

fn parse_enabled(value: Option<&str>) -> bool {
    !matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("0" | "false" | "off" | "no")
    )
}

/// Feeds `event` into the update flow and applies its effects.
pub fn send(app: &AppHandle, event: UpdateEvent) {
    let effects = {
        let state = app.state::<Mutex<Updates>>();
        let mut state = state.lock().expect("updates lock");
        let manual = event == UpdateEvent::CheckRequested(Check::Manual);
        let (next, effects) = state.flow.step(event);
        if effects.contains(&UpdateEffect::Check) {
            state.manual = manual;
        }
        state.flow = next;
        effects
    };
    for effect in effects {
        apply(app, effect);
    }
}

pub fn is_enabled(app: &AppHandle) -> bool {
    let state = app.state::<Mutex<Updates>>();
    state.lock().expect("updates lock").flow.enabled()
}

/// Automatic checks: one at start, then one a day. The reducer drops them
/// while updates are off, so no request leaves the machine.
pub fn spawn_daily_check(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(CHECK_EVERY);
        loop {
            interval.tick().await;
            send(&app, UpdateEvent::CheckRequested(Check::Automatic));
        }
    });
}

fn apply(app: &AppHandle, effect: UpdateEffect) {
    eprintln!("sitless: {effect:?}");
    match effect {
        UpdateEffect::Check => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { check(&app).await });
        }
        UpdateEffect::Ask(version) => ask(app, &version),
        UpdateEffect::Install(_) => {
            let update = {
                let state = app.state::<Mutex<Updates>>();
                state.lock().expect("updates lock").pending.take()
            };
            if let Some(update) = update {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { install(&app, update).await });
            }
        }
    }
}

async fn check(app: &AppHandle) {
    let result = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    let manual = {
        let state = app.state::<Mutex<Updates>>();
        state.lock().expect("updates lock").manual
    };
    match result {
        Ok(Some(update)) => {
            let version = update.version.clone();
            {
                let state = app.state::<Mutex<Updates>>();
                state.lock().expect("updates lock").pending = Some(update);
            }
            send(app, UpdateEvent::Found(version));
        }
        Ok(None) => {
            if manual {
                tell(
                    app,
                    MessageDialogKind::Info,
                    &format!(
                        "You have the latest version of Sitless ({}).",
                        app.package_info().version
                    ),
                );
            }
            send(app, UpdateEvent::NothingNew);
        }
        Err(e) => {
            eprintln!("sitless: update check failed: {e}");
            if manual {
                tell(
                    app,
                    MessageDialogKind::Warning,
                    &format!("Sitless could not check for updates.\n\n{e}"),
                );
            }
            send(app, UpdateEvent::Failed);
        }
    }
}

fn ask(app: &AppHandle, version: &str) {
    let notes = {
        let state = app.state::<Mutex<Updates>>();
        let state = state.lock().expect("updates lock");
        state
            .pending
            .as_ref()
            .and_then(|u| u.body.clone())
            .filter(|b| !b.trim().is_empty())
    };
    let mut message = format!(
        "Sitless {version} is available. You have {}.\n\nInstall it now? Sitless will restart.",
        app.package_info().version
    );
    if let Some(notes) = notes {
        message.push_str("\n\n");
        message.push_str(&notes);
    }
    let app = app.clone();
    app.dialog()
        .message(message)
        .title("Update available")
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Install and restart".into(),
            "Not now".into(),
        ))
        .show(move |install| send(&app, UpdateEvent::Answered { install }));
}

async fn install(app: &AppHandle, update: Update) {
    match update.download_and_install(|_, _| {}, || {}).await {
        Ok(()) => app.restart(),
        Err(e) => {
            eprintln!("sitless: update install failed: {e}");
            tell(
                app,
                MessageDialogKind::Error,
                &format!("Sitless could not install the update.\n\n{e}"),
            );
            send(app, UpdateEvent::Failed);
        }
    }
}

fn tell(app: &AppHandle, kind: MessageDialogKind, message: &str) {
    app.dialog()
        .message(message)
        .title("Sitless updates")
        .kind(kind)
        .buttons(MessageDialogButtons::Ok)
        .show(|_| {});
}

#[cfg(test)]
mod tests {
    use super::parse_enabled;

    #[test]
    fn updates_are_on_unless_turned_off() {
        assert!(parse_enabled(None));
        assert!(parse_enabled(Some("1")));
        assert!(parse_enabled(Some("true")));
        for off in ["0", "false", "OFF", " no "] {
            assert!(!parse_enabled(Some(off)), "{off:?} should turn updates off");
        }
    }
}
