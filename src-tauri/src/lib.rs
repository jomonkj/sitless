//! Tauri shell: owns the tray and the pause window, feeds `Tick` into the
//! engine once a second (after the platform's sleep/lock events and idle
//! time) and applies its effects. All scheduling happens
//! here in Rust; the webview only draws the view state it is sent.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use sitless_core::{
    Clock, Config, Effect, Event, Now, Platform, State, SystemClock, Wall, step, tick_events,
};

mod platform;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

const PAUSE_WINDOW: &str = "pause";
const VIEW_STATE_EVENT: &str = "view-state";

/// Snapshot sent to the UI. The UI does no timing of its own.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ViewState {
    minutes_to_break: Option<u64>,
    break_seconds_left: Option<u64>,
}

struct Engine {
    clock: SystemClock,
    state: State,
}

impl Engine {
    fn new() -> Self {
        let clock = SystemClock::new();
        let state = State::new(config_from_env(), clock.now());
        Self { clock, state }
    }

    fn handle(&mut self, event: Event) -> Vec<Effect> {
        let now = Now::new(self.clock.now(), wall_now());
        let (state, effects) = step(&self.state, &event, now);
        self.state = state;
        effects
    }

    fn view(&self) -> ViewState {
        let now = self.clock.now();
        ViewState {
            minutes_to_break: self.state.minutes_to_break(now),
            break_seconds_left: self.state.break_seconds_left(now),
        }
    }
}

/// Local wall time, for local days only (never for durations).
fn wall_now() -> Wall {
    let now = chrono::Local::now();
    Wall::new(now.timestamp(), now.offset().local_minus_utc())
}

/// Default schedule, with `SITLESS_SITTING_SECS` / `SITLESS_BREAK_SECS` /
/// `SITLESS_IDLE_SECS` overrides for trying the break loop without waiting 30 minutes.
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
        idle_limit: secs("SITLESS_IDLE_SECS").unwrap_or(default.idle_limit),
    }
}

struct Tray {
    icon: TrayIcon,
    status: MenuItem<tauri::Wry>,
}

impl Tray {
    fn show(&self, view: &ViewState) {
        let (title, status) = match view.minutes_to_break {
            Some(m) => (m.to_string(), format!("Next break in {m} min")),
            None => ("Break".to_string(), "On a break".to_string()),
        };
        // Title text shows on macOS and Linux; Windows only has the tooltip.
        let _ = self.icon.set_title(Some(&title));
        let _ = self.icon.set_tooltip(Some(&status));
        let _ = self.status.set_text(&status);
    }
}

#[tauri::command]
fn get_view_state(engine: tauri::State<'_, Mutex<Engine>>) -> ViewState {
    engine.lock().expect("engine lock").view()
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

fn close_pause_window(app: &AppHandle) -> tauri::Result<()> {
    match app.get_webview_window(PAUSE_WINDOW) {
        Some(w) => w.close(),
        None => Ok(()),
    }
}

fn apply(app: &AppHandle, effect: &Effect) {
    eprintln!("sitless: {effect:?}");
    let result = match effect {
        Effect::StartBreak { .. } => open_pause_window(app),
        Effect::EndBreak { .. } => close_pause_window(app),
    };
    if let Err(e) = result {
        eprintln!("sitless: could not apply {effect:?}: {e}");
    }
}

/// The scheduler: one tick a second, in Rust.
fn spawn_scheduler(app: AppHandle, tray: Tray, mut platform: Box<dyn Platform + Send>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_view = None;
        loop {
            interval.tick().await;
            let (effects, view) = {
                let engine = app.state::<Mutex<Engine>>();
                let mut engine = engine.lock().expect("engine lock");
                let mut effects = Vec::new();
                for event in tick_events(&mut *platform) {
                    let was_stopped = engine.state.is_stopped();
                    effects.extend(engine.handle(event));
                    if !matches!(event, Event::Tick | Event::IdleFor(_))
                        || was_stopped != engine.state.is_stopped()
                    {
                        log_presence(&event, &engine);
                    }
                }
                (effects, engine.view())
            };
            for effect in &effects {
                apply(&app, effect);
            }
            if last_view.as_ref() != Some(&view) {
                if last_view.as_ref().map(|v: &ViewState| v.minutes_to_break)
                    != Some(view.minutes_to_break)
                {
                    tray.show(&view);
                }
                let _ = app.emit(VIEW_STATE_EVENT, &view);
                last_view = Some(view);
            }
        }
    });
}

/// One log line per sleep/wake/lock/unlock, with the countdown after it,
/// so a `pmset sleepnow` test can read the restart from the log.
fn log_presence(event: &Event, engine: &Engine) {
    let at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let countdown = if engine.state.is_stopped() {
        "countdown stopped".to_string()
    } else {
        match engine.view().minutes_to_break {
            Some(m) => format!("next break in {m} min"),
            None => "on a break".to_string(),
        }
    };
    eprintln!("sitless: {at} {event:?}: {countdown}");
}

fn build_tray(app: &tauri::App) -> tauri::Result<Tray> {
    let status = MenuItem::with_id(app, "status", "Next break in 30 min", false, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit Sitless"))?;
    let menu = Menu::with_items(app, &[&status, &separator, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Sitless")
        .menu(&menu)
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    Ok(Tray { icon, status })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(Engine::new()))
        .invoke_handler(tauri::generate_handler![get_view_state])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let tray = build_tray(app)?;
            let platform = platform::start();
            spawn_scheduler(app.handle().clone(), tray, platform);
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
