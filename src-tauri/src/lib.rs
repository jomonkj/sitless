//! Tauri shell: owns the tray, the warning and pause windows, the global
//! shortcuts and the sounds. It feeds `Tick` into the engine once a second,
//! forwards the user's clicks and key presses as `UserAction`s, and applies
//! the effects. All scheduling happens here in Rust; the webview only draws
//! the view state it is sent.

mod sound;

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sitless_core::{Clock, Config, Effect, Event, State, SystemClock, UserAction, step};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

const PAUSE_WINDOW: &str = "pause";
const WARNING_WINDOW: &str = "warning";
const VIEW_STATE_EVENT: &str = "view-state";
const TAKE_BREAK_SHORTCUT: &str = "CmdOrCtrl+Shift+B";
const PAUSE_SHORTCUT: &str = "CmdOrCtrl+Shift+P";
/// Shown on the warning until the exercise list exists (ticket #4).
const NEXT_EXERCISE: &str = "Stand up and stretch";

/// Snapshot sent to the UI. The UI does no timing of its own.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ViewState {
    minutes_to_break: Option<u64>,
    seconds_to_break: Option<u64>,
    break_seconds_left: Option<u64>,
    paused: bool,
    snooze_used: bool,
    skip_armed: bool,
    next_exercise: &'static str,
}

struct Engine {
    clock: SystemClock,
    state: State,
    /// Last view sent, so the UI and tray are only updated on change.
    last_view: Option<ViewState>,
}

impl Engine {
    fn new() -> Self {
        let clock = SystemClock::new();
        let state = State::new(config_from_env(), clock.now());
        Self {
            clock,
            state,
            last_view: None,
        }
    }

    fn handle(&mut self, event: Event) -> Vec<Effect> {
        let (state, effects) = step(&self.state, &event, self.clock.now());
        self.state = state;
        effects
    }

    fn view(&self) -> ViewState {
        let now = self.clock.now();
        ViewState {
            minutes_to_break: self.state.minutes_to_break(now),
            seconds_to_break: self.state.seconds_to_break(now),
            break_seconds_left: self.state.break_seconds_left(now),
            paused: self.state.is_paused(),
            snooze_used: self.state.snooze_used(),
            skip_armed: self.state.skip_armed(),
            next_exercise: NEXT_EXERCISE,
        }
    }
}

/// Default schedule, with `SITLESS_SITTING_SECS` / `SITLESS_BREAK_SECS`
/// overrides for trying the break loop without waiting 30 minutes.
/// Replaced by `config.toml` in a later ticket.
fn config_from_env() -> Config {
    let secs = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&s| s > 0)
            .map(Duration::from_secs)
    };
    let default = Config::default();
    Config {
        sitting: secs("SITLESS_SITTING_SECS").unwrap_or(default.sitting),
        short_break: secs("SITLESS_BREAK_SECS").unwrap_or(default.short_break),
        ..default
    }
}

struct Tray {
    icon: TrayIcon,
    status: MenuItem<tauri::Wry>,
    pause: MenuItem<tauri::Wry>,
}

/// What the tray shows: title text, status line, pause item text.
fn tray_labels(view: &ViewState) -> (String, String, &'static str) {
    let pause = if view.paused {
        "Resume reminders"
    } else {
        "Pause for 1 hour"
    };
    let (title, status) = match (view.paused, view.minutes_to_break) {
        (true, _) => ("Paused".to_string(), "Reminders paused".to_string()),
        (false, Some(m)) => (m.to_string(), format!("Next break in {m} min")),
        (false, None) => ("Break".to_string(), "On a break".to_string()),
    };
    (title, status, pause)
}

impl Tray {
    fn show(&self, view: &ViewState) {
        let (title, status, pause) = tray_labels(view);
        // Title text shows on macOS and Linux; Windows only has the tooltip.
        let _ = self.icon.set_title(Some(&title));
        let _ = self.icon.set_tooltip(Some(&status));
        let _ = self.status.set_text(&status);
        let _ = self.pause.set_text(pause);
    }
}

/// User actions the webview may send.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum UiAction {
    DismissWarning,
    TakeBreakNow,
    Snooze,
    Skip,
}

impl From<UiAction> for UserAction {
    fn from(a: UiAction) -> Self {
        match a {
            UiAction::DismissWarning => UserAction::DismissWarning,
            UiAction::TakeBreakNow => UserAction::TakeBreakNow,
            UiAction::Snooze => UserAction::Snooze,
            UiAction::Skip => UserAction::Skip,
        }
    }
}

#[tauri::command]
fn get_view_state(engine: tauri::State<'_, Mutex<Engine>>) -> ViewState {
    engine.lock().expect("engine lock").view()
}

#[tauri::command]
async fn user_action(app: AppHandle, action: UiAction) -> Result<(), ()> {
    dispatch(&app, Event::User(action.into()));
    Ok(())
}

fn open_pause_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(PAUSE_WINDOW) {
        return w.set_focus();
    }
    let window = WebviewWindowBuilder::new(
        app,
        PAUSE_WINDOW,
        WebviewUrl::App("index.html#/pause".into()),
    )
    .title("Sitless break")
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .visible(false)
    .build()?;
    // Physical units from the monitor avoid mixed-DPI errors.
    if let Some(m) = app.primary_monitor()? {
        window.set_position(PhysicalPosition::new(m.position().x, m.position().y))?;
        window.set_size(PhysicalSize::new(m.size().width, m.size().height))?;
    }
    window.show()?;
    window.set_focus()
}

/// The small notice in the top-right corner. It does not take focus, so it
/// never steals the user's typing.
fn open_warning_window(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(WARNING_WINDOW).is_some() {
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(
        app,
        WARNING_WINDOW,
        WebviewUrl::App("index.html#/warning".into()),
    )
    .title("Sitless: break soon")
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    .visible(false)
    .build()?;
    if let Some(m) = app.primary_monitor()? {
        let scale = m.scale_factor();
        let area = m.work_area();
        let width = (380.0 * scale) as u32;
        let height = (150.0 * scale) as u32;
        let margin = (16.0 * scale) as i32;
        window.set_size(PhysicalSize::new(width, height))?;
        window.set_position(PhysicalPosition::new(
            area.position.x + area.size.width as i32 - width as i32 - margin,
            area.position.y + margin,
        ))?;
    }
    window.show()
}

fn close_window(app: &AppHandle, label: &str) -> tauri::Result<()> {
    match app.get_webview_window(label) {
        Some(w) => w.close(),
        None => Ok(()),
    }
}

fn apply(app: &AppHandle, effect: &Effect) {
    eprintln!("sitless: {effect:?}");
    let result = match effect {
        Effect::ShowWarning { .. } => open_warning_window(app),
        Effect::HideWarning => close_window(app, WARNING_WINDOW),
        Effect::StartBreak { .. } => open_pause_window(app),
        Effect::EndBreak { .. } => close_window(app, PAUSE_WINDOW),
        Effect::PlaySound(s) => {
            sound::play(*s);
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("sitless: could not apply {effect:?}: {e}");
    }
}

/// Run one event through the engine, apply its effects, and send the new
/// view to the tray and the webviews if it changed.
fn dispatch(app: &AppHandle, event: Event) {
    let (effects, view, changed) = {
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().expect("engine lock");
        let effects = engine.handle(event);
        let view = engine.view();
        let old = engine.last_view.replace(view.clone());
        let tray_changed = old.as_ref().map(tray_labels) != Some(tray_labels(&view));
        let view_changed = old.as_ref() != Some(&view);
        (effects, view, (tray_changed, view_changed))
    };
    for effect in &effects {
        apply(app, effect);
    }
    let (tray_changed, view_changed) = changed;
    if tray_changed {
        app.state::<Tray>().show(&view);
    }
    if view_changed {
        let _ = app.emit(VIEW_STATE_EVENT, &view);
    }
}

/// Run `event` off the calling thread. Menu and shortcut handlers must not
/// build windows themselves (that deadlocks on Windows).
fn send(app: &AppHandle, event: Event) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { dispatch(&app, event) });
}

/// Pause, or resume if already paused.
fn toggle_pause(app: &AppHandle) {
    let paused = app
        .state::<Mutex<Engine>>()
        .lock()
        .expect("engine lock")
        .state
        .is_paused();
    let action = if paused {
        UserAction::Resume
    } else {
        UserAction::Pause
    };
    send(app, Event::User(action));
}

/// The scheduler: one tick a second, in Rust.
fn spawn_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            dispatch(&app, Event::Tick);
        }
    });
}

fn build_tray(app: &tauri::App) -> tauri::Result<Tray> {
    let status = MenuItem::with_id(app, "status", "Next break in 30 min", false, None::<&str>)?;
    let take = MenuItem::with_id(
        app,
        "take",
        "Take a break now",
        true,
        Some(TAKE_BREAK_SHORTCUT),
    )?;
    let pause = MenuItem::with_id(app, "pause", "Pause for 1 hour", true, Some(PAUSE_SHORTCUT))?;
    let separator = PredefinedMenuItem::separator(app)?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit Sitless"))?;
    let menu = Menu::with_items(
        app,
        &[&status, &separator, &take, &pause, &separator2, &quit],
    )?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Sitless")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "take" => send(app, Event::User(UserAction::TakeBreakNow)),
            "pause" => toggle_pause(app),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    Ok(Tray {
        icon,
        status,
        pause,
    })
}

#[cfg(desktop)]
fn register_shortcuts(app: &tauri::App) {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let shortcuts = app.global_shortcut();
    let take = shortcuts.on_shortcut(TAKE_BREAK_SHORTCUT, |app, _, e| {
        if e.state() == ShortcutState::Pressed {
            send(app, Event::User(UserAction::TakeBreakNow));
        }
    });
    let pause = shortcuts.on_shortcut(PAUSE_SHORTCUT, |app, _, e| {
        if e.state() == ShortcutState::Pressed {
            toggle_pause(app);
        }
    });
    // Another app may own a shortcut. The tray items still work; Settings
    // will show the error once it exists (ticket #13).
    for (key, result) in [(TAKE_BREAK_SHORTCUT, take), (PAUSE_SHORTCUT, pause)] {
        if let Err(e) = result {
            eprintln!("sitless: could not register {key}: {e}");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    builder
        .manage(Mutex::new(Engine::new()))
        .invoke_handler(tauri::generate_handler![get_view_state, user_action])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let tray = build_tray(app)?;
            app.manage(tray);
            #[cfg(desktop)]
            register_shortcuts(app);
            spawn_scheduler(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            // A tray app keeps running when its last window closes.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event
                && code.is_none()
            {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(minutes: Option<u64>, paused: bool) -> ViewState {
        ViewState {
            minutes_to_break: minutes,
            seconds_to_break: minutes.map(|m| m * 60),
            break_seconds_left: None,
            paused,
            snooze_used: false,
            skip_armed: false,
            next_exercise: NEXT_EXERCISE,
        }
    }

    #[test]
    fn tray_shows_paused_and_offers_resume() {
        let (title, status, pause) = tray_labels(&view(None, true));
        assert_eq!(title, "Paused");
        assert_eq!(status, "Reminders paused");
        assert_eq!(pause, "Resume reminders");
    }

    #[test]
    fn tray_shows_minutes_and_offers_pause() {
        let (title, status, pause) = tray_labels(&view(Some(12), false));
        assert_eq!(title, "12");
        assert_eq!(status, "Next break in 12 min");
        assert_eq!(pause, "Pause for 1 hour");
    }

    #[test]
    fn ui_actions_parse_from_camel_case() {
        let a: UiAction = serde_json::from_str("\"takeBreakNow\"").unwrap();
        assert_eq!(UserAction::from(a), UserAction::TakeBreakNow);
        let a: UiAction = serde_json::from_str("\"dismissWarning\"").unwrap();
        assert_eq!(UserAction::from(a), UserAction::DismissWarning);
        assert!(serde_json::from_str::<UiAction>("\"pause\"").is_err());
    }
}
