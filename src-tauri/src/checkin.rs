//! The daily pain check-in window, the History window, and counting
//! sitting time into the day's history. Rules (when to ask, one entry per
//! day) live in `sitless_core::data::History`; this module only opens
//! windows and moves answers into the store.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use sitless_core::data::{Day, MAX_PAIN, PainAnswer};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::local_today;
use crate::store::Store;

const PAIN_LABEL: &str = "pain";
const HISTORY_LABEL: &str = "history";
/// Sent when stored history changes, so an open History window reloads.
const HISTORY_CHANGED_EVENT: &str = "history-changed";
const MAX_HISTORY_DAYS: usize = 366;

/// The local day the open check-in window asks about. Kept from when it
/// was asked, so an answer given after midnight goes to the right day.
#[derive(Default)]
pub struct PendingPain(Mutex<Option<Day>>);

pub fn history_changed(app: &AppHandle) {
    let _ = app.emit(HISTORY_CHANGED_EVENT, ());
}

/// Call after a break was taken and recorded: opens the check-in if it is
/// due today and not already open.
pub fn after_taken_break(app: &AppHandle) {
    let today = local_today();
    let due = app
        .state::<Mutex<Store>>()
        .lock()
        .expect("store lock")
        .should_ask_pain(today);
    if !due {
        return;
    }
    let pending = app.state::<PendingPain>();
    {
        let mut pending = pending.0.lock().expect("pain lock");
        if pending.is_some() {
            return;
        }
        *pending = Some(today);
    }
    eprintln!("sitless: asking the pain check-in for {today}");
    if let Err(e) = open_pain_window(app) {
        eprintln!("sitless: could not open the pain check-in: {e}");
        *pending.0.lock().expect("pain lock") = None;
    }
}

fn open_pain_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(PAIN_LABEL) {
        return window.set_focus();
    }
    let window =
        WebviewWindowBuilder::new(app, PAIN_LABEL, WebviewUrl::App("index.html#/pain".into()))
            .title("Sitless daily check-in")
            // Cmd/Ctrl + and - zoom the page, for large text.
            .zoom_hotkeys_enabled(true)
            .inner_size(640.0, 340.0)
            .resizable(false)
            .minimizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .center()
            .focused(true)
            .build()?;
    // Closing the window counts as "Not today".
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            save_answer(&handle, PainAnswer::NotToday);
        }
    });
    window.set_focus()
}

fn save_answer(app: &AppHandle, answer: PainAnswer) {
    let Some(day) = app
        .state::<PendingPain>()
        .0
        .lock()
        .expect("pain lock")
        .take()
    else {
        return;
    };
    eprintln!("sitless: pain check-in for {day}: {answer:?}");
    let result = app
        .state::<Mutex<Store>>()
        .lock()
        .expect("store lock")
        .answer_pain(day, answer);
    if let Err(e) = result {
        eprintln!("sitless: could not save the pain score: {e}");
    }
    history_changed(app);
}

/// The check-in answer: a score 0..=10, or `null` for "Not today".
#[tauri::command]
pub fn answer_pain(app: AppHandle, score: Option<u8>) -> Result<(), String> {
    let answer = match score {
        Some(s) if s <= MAX_PAIN => PainAnswer::Score(s),
        Some(s) => return Err(format!("pain score {s} is above {MAX_PAIN}")),
        None => PainAnswer::NotToday,
    };
    save_answer(&app, answer);
    if let Some(window) = app.get_webview_window(PAIN_LABEL) {
        window.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// One day for the History window.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DayRecord {
    date: String,
    sitting_secs: u64,
    breaks_taken: u32,
    breaks_skipped: u32,
    pain: Option<u8>,
}

/// The last `days` local days (today included), oldest first.
#[tauri::command]
pub fn get_history(store: tauri::State<'_, Mutex<Store>>, days: usize) -> Vec<DayRecord> {
    let store = store.lock().expect("store lock");
    store
        .days_ending(local_today(), days.clamp(1, MAX_HISTORY_DAYS))
        .into_iter()
        .map(|(day, s)| DayRecord {
            date: day.to_string(),
            sitting_secs: s.sitting_secs,
            breaks_taken: s.breaks_taken,
            breaks_skipped: s.breaks_skipped,
            pain: s.pain,
        })
        .collect()
}

/// Open the History window, or bring it to the front.
pub fn open_history(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(HISTORY_LABEL) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(
        app,
        HISTORY_LABEL,
        WebviewUrl::App("index.html#/history".into()),
    )
    .title("Sitless History")
    // Cmd/Ctrl + and - zoom the page, for large text.
    .zoom_hotkeys_enabled(true)
    .inner_size(960.0, 760.0)
    .min_inner_size(520.0, 480.0)
    .center()
    .focused(true)
    .build()?;
    window.set_focus()
}

/// A gap between ticks longer than this is sleep or a stalled timer, not
/// sitting.
const MAX_TICK_GAP: Duration = Duration::from_secs(5);
const SAVE_EVERY: Duration = Duration::from_secs(5 * 60);

/// Counts sitting time into today's history once a tick, keeping parts of
/// a second, and saves every few minutes.
pub struct SittingTime {
    last: Instant,
    carry: Duration,
    unsaved: Duration,
}

impl SittingTime {
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            carry: Duration::ZERO,
            unsaved: Duration::ZERO,
        }
    }

    /// `sitting`: the engine was in its sitting phase since the last tick.
    pub fn tick(&mut self, app: &AppHandle, sitting: bool) {
        let now = Instant::now();
        let gap = now.saturating_duration_since(self.last);
        self.last = now;
        if !sitting || gap > MAX_TICK_GAP {
            return;
        }
        self.carry += gap;
        let whole = Duration::from_secs(self.carry.as_secs());
        if whole.is_zero() {
            return;
        }
        self.carry -= whole;
        self.unsaved += whole;
        let store = app.state::<Mutex<Store>>();
        let mut store = store.lock().expect("store lock");
        store.add_sitting(local_today(), whole);
        if self.unsaved >= SAVE_EVERY {
            self.unsaved = Duration::ZERO;
            if let Err(e) = store.save() {
                eprintln!("sitless: could not save sitting time: {e}");
            }
            drop(store);
            history_changed(app);
        }
    }
}
