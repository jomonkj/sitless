//! The daily pain check-in window, the History window, and counting
//! sitting time into the day's history. Rules (when to ask is the engine's
//! `AskPain`; one entry per day is `sitless_core::data::History`); this module only opens
//! windows and moves answers into the store.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use sitless_core::data::{Day, MAX_PAIN, PainAnswer};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::store::Store;
use crate::{local_today, open_or_focus};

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

/// The engine's `AskPain`: open the check-in for today, unless it is
/// already open.
pub fn ask_pain(app: &AppHandle) {
    let today = local_today();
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
    let opened = open_or_focus(
        app,
        PAIN_LABEL,
        "pain",
        "Sitless daily check-in",
        (640.0, 340.0),
        |b| {
            b.resizable(false)
                .minimizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
        },
    )?;
    if let Some(window) = opened {
        // The user closing the window counts as "Not today". Quitting
        // Sitless destroys it without a close request: nothing is saved,
        // so the check-in is asked again after the next break.
        let handle = app.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { .. } = event {
                save_answer(&handle, PainAnswer::NotToday);
            }
        });
    }
    Ok(())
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
    open_or_focus(
        app,
        HISTORY_LABEL,
        "history",
        "Sitless History",
        (960.0, 760.0),
        |b| b.min_inner_size(520.0, 480.0),
    )
    .map(drop)
}

const SAVE_EVERY: Duration = Duration::from_secs(5 * 60);

/// Adds sitting time (whole seconds, from `sitless_core::SittingTime`) to
/// `day` in memory, and saves every few minutes.
#[derive(Default)]
pub struct SittingSaver {
    unsaved: Duration,
}

impl SittingSaver {
    pub fn add(&mut self, app: &AppHandle, day: Day, time: Duration) {
        if time.is_zero() {
            return;
        }
        self.unsaved += time;
        let store = app.state::<Mutex<Store>>();
        let mut store = store.lock().expect("store lock");
        store.add_sitting(day, time);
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
