//! Tauri shell: owns the tray and the pause window, feeds `Tick` into the
//! engine once a second and applies its effects. All scheduling happens
//! here in Rust; the webview only draws the view state it is sent.

pub mod store;

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use sitless_core::data::{Day, DayStats};
use sitless_core::{Clock, Config, Effect, Event, State, SystemClock, step};
use store::Store;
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
        let (state, effects) = step(&self.state, &event, self.clock.now());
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
    }
}

/// Today's date in the local time zone.
fn local_today() -> Day {
    let d = jiff::ZonedDateTime::now().date();
    Day::new(d.year() as u16, d.month() as u8, d.day() as u8).expect("jiff gives valid dates")
}

/// Where `data.json` lives: the app data folder, or `SITLESS_DATA_DIR`
/// (for trying the app without touching real data).
fn data_path(app: &AppHandle) -> tauri::Result<std::path::PathBuf> {
    let dir = match std::env::var_os("SITLESS_DATA_DIR") {
        Some(dir) => dir.into(),
        None => app.path().app_data_dir()?,
    };
    Ok(dir.join(store::FILE_NAME))
}

fn today_label(stats: DayStats) -> String {
    format!(
        "Today: {} taken, {} skipped",
        stats.breaks_taken, stats.breaks_skipped
    )
}

struct Tray {
    icon: TrayIcon,
    status: MenuItem<tauri::Wry>,
    today: MenuItem<tauri::Wry>,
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

    fn show_today(&self, stats: DayStats) {
        let label = today_label(stats);
        eprintln!("sitless: tray {label}");
        let _ = self.today.set_text(label);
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

fn record(app: &AppHandle, outcome: sitless_core::Outcome) {
    let store = app.state::<Mutex<Store>>();
    let mut store = store.lock().expect("store lock");
    if let Err(e) = store.record(local_today(), outcome) {
        eprintln!("sitless: could not save break history: {e}");
    }
}

fn apply(app: &AppHandle, effect: &Effect) {
    eprintln!("sitless: {effect:?}");
    let result = match effect {
        Effect::StartBreak { .. } => open_pause_window(app),
        Effect::EndBreak { outcome } => {
            record(app, *outcome);
            close_pause_window(app)
        }
    };
    if let Err(e) = result {
        eprintln!("sitless: could not apply {effect:?}: {e}");
    }
}

/// The scheduler: one tick a second, in Rust.
fn spawn_scheduler(app: AppHandle, tray: Tray) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_view = None;
        let mut last_today = None;
        loop {
            interval.tick().await;
            let (effects, view) = {
                let engine = app.state::<Mutex<Engine>>();
                let mut engine = engine.lock().expect("engine lock");
                (engine.handle(Event::Tick), engine.view())
            };
            for effect in &effects {
                apply(&app, effect);
            }
            // Refresh after a break is recorded and when the day changes.
            let today = {
                let store = app.state::<Mutex<Store>>();
                let store = store.lock().expect("store lock");
                store.today(local_today())
            };
            if last_today != Some(today) {
                tray.show_today(today);
                last_today = Some(today);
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

fn build_tray(app: &tauri::App) -> tauri::Result<Tray> {
    let status = MenuItem::with_id(app, "status", "Next break in 30 min", false, None::<&str>)?;
    let today = MenuItem::with_id(
        app,
        "today",
        today_label(DayStats::default()),
        false,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit Sitless"))?;
    let menu = Menu::with_items(app, &[&status, &today, &separator, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Sitless")
        .menu(&menu)
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    Ok(Tray {
        icon,
        status,
        today,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(Engine::new()))
        .invoke_handler(tauri::generate_handler![get_view_state])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let path = data_path(app.handle())?;
            let store = Store::open(path.clone());
            match store.problem() {
                Some(problem) => eprintln!("sitless: {}: {problem}", path.display()),
                None => eprintln!("sitless: break history in {}", path.display()),
            }
            app.manage(Mutex::new(store));
            let tray = build_tray(app)?;
            spawn_scheduler(app.handle().clone(), tray);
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
