//! Tauri shell: owns the tray, the warning window, the pause windows (one
//! per monitor), the global shortcuts and the sounds. Once a second it
//! feeds the platform's sleep/lock events, the idle time and a `Tick` into
//! the engine; it forwards the user's clicks and key presses as
//! `UserAction`s, and applies the effects. All scheduling happens here in
//! Rust; the webview only draws the view state it is sent.

mod break_log;
mod checkin;
pub mod config_file;
mod first_run;
mod monitors;
mod platform;
mod settings;
mod shortcuts;
mod sound;
pub mod store;
mod updates;

use std::sync::Mutex;
use std::time::Duration;

use monitors::{Layout, Screen};
use serde::{Deserialize, Serialize};
use sitless_core::data::{Day, DayStats};
use sitless_core::settings::{ExerciseSetting, Settings, SoundAndKeys, Theme};
use sitless_core::update::UpdateEvent;
use sitless_core::{
    BreakKind, Clock, Config, Effect, Event, Now, Platform, Progress, SAFETY_LINE, SittingTime,
    State, SystemClock, UserAction, WALKING_BREAK, Wall, step, tick_events,
};
use store::Store;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

const PAUSE_PREFIX: &str = "pause-";
const WARNING_WINDOW: &str = "warning";
const VIEW_STATE_EVENT: &str = "view-state";
const HISTORY_MENU_ID: &str = "history";
const MENU_SETTINGS: &str = "settings";

/// Snapshot sent to the UI. The UI does no timing of its own.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ViewState {
    minutes_to_break: Option<u64>,
    seconds_to_break: Option<u64>,
    break_seconds_left: Option<u64>,
    break_seconds_total: Option<u64>,
    /// `"short"` or `"long"` during a break.
    break_kind: Option<&'static str>,
    exercise: Option<ExerciseView>,
    /// Name of the exercise the next break will use, for the warning.
    next_exercise: String,
    paused: bool,
    /// Outside active hours or days.
    quiet: bool,
    /// Short breaks before the long one; 0 when the next break is long,
    /// `None` when long breaks are off.
    breaks_until_long: Option<u32>,
    /// The break is due and waits for a meeting or full-screen app to
    /// leave the front.
    after_meeting: bool,
    snooze_used: bool,
    skip_armed: bool,
    /// False while the first-run screen waits for **I understand, start**.
    started: bool,
}

/// The exercise for the current break, shown on the main monitor.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ExerciseView {
    name: String,
    why: String,
    steps: Vec<String>,
    safety: &'static str,
}

struct Engine {
    clock: SystemClock,
    state: State,
    /// Length of the current break, for the countdown ring.
    break_total: Option<u64>,
    /// Last view sent, so the UI and tray are only updated on change.
    last_view: Option<ViewState>,
    /// Apps that hold a due break while in front (`meetings.apps`).
    meeting_apps: Vec<String>,
    /// The exercise list (`exercises.list`); the engine's indices point here.
    exercises: Vec<ExerciseSetting>,
    /// When the current countdown is due, for the break-start log line.
    break_log: break_log::BreakLog,
}

impl Engine {
    /// `started` is false on first run: nothing counts down until the
    /// first-run screen's Start.
    fn new(settings: &Settings, started: bool) -> Self {
        let config = schedule(settings);
        let clock = SystemClock::new();
        let state = if started {
            State::new(config, clock.now())
        } else {
            State::before_first_run(config)
        };
        Self {
            clock,
            state,
            break_total: None,
            last_view: None,
            meeting_apps: settings.meetings.apps.clone(),
            exercises: settings.exercises.list.clone(),
            break_log: break_log::BreakLog::default(),
        }
    }

    /// Carry on from before a restart: the saved exercise and long-break
    /// progress, and whether today's pain check-in was answered.
    fn resume(mut self, progress: Progress, pain_answered_today: bool) -> Self {
        self.state = self.state.with_progress(progress);
        if pain_answered_today {
            self.state = self.state.with_pain_answered(wall_now());
        }
        self
    }

    /// One reading of both clocks, shared by everything one step does.
    fn now(&self) -> Now {
        Now::new(self.clock.now(), wall_now())
    }

    /// Step the engine and log each break start against its due time
    /// (`scripts/measure/timer.sh` reads these lines).
    fn handle_and_log(&mut self, event: Event, now: Now) -> Vec<Effect> {
        let scheduled = event != Event::User(UserAction::TakeBreakNow);
        let effects = self.handle(event, now);
        if effects
            .iter()
            .any(|e| matches!(e, Effect::StartBreak { .. }))
        {
            let now = jiff::ZonedDateTime::now();
            let line = self
                .break_log
                .break_started(scheduled, now.timestamp().as_millisecond());
            eprintln!("sitless: {} {line}", now.strftime("%Y-%m-%d %H:%M:%S"));
        }
        self.break_log.follow(
            self.state.break_due(),
            self.state.waiting_for_app(now.mono),
            now.mono,
            jiff::Timestamp::now().as_millisecond(),
        );
        effects
    }

    fn handle(&mut self, event: Event, now: Now) -> Vec<Effect> {
        let (state, effects) = step(&self.state, &event, now);
        self.state = state;
        for effect in &effects {
            match effect {
                Effect::StartBreak { duration, .. } => {
                    self.break_total = Some(duration.as_secs());
                }
                Effect::EndBreak { .. } => self.break_total = None,
                _ => {}
            }
        }
        effects
    }

    /// What a break of `kind` shows: the walking break for a long one,
    /// exercise `index` of the user's list for a short one.
    fn exercise(&self, kind: BreakKind, index: usize) -> Option<ExerciseView> {
        let view = |name: &str, why: &str, steps: Vec<String>| ExerciseView {
            name: name.to_string(),
            why: why.to_string(),
            steps,
            safety: SAFETY_LINE,
        };
        match kind {
            BreakKind::Long => Some(view(
                WALKING_BREAK.name,
                WALKING_BREAK.why,
                WALKING_BREAK.steps.iter().map(|s| s.to_string()).collect(),
            )),
            BreakKind::Short => self
                .exercises
                .get(index)
                .map(|e| view(&e.name, &e.why, e.steps.clone())),
        }
    }

    fn view(&self) -> ViewState {
        let now = self.clock.now();
        ViewState {
            minutes_to_break: self.state.minutes_to_break(now),
            seconds_to_break: self.state.seconds_to_break(now),
            break_seconds_left: self.state.break_seconds_left(now),
            break_seconds_total: self.break_total,
            break_kind: self.state.current_break_kind().map(|k| match k {
                BreakKind::Short => "short",
                BreakKind::Long => "long",
            }),
            exercise: self
                .state
                .current_break_kind()
                .zip(self.state.current_exercise())
                .and_then(|(kind, i)| self.exercise(kind, i)),
            next_exercise: self
                .exercise(self.state.next_break_kind(), self.state.next_exercise())
                .map_or_else(String::new, |e| e.name),
            paused: self.state.is_paused(),
            quiet: self.state.is_quiet(),
            breaks_until_long: self.state.breaks_until_long(),
            after_meeting: self.state.waiting_for_app(now),
            snooze_used: self.state.snooze_used(),
            skip_armed: self.state.skip_armed(),
            started: self.state.is_started(),
        }
    }
}

/// Minutes to the next break, as the tray shows it.
fn minutes_to_break(app: &AppHandle) -> Option<u64> {
    let engine = app.state::<Mutex<Engine>>();
    let engine = engine.lock().expect("engine lock");
    engine.state.minutes_to_break(engine.clock.now())
}

fn is_started(app: &AppHandle) -> bool {
    app.try_state::<Mutex<Engine>>()
        .is_some_and(|e| e.lock().expect("engine lock").state.is_started())
}

/// Local wall time, for local days only (never for durations).
fn wall_now() -> Wall {
    let now = jiff::ZonedDateTime::now();
    Wall::new(now.timestamp().as_second(), now.offset().seconds())
}

/// A developer override from the environment. Read only in debug builds,
/// so a release build always follows `config.toml` and the app data folder.
pub(crate) fn dev_env(name: &str) -> Option<std::ffi::OsString> {
    if cfg!(debug_assertions) {
        std::env::var_os(name)
    } else {
        None
    }
}

/// The schedule for `settings`. Debug builds also read
/// `SITLESS_SITTING_SECS` / `SITLESS_BREAK_SECS` / `SITLESS_IDLE_SECS`, for
/// trying the break loop without waiting 15 minutes or more.
fn schedule(settings: &Settings) -> Config {
    let secs = |name: &str| {
        dev_env(name)
            .and_then(|v| v.into_string().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&s| s > 0)
            .map(Duration::from_secs)
    };
    let default = settings.schedule();
    Config {
        sitting: secs("SITLESS_SITTING_SECS").unwrap_or(default.sitting),
        short_break: secs("SITLESS_BREAK_SECS").unwrap_or(default.short_break),
        idle_limit: secs("SITLESS_IDLE_SECS").unwrap_or(default.idle_limit),
        ..default
    }
}

/// Today's date in the local time zone.
pub(crate) fn local_today() -> Day {
    wall_now().local_date()
}

/// Bring window `label` to the front, or open it at `index.html#/{route}`:
/// centred, `size` logical pixels, focused, and zoomable with Cmd/Ctrl +
/// and - for large text. `configure` adds anything else. Returns the new
/// window, for the caller to finish setting up, or `None` if it was
/// already open.
pub(crate) fn open_or_focus(
    app: &AppHandle,
    label: &str,
    route: &str,
    title: &str,
    size: (f64, f64),
    configure: impl FnOnce(
        WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
    ) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
) -> tauri::Result<Option<WebviewWindow>> {
    if let Some(window) = app.get_webview_window(label) {
        window.unminimize()?;
        window.show()?;
        bring_to_front(&window)?;
        return Ok(None);
    }
    let builder = WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App(format!("index.html#/{route}").into()),
    )
    .title(title)
    .zoom_hotkeys_enabled(true)
    .inner_size(size.0, size.1)
    .center()
    .focused(true);
    let window = configure(builder).build()?;
    bring_to_front(&window)?;
    Ok(Some(window))
}

/// Focus `window` in front of other apps' windows. A tray app (macOS
/// Accessory policy) is not the active app, so focusing its window alone
/// can leave it behind the app the user is in.
fn bring_to_front(window: &WebviewWindow) -> tauri::Result<()> {
    window.set_focus()?;
    #[cfg(target_os = "macos")]
    platform::bring_to_front(window);
    Ok(())
}

/// Where `data.json` and `config.toml` live: the app data folder, or in a
/// debug build `SITLESS_DATA_DIR` (for trying the app without touching
/// real data).
fn data_dir(app: &AppHandle) -> tauri::Result<std::path::PathBuf> {
    match dev_env("SITLESS_DATA_DIR") {
        Some(dir) => Ok(dir.into()),
        None => app.path().app_data_dir(),
    }
}

/// The theme, sound and shortcuts from `settings`; at start and on every change.
fn use_look_sound_and_keys(app: &AppHandle, settings: &Settings) {
    app.set_theme(match settings.general.theme {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    });
    sound::set_volume(settings.sound_volume());
    shortcuts::apply(app, &settings.sound_and_keys);
    if let Some(tray) = app.try_state::<Tray>() {
        tray.show_shortcuts(&settings.sound_and_keys);
    }
}

/// Use new settings from now on: the engine's schedule, the updater,
/// the look, sound and shortcuts, and start at login (the first-run
/// screen sets that one when it finishes).
fn use_settings(app: &AppHandle, settings: &Settings) {
    use_look_sound_and_keys(app, settings);
    {
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().expect("engine lock");
        engine.meeting_apps.clone_from(&settings.meetings.apps);
        engine.exercises.clone_from(&settings.exercises.list);
    }
    dispatch(app, Event::ConfigChanged(schedule(settings)));
    if is_started(app) {
        first_run::set_start_at_login(app, settings.general.start_at_login);
    }
    let on = settings.general.check_for_updates;
    if updates::is_enabled(app) != on {
        updates::send(app, UpdateEvent::SetEnabled(on));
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
    long_break: MenuItem<tauri::Wry>,
    today: MenuItem<tauri::Wry>,
    take: MenuItem<tauri::Wry>,
    pause: MenuItem<tauri::Wry>,
}

/// What the tray shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrayLabels {
    title: String,
    status: String,
    /// When the next long break comes.
    long_break: String,
    pause: &'static str,
}

fn tray_labels(view: &ViewState) -> TrayLabels {
    let pause = if view.paused {
        "Resume reminders"
    } else {
        "Pause for 1 hour"
    };
    let (title, status) = match (view.paused, view.minutes_to_break) {
        _ if !view.started => ("Sitless".to_string(), "Not started yet".to_string()),
        (true, _) => ("Paused".to_string(), "Reminders paused".to_string()),
        (false, _) if view.quiet => ("Off".to_string(), "Outside active hours".to_string()),
        (false, _) if view.after_meeting => (
            "After meeting".to_string(),
            "Break starts when you leave the meeting or full-screen app".to_string(),
        ),
        (false, Some(m)) => (m.to_string(), format!("Next break in {m} min")),
        (false, None) => ("Break".to_string(), "On a break".to_string()),
    };
    let long_break = match view.breaks_until_long {
        None => "Long breaks off".to_string(),
        Some(0) => "Next break is a long break".to_string(),
        Some(1) => "Long break after 1 more break".to_string(),
        Some(n) => format!("Long break after {n} more breaks"),
    };
    TrayLabels {
        title,
        status,
        long_break,
        pause,
    }
}

impl Tray {
    fn show(&self, view: &ViewState) {
        let labels = tray_labels(view);
        // Title text shows on macOS and Linux; Windows only has the tooltip.
        let _ = self.icon.set_title(Some(&labels.title));
        let _ = self.icon.set_tooltip(Some(&labels.status));
        let _ = self.status.set_text(&labels.status);
        let _ = self.long_break.set_text(&labels.long_break);
        let _ = self.pause.set_text(labels.pause);
    }

    /// Show the global shortcuts next to their menu items.
    fn show_shortcuts(&self, keys: &SoundAndKeys) {
        let _ = self
            .take
            .set_accelerator(Some(keys.take_break_shortcut.as_str()));
        let _ = self
            .pause
            .set_accelerator(Some(keys.pause_shortcut.as_str()));
    }

    fn show_today(&self, stats: DayStats) {
        let label = today_label(stats);
        eprintln!("sitless: tray {label}");
        let _ = self.today.set_text(label);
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
        // Cmd/Ctrl + and - zoom the page, for large text.
        .zoom_hotkeys_enabled(true)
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
        #[cfg(target_os = "macos")]
        platform::cover_menu_bar_and_dock(&window);
        window.show()?;
        if is_main {
            main_window = Some(window);
        }
    }
    match main_window {
        Some(w) => bring_to_front(&w),
        None => Ok(()),
    }
}

/// Count a finished break on `day`, in memory; `Effect::Persist` saves it.
fn record(app: &AppHandle, day: Day, outcome: sitless_core::Outcome) {
    let store = app.state::<Mutex<Store>>();
    store.lock().expect("store lock").count(day, outcome);
}

/// `Effect::Persist`: save the history and the engine's progress.
fn persist(app: &AppHandle, progress: Progress) {
    let saved = {
        let store = app.state::<Mutex<Store>>();
        let mut store = store.lock().expect("store lock");
        store.persist(progress)
    };
    if let Err(e) = saved {
        eprintln!("sitless: could not save break history: {e}");
    }
    checkin::history_changed(app);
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

/// The small notice in the top-right corner of the main screen. It does
/// not take focus, so it never steals the user's typing.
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

/// Carry out one effect. `day` is the local date of the step that made it.
fn apply(app: &AppHandle, effect: &Effect, day: Day) {
    eprintln!("sitless: {effect:?}");
    let result = match effect {
        Effect::ShowWarning { .. } => open_warning_window(app),
        Effect::HideWarning => close_window(app, WARNING_WINDOW),
        Effect::StartBreak { .. } => current_layout(app).and_then(|l| open_pause_windows(app, l)),
        Effect::EndBreak { outcome } => {
            record(app, day, *outcome);
            close_pause_windows(app)
        }
        Effect::PlaySound(s) => {
            sound::play(*s);
            Ok(())
        }
        Effect::AskPain => {
            checkin::ask_pain(app);
            Ok(())
        }
        Effect::Persist(progress) => {
            persist(app, *progress);
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("sitless: could not apply {effect:?}: {e}");
    }
}

/// Run one event through the engine now; see [`dispatch_all`].
fn dispatch(app: &AppHandle, event: Event) {
    let now = app
        .state::<Mutex<Engine>>()
        .lock()
        .expect("engine lock")
        .now();
    dispatch_all(app, now, [event]);
}

/// Run events through the engine in order, all at `now`, apply their
/// effects, and send the new view to the tray and the webviews if it changed.
fn dispatch_all(app: &AppHandle, now: Now, events: impl IntoIterator<Item = Event>) {
    let day = now.wall.map_or_else(local_today, Wall::local_date);
    let (effects, view, tray_changed, view_changed) = {
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().expect("engine lock");
        let mut effects = Vec::new();
        for event in events {
            let was_stopped = engine.state.is_stopped();
            effects.extend(engine.handle_and_log(event, now));
            if matches!(
                event,
                Event::Sleep | Event::Wake | Event::Lock | Event::Unlock
            ) || was_stopped != engine.state.is_stopped()
            {
                log_presence(&event, &engine);
            }
        }
        let view = engine.view();
        let old = engine.last_view.replace(view.clone());
        let tray_changed = old.as_ref().map(tray_labels) != Some(tray_labels(&view));
        let view_changed = old.as_ref() != Some(&view);
        (effects, view, tray_changed, view_changed)
    };
    for effect in &effects {
        apply(app, effect, day);
    }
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
fn spawn_scheduler(app: AppHandle, mut platform: Box<dyn Platform + Send>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_today = None;
        let mut sitting = SittingTime::new();
        let mut saver = checkin::SittingSaver::default();
        // The engine was sitting since the last tick (see `State::is_sitting`).
        let mut was_sitting = false;
        loop {
            interval.tick().await;
            // One reading of the clocks for the engine and the store.
            let (now, apps) = {
                let engine = app.state::<Mutex<Engine>>();
                let engine = engine.lock().expect("engine lock");
                (engine.now(), engine.meeting_apps.clone())
            };
            let day = now.wall.map_or_else(local_today, Wall::local_date);
            saver.add(&app, day, sitting.tick(now.mono, was_sitting));
            dispatch_all(&app, now, tick_events(&mut *platform, &apps));
            was_sitting = app
                .state::<Mutex<Engine>>()
                .lock()
                .expect("engine lock")
                .state
                .is_sitting();
            // Refresh after a break is recorded and when the day changes;
            // not for sitting time, which changes every second.
            let today = {
                let store = app.state::<Mutex<Store>>();
                let store = store.lock().expect("store lock");
                store.today(day)
            };
            let counts = (today.breaks_taken, today.breaks_skipped);
            if last_today != Some(counts) {
                app.state::<Tray>().show_today(today);
                last_today = Some(counts);
            }
            if let Err(e) = follow_monitor_changes(&app) {
                eprintln!("sitless: could not check monitors: {e}");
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

fn on_menu(app: &AppHandle, event: &MenuEvent) {
    match event.id().as_ref() {
        MENU_SETTINGS => {
            if let Err(e) = settings::open_window(app) {
                eprintln!("sitless: could not open settings: {e}");
            }
        }
        "take" => send(app, Event::User(UserAction::TakeBreakNow)),
        "pause" => toggle_pause(app),
        HISTORY_MENU_ID => {
            if let Err(e) = checkin::open_history(app) {
                eprintln!("sitless: could not open History: {e}");
            }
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
    } else if engine.state.is_quiet() {
        "outside active hours".to_string()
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
    let long_break = MenuItem::with_id(app, "long-break", "Long breaks off", false, None::<&str>)?;
    // Shortcuts are shown by `Tray::show_shortcuts` once settings are applied.
    let take = MenuItem::with_id(app, "take", "Take a break now", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause for 1 hour", true, None::<&str>)?;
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
    let separator3 = PredefinedMenuItem::separator(app)?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit Sitless"))?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &long_break,
            &today,
            &history,
            &separator,
            &take,
            &pause,
            &separator2,
            &settings,
            &separator3,
            &quit,
        ],
    )?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Sitless")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| on_menu(app, &event));
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    Ok(Tray {
        icon,
        status,
        long_break,
        today,
        take,
        pause,
    })
}

/// Open `config.toml` in a text editor.
#[tauri::command]
fn open_config_file(
    config: tauri::State<'_, Mutex<config_file::ConfigFile>>,
) -> Result<(), String> {
    let path = config.lock().expect("config lock").path().to_path_buf();
    // A .toml file often has no app of its own, so ask for a text editor.
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg("-t").arg(&path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = std::process::Command::new("notepad.exe");
        c.arg(&path);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&path);
        c
    };
    command
        .spawn()
        .map(drop)
        .map_err(|e| format!("could not open {}: {e}", path.display()))
}

/// **Delete all data**: break history and pain answers. Settings stay.
/// The window asks for a second click before it calls this.
#[tauri::command]
fn delete_all_data(app: AppHandle) -> Result<(), String> {
    {
        let store = app.state::<Mutex<Store>>();
        let mut store = store.lock().expect("store lock");
        store
            .delete_all_data()
            .map_err(|e| format!("could not delete the data: {e}"))?;
    }
    eprintln!("sitless: break history and pain answers deleted");
    checkin::history_changed(&app);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ));
    builder
        .manage(Mutex::new(PauseWindows::default()))
        .manage(checkin::PendingPain::default())
        .manage(shortcuts::Shortcuts::default())
        .invoke_handler(tauri::generate_handler![
            get_view_state,
            settings::get_settings,
            settings::save_settings,
            settings::export_settings,
            settings::import_settings,
            open_config_file,
            delete_all_data,
            user_action,
            checkin::answer_pain,
            checkin::get_history,
            first_run::get_first_run,
            first_run::finish_first_run,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let dir = data_dir(app.handle())?;
            let config_path = dir.join(settings::FILE_NAME);
            let config = settings::open_file(config_path.clone());
            let path = dir.join(store::FILE_NAME);
            let store = Store::open(path.clone());
            match store.problem() {
                Some(problem) => eprintln!("sitless: {}: {problem}", path.display()),
                None => eprintln!("sitless: break history in {}", path.display()),
            }
            let started = store.first_run_done();
            let start_at_login = config.settings().general.start_at_login;
            let initial = config.settings().clone();
            let pain_answered = store.today(local_today()).pain_answered;
            app.manage(Mutex::new(
                Engine::new(config.settings(), started).resume(store.progress(), pain_answered),
            ));
            app.manage(Mutex::new(updates::Updates::new(
                config.settings().general.check_for_updates,
            )));
            app.manage(Mutex::new(config));
            app.manage(Mutex::new(store));
            let tray = build_tray(app)?;
            app.manage(tray);
            // After the tray: a reload updates it.
            match settings::watch(app.handle(), config_path) {
                Ok(watcher) => {
                    app.manage(watcher);
                }
                Err(e) => eprintln!("sitless: config.toml changes will not reload: {e}"),
            }
            use_look_sound_and_keys(app.handle(), &initial);
            if started {
                // Follow config.toml, and point the login item at this
                // copy of the app if it moved.
                first_run::set_start_at_login(app.handle(), start_at_login);
            } else if let Err(e) = first_run::open_window(app.handle()) {
                eprintln!("sitless: could not open the first-run screen: {e}");
            }
            let platform = platform::start();
            spawn_scheduler(app.handle().clone(), platform);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn view(minutes: Option<u64>, paused: bool) -> ViewState {
        ViewState {
            minutes_to_break: minutes,
            seconds_to_break: minutes.map(|m| m * 60),
            break_seconds_left: None,
            break_seconds_total: None,
            break_kind: None,
            exercise: None,
            next_exercise: "Stand and walk".into(),
            paused,
            quiet: false,
            breaks_until_long: None,
            after_meeting: false,
            snooze_used: false,
            skip_armed: false,
            started: true,
        }
    }

    #[test]
    fn tray_shows_paused_and_offers_resume() {
        let labels = tray_labels(&view(None, true));
        assert_eq!(labels.title, "Paused");
        assert_eq!(labels.status, "Reminders paused");
        assert_eq!(labels.pause, "Resume reminders");
    }

    #[test]
    fn tray_shows_minutes_and_offers_pause() {
        let labels = tray_labels(&view(Some(12), false));
        assert_eq!(labels.title, "12");
        assert_eq!(labels.status, "Next break in 12 min");
        assert_eq!(labels.pause, "Pause for 1 hour");
    }

    #[test]
    fn tray_is_quiet_outside_active_hours() {
        let labels = tray_labels(&ViewState {
            quiet: true,
            ..view(None, false)
        });
        assert_eq!(labels.title, "Off");
        assert_eq!(labels.status, "Outside active hours");
    }

    #[test]
    fn tray_shows_when_the_next_long_break_comes() {
        let long = |n| {
            tray_labels(&ViewState {
                breaks_until_long: n,
                ..view(Some(5), false)
            })
            .long_break
        };
        assert_eq!(long(None), "Long breaks off");
        assert_eq!(long(Some(0)), "Next break is a long break");
        assert_eq!(long(Some(1)), "Long break after 1 more break");
        assert_eq!(long(Some(3)), "Long break after 3 more breaks");
    }

    #[test]
    fn tray_shows_after_meeting_while_a_due_break_waits() {
        let mut v = view(Some(0), false);
        v.after_meeting = true;
        let TrayLabels { title, status, .. } = tray_labels(&v);
        assert_eq!(title, "After meeting");
        assert_eq!(
            status,
            "Break starts when you leave the meeting or full-screen app"
        );
    }

    #[test]
    fn tray_says_not_started_before_the_first_run_ends() {
        let engine = Engine::new(&Settings::default(), false);
        let TrayLabels { title, status, .. } = tray_labels(&engine.view());
        assert_eq!(title, "Sitless");
        assert_eq!(status, "Not started yet");
    }

    #[test]
    fn warning_names_the_real_next_exercise() {
        let engine = Engine::new(&Settings::default(), true);
        assert_eq!(engine.view().next_exercise, "Stand and walk");
    }

    #[test]
    fn breaks_show_the_users_exercises_and_skip_the_ones_turned_off() {
        let mut settings = Settings::default();
        settings.exercises.list[0].on = false;
        settings.exercises.list[1].name = "Back bend".into();
        let mut engine = Engine::new(&settings, true);
        assert_eq!(engine.view().next_exercise, "Back bend");
        let now = engine.now();
        engine.handle(Event::User(UserAction::TakeBreakNow), now);
        let shown = engine.view().exercise.expect("a break is on");
        assert_eq!(shown.name, "Back bend");
        assert_eq!(shown.steps, settings.exercises.list[1].steps);
    }

    #[test]
    fn a_long_break_is_named_in_the_warning_and_on_the_pause_screen() {
        let config = Config {
            long_break: Some(sitless_core::LongBreak {
                after: 0,
                duration: Duration::from_secs(600),
            }),
            ..Config::default()
        };
        let mut engine = Engine::new(&Settings::default(), true);
        let now = engine.now();
        engine.handle(Event::ConfigChanged(config), now);
        assert_eq!(engine.view().next_exercise, "Walking break");
        let now = engine.now();
        engine.handle(Event::User(UserAction::TakeBreakNow), now);
        let view = engine.view();
        assert_eq!(view.break_kind, Some("long"));
        assert_eq!(
            view.exercise.map(|e| e.name).as_deref(),
            Some("Walking break")
        );
        assert_eq!(view.break_seconds_total, Some(600));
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
