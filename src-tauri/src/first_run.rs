//! The first-run screen and start at login. The rules (no countdown before
//! **I understand, start**, the presets, the saved flag) live in
//! `sitless_core`; this module opens the window, saves the choices and
//! registers Sitless as a login item through the autostart plugin.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sitless_core::settings::{PRESETS, Preset};
use sitless_core::{Event, UserAction};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::config_file::ConfigFile;
use crate::store::Store;

const WINDOW_LABEL: &str = "first-run";

/// What the first-run screen shows.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstRunView {
    presets: [Preset; 3],
    /// Index into `presets` selected now: the current settings' preset, or
    /// the recommended one.
    selected: usize,
    start_at_login: bool,
}

/// The user's choices on the first-run screen.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstRunChoice {
    preset: usize,
    start_at_login: bool,
}

/// Open the first-run window, or bring it to the front. It has no close
/// button: the only way on is **I understand, start** (or Quit in the tray).
pub fn open_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        window.show()?;
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        WebviewUrl::App("index.html#/first-run".into()),
    )
    .title("Welcome to Sitless")
    // Cmd/Ctrl + and - zoom the page, for large text.
    .zoom_hotkeys_enabled(true)
    .inner_size(920.0, 640.0)
    .min_inner_size(640.0, 480.0)
    .closable(false)
    .minimizable(false)
    .center()
    .focused(true)
    .build()?;
    window.set_focus()
}

#[tauri::command]
pub fn get_first_run(app: AppHandle) -> FirstRunView {
    let file = app.state::<Mutex<ConfigFile>>();
    let settings = file.lock().expect("config lock").settings().clone();
    let selected = Preset::matching(&settings)
        .and_then(|m| PRESETS.iter().position(|p| p == m))
        .unwrap_or(0);
    FirstRunView {
        presets: PRESETS,
        selected,
        start_at_login: settings.general.start_at_login,
    }
}

/// **I understand, start**: save the schedule and the login choice to
/// `config.toml`, remember the screen was seen, and begin the first sitting
/// period. Returns the minutes to the first break.
#[tauri::command]
pub fn finish_first_run(app: AppHandle, choice: FirstRunChoice) -> Result<u64, String> {
    let preset = PRESETS
        .get(choice.preset)
        .ok_or_else(|| format!("no schedule number {}", choice.preset))?;
    let settings = {
        let file = app.state::<Mutex<ConfigFile>>();
        let mut file = file.lock().expect("config lock");
        let mut settings = preset.apply(file.settings().clone());
        settings.general.start_at_login = choice.start_at_login;
        file.save(settings.clone())?;
        settings
    };
    {
        let store = app.state::<Mutex<Store>>();
        let mut store = store.lock().expect("store lock");
        if let Err(e) = store.finish_first_run() {
            // Sitless still starts; the screen shows again next launch.
            eprintln!("sitless: could not save that the first run is done: {e}");
        }
    }
    let start_at_login = settings.general.start_at_login;
    crate::settings::apply(&app, Some(settings));
    crate::dispatch(&app, Event::User(UserAction::Start));
    set_start_at_login(&app, start_at_login);
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let _ = window.set_closable(true);
    }
    let minutes = crate::minutes_to_break(&app).unwrap_or(u64::from(preset.sitting_time));
    eprintln!("sitless: first run done; first break in {minutes} min");
    Ok(minutes)
}

/// Register or remove Sitless as a login item, if it is not already so.
#[cfg(desktop)]
pub fn set_start_at_login(app: &AppHandle, on: bool) {
    use tauri_plugin_autostart::ManagerExt;
    // Debug builds only: lets a test run leave the login items alone.
    if crate::dev_env("SITLESS_NO_AUTOSTART").is_some() {
        eprintln!("sitless: SITLESS_NO_AUTOSTART set; start at login left as it is");
        return;
    }
    let launcher = app.autolaunch();
    let result = match launcher.is_enabled() {
        Ok(enabled) if enabled == on => Ok(()),
        _ if on => launcher.enable(),
        _ => launcher.disable(),
    };
    match result {
        Ok(()) => eprintln!("sitless: start at login {}", if on { "on" } else { "off" }),
        Err(e) => eprintln!("sitless: could not change start at login: {e}"),
    }
}

#[cfg(not(desktop))]
pub fn set_start_at_login(_app: &AppHandle, _on: bool) {}
