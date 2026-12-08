//! The settings model and `config.toml`.
//!
//! Pure text <-> settings conversion; the shell owns the file. Every
//! option in the Settings window has a key with the same name, under a
//! table named after its Settings section (`[breaks]`, `[general]`).
//! Missing keys take their default. Unknown keys, wrong types and values
//! out of range are errors that name the line, so a bad edit can be shown
//! to the user while the last good settings stay active.

use std::fmt;
use std::ops::Range;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use toml::Spanned;

use crate::Config;

/// Name of the settings file inside the app data folder.
pub const FILE_NAME: &str = "config.toml";

/// Allowed values of a minutes setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub min: u32,
    pub max: u32,
    pub step: u32,
}

impl Limits {
    fn allows(self, v: i64) -> bool {
        (i64::from(self.min)..=i64::from(self.max)).contains(&v)
            && (v - i64::from(self.min)) % i64::from(self.step) == 0
    }
}

pub const SITTING_TIME: Limits = Limits {
    min: 15,
    max: 90,
    step: 5,
};
pub const BREAK_TIME: Limits = Limits {
    min: 1,
    max: 10,
    step: 1,
};
pub const IDLE_TIME: Limits = Limits {
    min: 1,
    max: 10,
    step: 1,
};

/// Everything the user can set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub breaks: Breaks,
    pub general: General,
}

/// The **Breaks** section. Times are whole minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breaks {
    /// How long you sit before a break.
    pub sitting_time: u32,
    /// How long each short break lasts.
    pub break_time: u32,
    /// Time away from the keyboard and mouse that counts as a break.
    pub idle_time: u32,
}

impl Default for Breaks {
    fn default() -> Self {
        Self {
            sitting_time: 30,
            break_time: 2,
            idle_time: 2,
        }
    }
}

/// The **General** section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct General {
    /// Look for a new version once a day. Sitless asks before it installs.
    pub check_for_updates: bool,
    /// Open Sitless when the user signs in to this computer.
    pub start_at_login: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            check_for_updates: true,
            start_at_login: true,
        }
    }
}

/// A break schedule offered on the first-run screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Preset {
    /// Minutes of sitting before each break.
    pub sitting_time: u32,
    /// Minutes each short break lasts.
    pub break_time: u32,
    /// The one to pick if unsure.
    pub recommended: bool,
}

/// The first-run schedules, recommended first.
pub const PRESETS: [Preset; 3] = [
    Preset {
        sitting_time: 30,
        break_time: 2,
        recommended: true,
    },
    Preset {
        sitting_time: 45,
        break_time: 5,
        recommended: false,
    },
    Preset {
        sitting_time: 60,
        break_time: 5,
        recommended: false,
    },
];

impl Preset {
    /// `settings` with this schedule; every other setting is kept.
    pub fn apply(&self, settings: Settings) -> Settings {
        let mut s = settings;
        s.breaks.sitting_time = self.sitting_time;
        s.breaks.break_time = self.break_time;
        s
    }

    /// The preset that `settings` uses, if any.
    pub fn matching(settings: &Settings) -> Option<&'static Preset> {
        PRESETS.iter().find(|p| {
            p.sitting_time == settings.breaks.sitting_time
                && p.break_time == settings.breaks.break_time
        })
    }
}

impl Settings {
    /// The engine's schedule for these settings.
    pub fn schedule(&self) -> Config {
        let minutes = |m: u32| Duration::from_secs(u64::from(m) * 60);
        Config {
            sitting: minutes(self.breaks.sitting_time),
            short_break: minutes(self.breaks.break_time),
            idle_limit: minutes(self.breaks.idle_time),
            ..Config::default()
        }
    }

    /// Checks every value is in range, as the file parser does.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let b = &self.breaks;
        check("sitting_time", SITTING_TIME, b.sitting_time.into(), None)?;
        check("break_time", BREAK_TIME, b.break_time.into(), None)?;
        check("idle_time", IDLE_TIME, b.idle_time.into(), None)?;
        Ok(())
    }
}

/// Why a settings file was refused. `line` and `column` start at 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Line and column (from 1, in characters) of byte `offset` in `src`.
fn position(src: &str, offset: usize) -> (usize, usize) {
    let mut offset = offset.min(src.len());
    while !src.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &src[..offset];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}

fn error_at(src: &str, span: Option<Range<usize>>, message: String) -> ConfigError {
    let (line, column) = match span {
        Some(span) => {
            let (l, c) = position(src, span.start);
            (Some(l), Some(c))
        }
        None => (None, None),
    };
    ConfigError {
        line,
        column,
        message,
    }
}

fn check(
    name: &str,
    limits: Limits,
    value: i64,
    at: Option<(&str, Range<usize>)>,
) -> Result<u32, ConfigError> {
    if limits.allows(value) {
        return Ok(value as u32);
    }
    let steps = if limits.step == 1 {
        String::new()
    } else {
        format!(", in steps of {}", limits.step)
    };
    let message = format!(
        "{name} must be {} to {} minutes{steps}, not {value}",
        limits.min, limits.max
    );
    Err(match at {
        Some((src, span)) => error_at(src, Some(span), message),
        None => error_at("", None, message),
    })
}

/// File layout as written, with spans for error lines. Numbers are read
/// as `i64` so a negative or huge value gets a range message, not a type error.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawFile {
    breaks: RawBreaks,
    general: RawGeneral,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawBreaks {
    sitting_time: Option<Spanned<i64>>,
    break_time: Option<Spanned<i64>>,
    idle_time: Option<Spanned<i64>>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawGeneral {
    check_for_updates: Option<bool>,
    start_at_login: Option<bool>,
}

/// Read `config.toml`. Never panics, whatever the input.
pub fn parse(src: &str) -> Result<Settings, ConfigError> {
    let raw: RawFile = toml::from_str(src)
        .map_err(|e| error_at(src, e.span(), e.message().trim_end().to_string()))?;
    let defaults = Settings::default();
    let minutes = |name, limits, field: Option<Spanned<i64>>, default: u32| match field {
        None => Ok(default),
        Some(v) => check(name, limits, *v.get_ref(), Some((src, v.span()))),
    };
    let breaks = Breaks {
        sitting_time: minutes(
            "sitting_time",
            SITTING_TIME,
            raw.breaks.sitting_time,
            defaults.breaks.sitting_time,
        )?,
        break_time: minutes(
            "break_time",
            BREAK_TIME,
            raw.breaks.break_time,
            defaults.breaks.break_time,
        )?,
        idle_time: minutes(
            "idle_time",
            IDLE_TIME,
            raw.breaks.idle_time,
            defaults.breaks.idle_time,
        )?,
    };
    let general = General {
        check_for_updates: raw
            .general
            .check_for_updates
            .unwrap_or(defaults.general.check_for_updates),
        start_at_login: raw
            .general
            .start_at_login
            .unwrap_or(defaults.general.start_at_login),
    };
    Ok(Settings { breaks, general })
}

/// Write `config.toml`, with a comment for every key.
pub fn encode(settings: &Settings) -> String {
    let b = &settings.breaks;
    let g = &settings.general;
    format!(
        "# Sitless settings. Every option in the Settings window is here, with the same name.\n\
         # Save the file and Sitless reloads it. If a value is wrong, Sitless keeps the\n\
         # last good settings and shows the line in the Settings window.\n\
         # Times are in minutes.\n\
         \n\
         [breaks]\n\
         # How long you sit before a break: {} to {}, in steps of {}.\n\
         sitting_time = {}\n\
         # How long each short break lasts: {} to {}.\n\
         break_time = {}\n\
         # Away from the keyboard and mouse this long? It counts as a break: {} to {}.\n\
         idle_time = {}\n\
         \n\
         [general]\n\
         # Look for a new version once a day. Sitless asks before it installs.\n\
         check_for_updates = {}\n\
         # Open Sitless when you sign in to this computer.\n\
         start_at_login = {}\n",
        SITTING_TIME.min,
        SITTING_TIME.max,
        SITTING_TIME.step,
        b.sitting_time,
        BREAK_TIME.min,
        BREAK_TIME.max,
        b.break_time,
        IDLE_TIME.min,
        IDLE_TIME.max,
        b.idle_time,
        g.check_for_updates,
        g.start_at_login,
    )
}

/// What a reload of the file did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reload {
    /// The file is valid and the settings changed; tell the engine.
    Changed(Settings),
    /// The file is valid and holds the settings already active.
    Unchanged,
    /// The file is invalid; the last good settings stay active.
    Rejected(ConfigError),
}

/// The settings in use, and why the file was last refused, if it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveSettings {
    settings: Settings,
    error: Option<ConfigError>,
}

impl ActiveSettings {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            error: None,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The problem with the file on disk, until it is fixed or replaced.
    pub fn error(&self) -> Option<&ConfigError> {
        self.error.as_ref()
    }

    /// Read the file's new text. A bad file never changes the settings.
    pub fn reload(&mut self, src: &str) -> Reload {
        match parse(src) {
            Ok(s) => {
                self.error = None;
                if s == self.settings {
                    Reload::Unchanged
                } else {
                    self.settings = s;
                    Reload::Changed(s)
                }
            }
            Err(e) => {
                self.error = Some(e.clone());
                Reload::Rejected(e)
            }
        }
    }

    /// Use `settings` (from the Settings window or an import); the file is
    /// about to be rewritten with them, so any old error is gone.
    pub fn replace(&mut self, settings: Settings) {
        self.settings = settings;
        self.error = None;
    }
}
