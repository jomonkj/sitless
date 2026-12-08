//! Settings: the Settings window, its commands, and hot reload of
//! `config.toml`.
//!
//! Every change, from the window, an import or a hand edit of the file,
//! goes through [`apply`], which sends `ConfigChanged` to the engine and
//! tells every window.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use serde::Serialize;
use sitless_core::settings::{self as model, ConfigError, Reload, Settings};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

use crate::config_file::ConfigFile;
use crate::shortcuts::ShortcutErrors;

const WINDOW_LABEL: &str = "settings";
const SETTINGS_EVENT: &str = "settings-changed";
const EXPORT_NAME: &str = "sitless-settings.toml";

/// What the Settings window shows.
#[derive(Clone, Debug, Serialize)]
pub struct SettingsView {
    settings: Settings,
    /// Why `config.toml` is not in use, with its line.
    error: Option<ConfigError>,
    path: String,
    /// Shortcuts that could not be registered.
    shortcut_errors: ShortcutErrors,
}

fn current_view(app: &AppHandle) -> SettingsView {
    let shortcut_errors = crate::shortcuts::errors(app);
    let file = app.state::<Mutex<ConfigFile>>();
    let file = file.lock().expect("config lock");
    SettingsView {
        settings: file.settings().clone(),
        error: file.error().cloned(),
        path: file.path().display().to_string(),
        shortcut_errors,
    }
}

/// Send new settings to the engine and every open window.
pub(crate) fn apply(app: &AppHandle, settings: Option<Settings>) {
    if let Some(settings) = settings {
        eprintln!("sitless: settings changed: {settings:?}");
        crate::use_settings(app, &settings);
    }
    let _ = app.emit(SETTINGS_EVENT, current_view(app));
}

/// Load `config.toml` at start.
pub fn open_file(path: PathBuf) -> ConfigFile {
    let file = ConfigFile::open(path);
    match file.error() {
        Some(e) => eprintln!(
            "sitless: {} not used, defaults instead: {e}",
            file.path().display()
        ),
        None => eprintln!("sitless: settings in {}", file.path().display()),
    }
    file
}

/// Keeps the file watcher alive.
pub struct Watcher(#[allow(dead_code)] Mutex<Debouncer<RecommendedWatcher, RecommendedCache>>);

/// Watch the folder, not the file: editors save by writing a new file and
/// renaming it over the old one, which a watch on the file would lose.
pub fn watch(app: &AppHandle, path: PathBuf) -> notify_debouncer_full::notify::Result<Watcher> {
    let dir = path.parent().map(PathBuf::from).unwrap_or_default();
    let name = path.file_name().map(|n| n.to_os_string());
    let handle = app.clone();
    let mut debouncer = new_debouncer(
        Duration::from_millis(300),
        None,
        move |result: DebounceEventResult| {
            let Ok(events) = result else { return };
            let touched = events
                .iter()
                .flat_map(|e| e.paths.iter())
                .any(|p| p.file_name() == name.as_deref());
            if touched {
                reload(&handle);
            }
        },
    )?;
    debouncer.watch(&dir, RecursiveMode::NonRecursive)?;
    Ok(Watcher(Mutex::new(debouncer)))
}

fn reload(app: &AppHandle) {
    let result = {
        let file = app.state::<Mutex<ConfigFile>>();
        let mut file = file.lock().expect("config lock");
        file.reload()
    };
    match result {
        Reload::Unchanged => {
            // The error may have cleared; the window should know.
            apply(app, None);
        }
        Reload::Changed(settings) => apply(app, Some(settings)),
        Reload::Rejected(e) => {
            eprintln!("sitless: config.toml rejected, last good settings kept: {e}");
            apply(app, None);
        }
    }
}

/// Open the Settings window, or bring it to the front.
pub fn open_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        WebviewUrl::App("index.html#/settings".into()),
    )
    .title("Sitless Settings")
    // Cmd/Ctrl + and - zoom the page, for large text.
    .zoom_hotkeys_enabled(true)
    .inner_size(880.0, 640.0)
    .min_inner_size(640.0, 480.0)
    .center()
    .focused(true)
    .build()?;
    window.set_focus()
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> SettingsView {
    current_view(&app)
}

/// Save settings from the window. Values out of range are refused.
#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<SettingsView, String> {
    let changed = {
        let file = app.state::<Mutex<ConfigFile>>();
        let mut file = file.lock().expect("config lock");
        let before = file.settings().clone();
        file.save(settings)?;
        (*file.settings() != before).then(|| file.settings().clone())
    };
    apply(&app, changed);
    Ok(current_view(&app))
}

/// The tray's "Check for updates automatically" item: save the new value.
pub fn set_check_for_updates(app: &AppHandle, on: bool) {
    let result = {
        let file = app.state::<Mutex<ConfigFile>>();
        let mut file = file.lock().expect("config lock");
        let mut settings = file.settings().clone();
        settings.general.check_for_updates = on;
        file.save(settings).map(|()| file.settings().clone())
    };
    match result {
        Ok(settings) => apply(app, Some(settings)),
        Err(e) => {
            eprintln!("sitless: could not save check_for_updates: {e}");
            // Still follow the user's choice for this run.
            let mut settings = app
                .state::<Mutex<ConfigFile>>()
                .lock()
                .expect("config lock")
                .settings()
                .clone();
            settings.general.check_for_updates = on;
            crate::use_settings(app, &settings);
        }
    }
}

/// Ask where to save, then write the settings there. `None` if cancelled.
#[tauri::command]
pub async fn export_settings(app: AppHandle) -> Result<Option<String>, String> {
    let Some(to) = app
        .dialog()
        .file()
        .set_title("Export Sitless settings")
        .set_file_name(EXPORT_NAME)
        .add_filter("Settings file", &["toml"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let to = to.into_path().map_err(|e| e.to_string())?;
    let file = app.state::<Mutex<ConfigFile>>();
    let file = file.lock().expect("config lock");
    file.export(&to)
        .map_err(|e| format!("could not write {}: {e}", to.display()))?;
    Ok(Some(to.display().to_string()))
}

/// Ask for a settings file and use it. `None` if cancelled.
#[tauri::command]
pub async fn import_settings(app: AppHandle) -> Result<Option<SettingsView>, String> {
    let Some(from) = app
        .dialog()
        .file()
        .set_title("Import Sitless settings")
        .add_filter("Settings file", &["toml"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let from = from.into_path().map_err(|e| e.to_string())?;
    let settings = {
        let file = app.state::<Mutex<ConfigFile>>();
        let mut file = file.lock().expect("config lock");
        file.import(&from)?
    };
    apply(&app, Some(settings));
    Ok(Some(current_view(&app)))
}

/// Name of the settings file in the app data folder.
pub const FILE_NAME: &str = model::FILE_NAME;
