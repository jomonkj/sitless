//! Tauri shell: owns the tray and the pause windows (one per monitor),
//! feeds `Tick` into the engine once a second (after the platform's
//! sleep/lock events and idle time) and applies its effects. All scheduling happens
//! here in Rust; the webview only draws the view state it is sent.

mod checkin;
pub mod config_file;
mod monitors;
mod platform;
mod settings;
pub mod store;
mod updates;

use std::sync::Mutex;
use std::time::Duration;

use monitors::{Layout, Screen};
use serde::Serialize;
use sitless_core::data::{Day, DayStats};
use sitless_core::settings::Settings;
use sitless_core::update::{Check, UpdateEvent};
use sitless_core::{
    BUILTIN_EXERCISES, Clock, Config, Effect, Event, Now, Platform, SAFETY_LINE, State,
    SystemClock, Wall, step, tick_events,
};
use store::Store;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

const PAUSE_PREFIX: &str = "pause-";
const VIEW_STATE_EVENT: &str = "view-state";
const HISTORY_MENU_ID: &str = "history";
const MENU_CHECK_NOW: &str = "check-updates";
const MENU_AUTO_CHECK: &str = "auto-check-updates";
const MENU_SETTINGS: &str = "settings";

/// Snapshot sent to the UI. The UI does no timing of its own.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ViewState {
    minutes_to_break: Option<u64>,
    break_seconds_left: Option<u64>,
    break_seconds_total: Option<u64>,
    exercise: Option<ExerciseView>,
}

/// The exercise for the current break, shown on the main monitor.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ExerciseView {
    name: &'static str,
    why: &'static str,
    steps: [&'static str; 3],
    safety: &'static str,
}

struct Engine {
    clock: SystemClock,
    state: State,
    /// Length of the current break, for the countdown ring.
    break_total: Option<u64>,
}

impl Engine {
    fn new(config: Config) -> Self {
        let clock = SystemClock::new();
        let state = State::new(config, clock.now());
        Self {
            clock,
            state,
            break_total: None,
        }
    }

    fn handle(&mut self, event: Event) -> Vec<Effect> {
        let now = Now::new(self.clock.now(), wall_now());
        let (state, effects) = step(&self.state, &event, now);
        self.state = state;
        for effect in &effects {
            self.break_total = match effect {
                Effect::StartBreak { duration, .. } => Some(duration.as_secs()),
                Effect::EndBreak { .. } => None,
            };
        }
        effects
    }

    fn view(&self) -> ViewState {
        let now = self.clock.now();
        ViewState {
            minutes_to_break: self.state.minutes_to_break(now),
            break_seconds_left: self.state.break_seconds_left(now),
            break_seconds_total: self.break_total,
            exercise: self
                .state
                .current_exercise()
                .and_then(|i| BUILTIN_EXERCISES.get(i))
                .map(|e| ExerciseView {
                    name: e.name,
                    why: e.why,
                    steps: e.steps,
                    safety: SAFETY_LINE,
                }),
        }
    }
}

/// Local wall time, for local days only (never for durations).
fn wall_now() -> Wall {
    let now = jiff::ZonedDateTime::now();
    Wall::new(now.timestamp().as_second(), now.offset().seconds())
}

/// The schedule for `settings`, with `SITLESS_SITTING_SECS` /
/// `SITLESS_BREAK_SECS` / `SITLESS_IDLE_SECS` overrides for trying the
/// break loop without waiting 15 minutes or more.
fn schedule(settings: &Settings) -> Config {
    let secs = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&s| s > 0)
            .map(Duration::from_secs)
    };
    let default = settings.schedule();
    Config {
        sitting: secs("SITLESS_SITTING_SECS").unwrap_or(default.sitting),
        short_break: secs("SITLESS_BREAK_SECS").unwrap_or(default.short_break),
        idle_limit: secs("SITLESS_IDLE_SECS").unwrap_or(default.idle_limit),
    }
}

/// Today's date in the local time zone.
pub(crate) fn local_today() -> Day {
    let d = jiff::ZonedDateTime::now().date();
    Day::new(d.year() as u16, d.month() as u8, d.day() as u8).expect("jiff gives valid dates")
}

/// Where `data.json` and `config.toml` live: the app data folder, or
/// `SITLESS_DATA_DIR` (for trying the app without touching real data).
fn data_dir(app: &AppHandle) -> tauri::Result<std::path::PathBuf> {
    match std::env::var_os("SITLESS_DATA_DIR") {
        Some(dir) => Ok(dir.into()),
        None => app.path().app_data_dir(),
    }
}

/// The tray's "Check for updates automatically" item, kept in step with
/// `general.check_for_updates`.
struct AutoCheckItem(CheckMenuItem<tauri::Wry>);

/// Use new settings from now on: the engine's schedule and the updater.
fn use_settings(app: &AppHandle, settings: &Settings) {
    let effects = {
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().expect("engine lock");
        engine.handle(Event::ConfigChanged(schedule(settings)))
    };
    for effect in &effects {
        apply(app, effect);
    }
    let on = settings.general.check_for_updates;
    if updates::is_enabled(app) != on {
        updates::send(app, UpdateEvent::SetEnabled(on));
    }
    if let Some(item) = app.try_state::<AutoCheckItem>() {
        let _ = item.0.set_checked(on);
    }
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

/// Pause windows that are open now, and the screens they cover.
#[derive(Default)]
struct PauseWindows {
    layout: Option<Layout>,
    /// Bumped on every re-open so new labels never clash with windows
    /// that are still closing.
    generation: u64,
}

fn current_layout(app: &AppHandle) -> tauri::Result<Layout> {
    let screen = |m: &tauri::Monitor| Screen {
        x: m.position().x,
        y: m.position().y,
        width: m.size().width,
        height: m.size().height,
    };
    let screens = app.available_monitors()?.iter().map(screen).collect();
    let primary = app.primary_monitor()?.as_ref().map(screen);
    Ok(Layout::new(screens, primary))
}

fn close_pause_windows(app: &AppHandle) -> tauri::Result<()> {
    for (label, window) in app.webview_windows() {
        if label.starts_with(PAUSE_PREFIX) {
            window.close()?;
        }
    }
    app.state::<Mutex<PauseWindows>>()
        .lock()
        .expect("pause lock")
        .layout = None;
    Ok(())
}

/// Closes any pause windows and opens one per screen in `layout`. The main
/// screen gets the exercise; the others only the countdown.
fn open_pause_windows(app: &AppHandle, layout: Layout) -> tauri::Result<()> {
    close_pause_windows(app)?;
    let generation = {
        let pause = app.state::<Mutex<PauseWindows>>();
        let mut pause = pause.lock().expect("pause lock");
        pause.generation += 1;
        pause.layout = Some(layout.clone());
        pause.generation
    };
    let mut main_window = None;
    for (i, (screen, is_main)) in layout.screens().enumerate() {
        let url = format!("index.html#/pause?main={}", u8::from(is_main));
        let window = WebviewWindowBuilder::new(
            app,
            format!("{PAUSE_PREFIX}{generation}-{i}"),
            WebviewUrl::App(url.into()),
        )
        .title("Sitless break")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .focused(is_main)
        .build()?;
        // Physical units from the monitor avoid mixed-DPI errors.
        window.set_position(PhysicalPosition::new(screen.x, screen.y))?;
        window.set_size(PhysicalSize::new(screen.width, screen.height))?;
        window.set_visible_on_all_workspaces(true)?;
        window.show()?;
        if is_main {
            main_window = Some(window);
        }
    }
    match main_window {
        Some(w) => w.set_focus(),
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

/// Tauri has no monitor-changed event, so during a break each tick
/// compares the screens with the ones the windows were made for.
fn follow_monitor_changes(app: &AppHandle) -> tauri::Result<()> {
    let opened = app
        .state::<Mutex<PauseWindows>>()
        .lock()
        .expect("pause lock")
        .layout
        .clone();
    let Some(opened) = opened else {
        return Ok(());
    };
    let now = current_layout(app)?;
    if now != opened {
        eprintln!("sitless: monitors changed during a break; re-creating pause windows");
        open_pause_windows(app, now)?;
    }
    Ok(())
}

fn apply(app: &AppHandle, effect: &Effect) {
    eprintln!("sitless: {effect:?}");
    let result = match effect {
        Effect::StartBreak { .. } => current_layout(app).and_then(|l| open_pause_windows(app, l)),
        Effect::EndBreak { outcome } => {
            record(app, *outcome);
            checkin::history_changed(app);
            let closed = close_pause_windows(app);
            if *outcome == sitless_core::Outcome::Taken {
                checkin::after_taken_break(app);
            }
            closed
        }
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
        let mut last_today = None;
        let mut sitting = checkin::SittingTime::new();
        // Sitting phase since the last tick: not on a break, not asleep or locked.
        let mut was_sitting = false;
        loop {
            interval.tick().await;
            sitting.tick(&app, was_sitting);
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
                was_sitting =
                    !engine.state.is_stopped() && engine.state.current_exercise().is_none();
                (effects, engine.view())
            };
            for effect in &effects {
                apply(&app, effect);
            }
            // Refresh after a break is recorded and when the day changes;
            // not for sitting time, which changes every second.
            let today = {
                let store = app.state::<Mutex<Store>>();
                let store = store.lock().expect("store lock");
                store.today(local_today())
            };
            let counts = (today.breaks_taken, today.breaks_skipped);
            if last_today != Some(counts) {
                tray.show_today(today);
                last_today = Some(counts);
            }
            if view.break_seconds_left.is_some()
                && let Err(e) = follow_monitor_changes(&app)
            {
                eprintln!("sitless: could not check monitors: {e}");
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

/// Write sitting time that is still only in memory.
fn save_on_exit(app: &AppHandle) {
    if let Some(store) = app.try_state::<Mutex<Store>>()
        && let Err(e) = store.lock().expect("store lock").save()
    {
        eprintln!("sitless: could not save on quit: {e}");
    }
}

fn on_menu(app: &AppHandle, event: &MenuEvent, auto_check: &CheckMenuItem<tauri::Wry>) {
    match event.id().as_ref() {
        MENU_SETTINGS => {
            if let Err(e) = settings::open_window(app) {
                eprintln!("sitless: could not open settings: {e}");
            }
        }
        HISTORY_MENU_ID => {
            if let Err(e) = checkin::open_history(app) {
                eprintln!("sitless: could not open History: {e}");
            }
        }
        MENU_CHECK_NOW => updates::send(app, UpdateEvent::CheckRequested(Check::Manual)),
        MENU_AUTO_CHECK => {
            // The OS has already flipped the check mark; follow it and
            // save it to config.toml.
            let on = auto_check.is_checked().unwrap_or(!updates::is_enabled(app));
            settings::set_check_for_updates(app, on);
        }
        _ => {}
    }
}

/// One log line per sleep/wake/lock/unlock, with the countdown after it,
/// so a `pmset sleepnow` test can read the restart from the log.
fn log_presence(event: &Event, engine: &Engine) {
    let at = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S");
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
    let today = MenuItem::with_id(
        app,
        "today",
        today_label(DayStats::default()),
        false,
        None::<&str>,
    )?;
    let history = MenuItem::with_id(app, HISTORY_MENU_ID, "History", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let settings = MenuItem::with_id(app, MENU_SETTINGS, "Settings…", true, Some("CmdOrCtrl+,"))?;
    let check_now = MenuItem::with_id(
        app,
        MENU_CHECK_NOW,
        "Check for updates…",
        true,
        None::<&str>,
    )?;
    let auto_check = CheckMenuItem::with_id(
        app,
        MENU_AUTO_CHECK,
        "Check for updates automatically",
        true,
        updates::is_enabled(app.handle()),
        None::<&str>,
    )?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit Sitless"))?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &today,
            &history,
            &separator,
            &settings,
            &check_now,
            &auto_check,
            &separator2,
            &quit,
        ],
    )?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Sitless")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event({
            let auto_check = auto_check.clone();
            move |app, event| on_menu(app, &event, &auto_check)
        });
    app.manage(AutoCheckItem(auto_check));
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
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Mutex::new(PauseWindows::default()))
        .manage(checkin::PendingPain::default())
        .invoke_handler(tauri::generate_handler![
            get_view_state,
            settings::get_settings,
            settings::save_settings,
            settings::export_settings,
            settings::import_settings,
            checkin::answer_pain,
            checkin::get_history,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let dir = data_dir(app.handle())?;
            let config_path = dir.join(settings::FILE_NAME);
            let config = settings::open_file(config_path.clone());
            app.manage(Mutex::new(Engine::new(schedule(config.settings()))));
            app.manage(Mutex::new(updates::Updates::new(
                config.settings().general.check_for_updates,
            )));
            app.manage(Mutex::new(config));
            match settings::watch(app.handle(), config_path) {
                Ok(watcher) => {
                    app.manage(watcher);
                }
                Err(e) => eprintln!("sitless: config.toml changes will not reload: {e}"),
            }
            let path = dir.join(store::FILE_NAME);
            let store = Store::open(path.clone());
            match store.problem() {
                Some(problem) => eprintln!("sitless: {}: {problem}", path.display()),
                None => eprintln!("sitless: break history in {}", path.display()),
            }
            app.manage(Mutex::new(store));
            let tray = build_tray(app)?;
            let platform = platform::start();
            spawn_scheduler(app.handle().clone(), tray, platform);
            updates::spawn_daily_check(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                save_on_exit(app);
            }
            // A tray app keeps running when its last window closes.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event
                && code.is_none()
            {
                api.prevent_exit();
            }
        });
}
