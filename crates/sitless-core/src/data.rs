//! The data file model (`data.json`): break history per day.
//!
//! Pure bytes <-> data conversion. The shell owns the file I/O. Loading
//! reads the JSON as a generic value, runs forward migrations from the
//! file's `schema_version` up to [`SCHEMA_VERSION`], then reads the typed
//! data. A file from a newer Sitless is refused so it is never overwritten
//! with less than it holds.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::Outcome;

/// Version written into every new data file.
pub const SCHEMA_VERSION: u32 = 3;

/// Upgrades a file one version: entry `i` turns version `i` into `i + 1`.
/// It does not need to set `schema_version`; [`migrate`] does that.
pub type Migration = fn(Value) -> Value;

/// Forward migrations, oldest first. Version 0 is a file with no
/// `schema_version`; its layout is the same as version 1. Version 2 adds
/// optional per-day fields (`sitting_secs`, `pain`, `pain_answered`) that
/// default when missing, so its step is a no-op; the bump stops an older
/// Sitless from rewriting the file without them. The optional top-level
/// `first_run_done` came in before any release, so it shares version 2.
/// Version 3 adds `progress` (next exercise and short breaks since the
/// last long one); its step writes the starting progress.
pub const MIGRATIONS: &[Migration] = &[|v| v, |v| v, add_progress];

fn add_progress(mut value: Value) -> Value {
    if let Value::Object(map) = &mut value {
        map.entry("progress").or_insert_with(|| {
            serde_json::to_value(Progress::default()).expect("progress serialises")
        });
    }
    value
}

/// Where the break rotation stands, kept across restarts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// Index into the exercise list of the exercise for the next break.
    pub next_exercise: usize,
    /// Short breaks taken since the last long break. Not reset at
    /// midnight: the spec counts every 4 short breaks, not per day.
    pub breaks_since_long_break: u32,
}
const _: () = assert!(MIGRATIONS.len() == SCHEMA_VERSION as usize);

/// A calendar day in the user's local time zone, written `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

impl Day {
    /// A valid date in years 0..=9999, or `None`.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return None,
        };
        (year <= 9999 && (1..=days_in_month).contains(&day)).then_some(Self { year, month, day })
    }

    /// The day after, or `None` after 9999-12-31.
    pub fn next(self) -> Option<Self> {
        let Self { year, month, day } = self;
        Self::new(year, month, day + 1)
            .or_else(|| Self::new(year, month + 1, 1))
            .or_else(|| Self::new(year + 1, 1, 1))
    }

    /// The day before, or `None` before 0000-01-01.
    pub fn prev(self) -> Option<Self> {
        let Self { year, month, day } = self;
        if day > 1 {
            return Self::new(year, month, day - 1);
        }
        let (year, month) = match month {
            1 => (year.checked_sub(1)?, 12),
            m => (year, m - 1),
        };
        (28..=31).rev().find_map(|d| Self::new(year, month, d))
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Error for a string that is not a valid `YYYY-MM-DD` date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadDay(pub String);

impl fmt::Display for BadDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a YYYY-MM-DD date: {:?}", self.0)
    }
}

impl std::error::Error for BadDay {}

impl FromStr for Day {
    type Err = BadDay;

    fn from_str(s: &str) -> Result<Self, BadDay> {
        let bad = || BadDay(s.to_string());
        let b = s.as_bytes();
        let shape_ok = b.len() == 10
            && b[4] == b'-'
            && b[7] == b'-'
            && b.iter()
                .enumerate()
                .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
        if !shape_ok {
            return Err(bad());
        }
        let num = |r: std::ops::Range<usize>| s[r].parse::<u16>().map_err(|_| bad());
        let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
        Day::new(year, month as u8, day as u8).ok_or_else(bad)
    }
}

impl Serialize for Day {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Counts for one day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DayStats {
    pub breaks_taken: u32,
    pub breaks_skipped: u32,
    /// Time spent sitting (Sitless running, not on a break), in seconds.
    pub sitting_secs: u64,
    /// Back-pain score 0..=10 from the daily check-in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pain: Option<u8>,
    /// The check-in was answered (a score or "Not today"), so it is not
    /// asked again that day.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pain_answered: bool,
}

/// The user's reply to "How is your back today?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PainAnswer {
    /// 0 = no pain, 10 = worst pain. Higher values are kept as 10.
    Score(u8),
    NotToday,
}

/// Highest pain score.
pub const MAX_PAIN: u8 = 10;

/// Everything in `data.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    days: BTreeMap<Day, DayStats>,
    /// The first-run screen's **I understand, start** was pressed.
    first_run_done: bool,
    progress: Progress,
}

impl History {
    /// Where the break rotation stood at the last save.
    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn set_progress(&mut self, progress: Progress) {
        self.progress = progress;
    }

    /// False until the first-run screen is finished; it shows until then.
    pub fn first_run_done(&self) -> bool {
        self.first_run_done
    }

    /// The first-run screen is finished and is not shown again.
    pub fn mark_first_run_done(&mut self) {
        self.first_run_done = true;
    }

    /// **Delete all data**: every day's breaks, sitting time and pain
    /// answers go. Settings live in `config.toml` and are not touched;
    /// the first-run screen stays finished.
    pub fn delete_all_data(&mut self) {
        self.days.clear();
    }

    /// Count a finished break on `day`. A snoozed break comes back later,
    /// so it is not counted.
    pub fn record(&mut self, day: Day, outcome: Outcome) {
        if outcome == Outcome::Snoozed {
            return;
        }
        let stats = self.days.entry(day).or_default();
        let counter = if outcome == Outcome::Taken {
            &mut stats.breaks_taken
        } else {
            &mut stats.breaks_skipped
        };
        *counter = counter.saturating_add(1);
    }

    /// Counts for `day`; zero if nothing was recorded.
    pub fn day(&self, day: Day) -> DayStats {
        self.days.get(&day).copied().unwrap_or_default()
    }

    /// Add sitting time to `day` (whole seconds; the rest is dropped).
    pub fn add_sitting(&mut self, day: Day, time: Duration) {
        let stats = self.days.entry(day).or_default();
        stats.sitting_secs = stats.sitting_secs.saturating_add(time.as_secs());
    }

    /// The daily check-in is due: `day` has a completed break and no
    /// answer yet. Days are local dates, so this resets at local midnight.
    pub fn should_ask_pain(&self, day: Day) -> bool {
        let stats = self.day(day);
        stats.breaks_taken > 0 && !stats.pain_answered
    }

    /// Store the check-in answer. One entry per day: once `day` has an
    /// answer, later ones are ignored.
    pub fn answer_pain(&mut self, day: Day, answer: PainAnswer) {
        let stats = self.days.entry(day).or_default();
        if stats.pain_answered {
            return;
        }
        stats.pain_answered = true;
        if let PainAnswer::Score(score) = answer {
            stats.pain = Some(score.min(MAX_PAIN));
        }
    }

    /// The `count` days up to and including `end`, oldest first, with zero
    /// stats for days with no record. Shorter only near year 0.
    pub fn days_ending(&self, end: Day, count: usize) -> Vec<(Day, DayStats)> {
        let mut out: Vec<_> = std::iter::successors(Some(end), |d| d.prev())
            .take(count)
            .map(|d| (d, self.day(d)))
            .collect();
        out.reverse();
        out
    }
}

/// On-disk layout of the current schema version.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct FileV3 {
    schema_version: u32,
    days: BTreeMap<Day, DayStats>,
    /// Optional: missing means the first-run screen has not been finished.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    first_run_done: bool,
    progress: Progress,
}

impl Default for FileV3 {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            days: BTreeMap::new(),
            first_run_done: false,
            progress: Progress::default(),
        }
    }
}

/// Why a data file could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Not JSON, or JSON of the wrong shape.
    Invalid(String),
    /// Written by a newer Sitless.
    TooNew { found: u64, supported: u32 },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Invalid(msg) => write!(f, "invalid data file: {msg}"),
            DecodeError::TooNew { found, supported } => write!(
                f,
                "data file has schema_version {found}; this Sitless reads up to {supported}"
            ),
        }
    }
}

impl std::error::Error for DecodeError {}

fn invalid(e: impl fmt::Display) -> DecodeError {
    DecodeError::Invalid(e.to_string())
}

/// Bring `value` up to version `migrations.len()` by running each
/// migration after the file's `schema_version` (0 when missing).
pub fn migrate(mut value: Value, migrations: &[Migration]) -> Result<Value, DecodeError> {
    let Value::Object(map) = &value else {
        return Err(invalid("expected a JSON object"));
    };
    let found = match map.get("schema_version") {
        None => 0,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| invalid("schema_version must be a whole number"))?,
    };
    let target = migrations.len();
    if found > target as u64 {
        return Err(DecodeError::TooNew {
            found,
            supported: target as u32,
        });
    }
    for migration in &migrations[found as usize..] {
        value = migration(value);
    }
    if let Value::Object(map) = &mut value {
        map.insert("schema_version".into(), Value::from(target));
    }
    Ok(value)
}

/// Read a data file, migrating older versions.
pub fn decode(bytes: &[u8]) -> Result<History, DecodeError> {
    let value: Value = serde_json::from_slice(bytes).map_err(invalid)?;
    let value = migrate(value, MIGRATIONS)?;
    let file: FileV3 = serde_json::from_value(value).map_err(invalid)?;
    Ok(History {
        days: file.days,
        first_run_done: file.first_run_done,
        progress: file.progress,
    })
}

/// Write a data file at the current schema version.
pub fn encode(history: &History) -> Vec<u8> {
    let file = FileV3 {
        schema_version: SCHEMA_VERSION,
        days: history.days.clone(),
        first_run_done: history.first_run_done,
        progress: history.progress,
    };
    let mut bytes = serde_json::to_vec_pretty(&file).expect("data always serialises");
    bytes.push(b'\n');
    bytes
}
