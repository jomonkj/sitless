//! The settings model and `config.toml`.
//!
//! Pure text <-> settings conversion; the shell owns the file. Every
//! option in the Settings window has a key with the same name, under a
//! table named after its Settings section (`[breaks]`, `[active_hours]`,
//! `[exercises]`, `[meetings]`, `[sound_and_keys]`, `[general]`).
//! Missing keys take their default. Unknown keys, wrong types and values
//! out of range are errors that name the line, so a bad edit can be shown
//! to the user while the last good settings stay active.

use std::fmt;
use std::ops::Range;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use toml::Spanned;

use crate::meetings::DEFAULT_APPS;
use crate::{ActiveHours, BUILTIN_EXERCISES, Config, DAY_MINUTES, LongBreak, Rotation};

/// Name of the settings file inside the app data folder.
pub const FILE_NAME: &str = "config.toml";

/// Allowed values of a number setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub min: u32,
    pub max: u32,
    pub step: u32,
    /// What the number counts, for error messages.
    pub unit: &'static str,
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
    unit: "minutes",
};
pub const BREAK_TIME: Limits = Limits {
    min: 1,
    max: 10,
    step: 1,
    unit: "minutes",
};
pub const IDLE_TIME: Limits = Limits {
    min: 1,
    max: 10,
    step: 1,
    unit: "minutes",
};
/// Sound volume, in percent.
pub const VOLUME: Limits = Limits {
    min: 0,
    max: 100,
    step: 1,
    unit: "percent",
};

pub const LONG_BREAK_AFTER: Limits = Limits {
    min: 2,
    max: 8,
    step: 1,
    unit: "breaks",
};
pub const LONG_BREAK_TIME: Limits = Limits {
    min: 5,
    max: 20,
    step: 1,
    unit: "minutes",
};

/// Day names in `active_days`, Monday first.
pub const DAY_NAMES: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// Most apps the meeting list may hold.
pub const MAX_APPS: usize = 50;
/// Longest app name, in characters.
pub const MAX_APP_NAME: usize = 80;

/// Most exercises the list may hold, built-in ones included.
pub const MAX_EXERCISES: usize = 50;
/// Most steps an exercise may have.
pub const MAX_STEPS: usize = 5;
/// Longest exercise name, in characters.
pub const MAX_EXERCISE_NAME: usize = 60;
/// Longest reason or step, in characters.
pub const MAX_EXERCISE_TEXT: usize = 200;

/// Everything the user can set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub breaks: Breaks,
    pub active_hours: ActiveHoursSettings,
    pub exercises: Exercises,
    pub meetings: Meetings,
    pub sound_and_keys: SoundAndKeys,
    pub general: General,
}

/// The **Exercises** section: the exercises breaks use in turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exercises {
    /// Built-in ones (maybe edited) and the user's own, in break order.
    pub list: Vec<ExerciseSetting>,
}

impl Default for Exercises {
    /// The built-in exercises, all on.
    fn default() -> Self {
        Self {
            list: BUILTIN_EXERCISES
                .iter()
                .map(|e| ExerciseSetting {
                    name: e.name.to_string(),
                    why: e.why.to_string(),
                    steps: e.steps.iter().map(|s| s.to_string()).collect(),
                    on: true,
                })
                .collect(),
        }
    }
}

impl Exercises {
    /// The same list with spaces trimmed from every text, as the file
    /// parser does.
    pub fn trimmed(&self) -> Self {
        let trim = |t: &String| t.trim().to_string();
        Self {
            list: self
                .list
                .iter()
                .map(|e| ExerciseSetting {
                    name: trim(&e.name),
                    why: trim(&e.why),
                    steps: e.steps.iter().map(trim).collect(),
                    on: e.on,
                })
                .collect(),
        }
    }

    /// Which exercises the engine may use; all built-ins if the list is
    /// not valid (it is checked before use).
    pub fn rotation(&self) -> Rotation {
        let on: Vec<bool> = self.list.iter().map(|e| e.on).collect();
        Rotation::new(&on).unwrap_or_default()
    }
}

/// One exercise: a name, one sentence on why it helps, 1 to
/// [`MAX_STEPS`] steps, and whether breaks use it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExerciseSetting {
    pub name: String,
    pub why: String,
    pub steps: Vec<String>,
    pub on: bool,
}

/// The **Sound and keys** section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundAndKeys {
    /// A soft sound at the start and end of a break.
    pub sound: bool,
    /// Sound volume in percent, 0 to 100.
    pub volume: u32,
    /// Global shortcut for **Take a break now**, as [`normalize_shortcut`] writes it.
    pub take_break_shortcut: String,
    /// Global shortcut for **Pause for 1 hour** (or resume).
    pub pause_shortcut: String,
}

impl Default for SoundAndKeys {
    fn default() -> Self {
        Self {
            sound: true,
            volume: 60,
            take_break_shortcut: "CmdOrCtrl+Shift+B".to_string(),
            pause_shortcut: "CmdOrCtrl+Shift+P".to_string(),
        }
    }
}

/// The look of every Sitless window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the computer's light or dark mode.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// The name used in `config.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}

/// Modifiers a shortcut may use, in the order they are written.
const MODIFIERS: [&str; 5] = ["CmdOrCtrl", "Ctrl", "Alt", "Shift", "Super"];

fn modifier(token: &str) -> Option<&'static str> {
    Some(match token.to_ascii_lowercase().as_str() {
        // Cmd is how a Mac user writes it; CmdOrCtrl keeps the file
        // working on Windows and Linux too.
        "cmdorctrl" | "cmdorcontrol" | "commandorctrl" | "commandorcontrol" | "cmd" | "command" => {
            "CmdOrCtrl"
        }
        "ctrl" | "control" => "Ctrl",
        "alt" | "option" => "Alt",
        "shift" => "Shift",
        "super" | "meta" | "win" => "Super",
        _ => return None,
    })
}

fn shortcut_key(token: &str) -> Option<String> {
    let upper = token.to_ascii_uppercase();
    let mut chars = upper.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_uppercase() || c.is_ascii_digit() => Some(upper),
        (Some('F'), Some(_)) => {
            let digits = &upper[1..];
            let n: u8 = digits.parse().ok()?;
            ((1..=24).contains(&n) && !digits.starts_with(['0', '+'])).then_some(upper)
        }
        _ => None,
    }
}

/// A global shortcut written the one way Sitless writes it: modifiers in
/// the order CmdOrCtrl, Ctrl, Alt, Shift, Super, then one key (A to Z, 0
/// to 9 or F1 to F24), joined by `+`. Case and spaces are ignored, and
/// `Cmd`, `Control`, `Option` and `Meta` are accepted. At least one
/// modifier is needed, so a shortcut never takes a plain key from other
/// apps. `None` if `text` is not such a shortcut.
pub fn normalize_shortcut(text: &str) -> Option<String> {
    let tokens: Vec<&str> = text.split('+').map(str::trim).collect();
    let (key, mods) = tokens.split_last()?;
    if mods.is_empty() {
        return None;
    }
    let key = shortcut_key(key)?;
    let mut found = [false; MODIFIERS.len()];
    for token in mods {
        let m = modifier(token)?;
        let i = MODIFIERS.iter().position(|x| *x == m)?;
        if found[i] {
            return None;
        }
        found[i] = true;
    }
    let mut out: Vec<&str> = MODIFIERS
        .iter()
        .zip(found)
        .filter(|(_, f)| *f)
        .map(|(m, _)| *m)
        .collect();
    out.push(&key);
    Some(out.join("+"))
}

/// The **Meetings** section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meetings {
    /// No break while a video, slide show or game fills the screen.
    pub wait_during_fullscreen: bool,
    /// No break while one of these apps is in front.
    pub apps: Vec<String>,
}

impl Default for Meetings {
    fn default() -> Self {
        Self {
            wait_during_fullscreen: true,
            apps: DEFAULT_APPS.iter().map(|a| a.to_string()).collect(),
        }
    }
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
    /// A longer walking break after some short ones.
    pub long_breaks: bool,
    /// Completed short breaks before a long one.
    pub long_break_after: u32,
    /// How long each long break lasts.
    pub long_break_time: u32,
    /// A notice [`WARNING_SECS`] seconds before each break.
    pub warn_before_break: bool,
}

/// How long before a break its warning shows, in seconds.
pub const WARNING_SECS: u64 = 60;

impl Default for Breaks {
    fn default() -> Self {
        Self {
            sitting_time: 30,
            break_time: 2,
            idle_time: 2,
            long_breaks: true,
            long_break_after: 4,
            long_break_time: 10,
            warn_before_break: true,
        }
    }
}

/// The **Active hours** section. Times are minutes after local midnight
/// (written `"HH:MM"` in the file); `end_time` may be 24:00.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveHoursSettings {
    /// Reminders start at this time.
    pub start_time: u32,
    /// Reminders stop at this time.
    pub end_time: u32,
    /// Days with reminders, Monday first.
    pub active_days: [bool; 7],
}

impl Default for ActiveHoursSettings {
    fn default() -> Self {
        Self {
            start_time: 8 * 60,
            end_time: DAY_MINUTES,
            active_days: [true; 7],
        }
    }
}

/// `"HH:MM"` for minutes after midnight.
fn format_time(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Minutes after midnight for `"H:MM"` or `"HH:MM"`, up to `"24:00"`.
fn parse_time(text: &str) -> Option<u32> {
    let (h, m) = text.split_once(':')?;
    let number = |s: &str, max_len: usize| {
        if (1..=max_len).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) {
            s.parse::<u32>().ok()
        } else {
            None
        }
    };
    if m.len() != 2 {
        return None;
    }
    let (h, m) = (number(h, 2)?, number(m, 2)?);
    let minutes = h * 60 + m;
    (m < 60 && minutes <= DAY_MINUTES).then_some(minutes)
}

fn time_message(name: &str, min: u32, max: u32, example: &str, written: &str) -> String {
    format!(
        "{name} must be a time from {} to {}, like \"{example}\", not \"{written}\"",
        format_time(min),
        format_time(max)
    )
}

/// Checks `start_time` and `end_time` alone and together. `spans` point
/// at the values in `src` when they came from the file.
fn check_hours(
    start: u32,
    end: u32,
    src: &str,
    spans: (Option<Range<usize>>, Option<Range<usize>>),
) -> Result<(), ConfigError> {
    if start >= DAY_MINUTES {
        let message = time_message(
            "start_time",
            0,
            DAY_MINUTES - 1,
            "08:00",
            &format_time(start),
        );
        return Err(error_at(src, spans.0, message));
    }
    if !(1..=DAY_MINUTES).contains(&end) {
        let message = time_message("end_time", 1, DAY_MINUTES, "18:00", &format_time(end));
        return Err(error_at(src, spans.1, message));
    }
    if end <= start {
        return Err(error_at(
            src,
            spans.1,
            format!(
                "end_time must be later than start_time ({}), not {}",
                format_time(start),
                format_time(end)
            ),
        ));
    }
    Ok(())
}

/// The **General** section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct General {
    /// Look for a new version once a day. Sitless asks before it installs.
    pub check_for_updates: bool,
    /// Open Sitless when the user signs in to this computer.
    pub start_at_login: bool,
    /// System, light or dark.
    pub theme: Theme,
}

impl Default for General {
    fn default() -> Self {
        Self {
            check_for_updates: true,
            start_at_login: true,
            theme: Theme::System,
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
        let b = &self.breaks;
        let a = &self.active_hours;
        Config {
            sitting: minutes(b.sitting_time),
            short_break: minutes(b.break_time),
            idle_limit: minutes(b.idle_time),
            long_break: b.long_breaks.then_some(LongBreak {
                after: b.long_break_after,
                duration: minutes(b.long_break_time),
            }),
            active_hours: ActiveHours {
                start: a.start_time,
                end: a.end_time,
                days: a.active_days,
            },
            wait_fullscreen: self.meetings.wait_during_fullscreen,
            exercises: self.exercises.rotation(),
            warning: b
                .warn_before_break
                .then_some(Duration::from_secs(WARNING_SECS)),
            ..Config::default()
        }
    }

    /// Checks every value is in range, as the file parser does.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let b = &self.breaks;
        check("sitting_time", SITTING_TIME, b.sitting_time.into(), None)?;
        check("break_time", BREAK_TIME, b.break_time.into(), None)?;
        check("idle_time", IDLE_TIME, b.idle_time.into(), None)?;
        check(
            "long_break_after",
            LONG_BREAK_AFTER,
            b.long_break_after.into(),
            None,
        )?;
        check(
            "long_break_time",
            LONG_BREAK_TIME,
            b.long_break_time.into(),
            None,
        )?;
        let a = &self.active_hours;
        check_hours(a.start_time, a.end_time, "", (None, None))?;
        let names: Vec<(&str, Option<Range<usize>>)> = self
            .meetings
            .apps
            .iter()
            .map(|a| (a.as_str(), None))
            .collect();
        check_apps("", &names, None)?;
        let nowhere = ExerciseSpans::default();
        let exercises: Vec<(&ExerciseSetting, &ExerciseSpans)> =
            self.exercises.list.iter().map(|e| (e, &nowhere)).collect();
        check_exercises("", &exercises, None)?;
        let k = &self.sound_and_keys;
        check("volume", VOLUME, k.volume.into(), None)?;
        let take = check_shortcut("take_break_shortcut", &k.take_break_shortcut, None)?;
        let pause = check_shortcut("pause_shortcut", &k.pause_shortcut, None)?;
        check_shortcuts_differ(&take, &pause, None)?;
        Ok(())
    }

    /// Volume for the break sounds, 0.0 to 1.0; `None` when there should
    /// be no sound.
    pub fn sound_volume(&self) -> Option<f32> {
        let k = &self.sound_and_keys;
        (k.sound && k.volume > 0).then(|| k.volume.min(VOLUME.max) as f32 / 100.0)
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
        "{name} must be {} to {} {}{steps}, not {value}",
        limits.min, limits.max, limits.unit
    );
    Err(match at {
        Some((src, span)) => error_at(src, Some(span), message),
        None => error_at("", None, message),
    })
}

fn at_or_none(at: Option<(&str, Range<usize>)>, message: String) -> ConfigError {
    match at {
        Some((src, span)) => error_at(src, Some(span), message),
        None => error_at("", None, message),
    }
}

/// `value` as [`normalize_shortcut`] writes it, or an error naming `name`.
fn check_shortcut(
    name: &str,
    value: &str,
    at: Option<(&str, Range<usize>)>,
) -> Result<String, ConfigError> {
    normalize_shortcut(value).ok_or_else(|| {
        at_or_none(
            at,
            format!(
                "{name} needs one or more of CmdOrCtrl, Ctrl, Alt, Shift, Super and one key \
                 (A to Z, 0 to 9 or F1 to F24), such as CmdOrCtrl+Shift+B, not {value:?}"
            ),
        )
    })
}

fn check_shortcuts_differ(
    take: &str,
    pause: &str,
    at: Option<(&str, Range<usize>)>,
) -> Result<(), ConfigError> {
    if take == pause {
        return Err(at_or_none(
            at,
            format!(
                "take_break_shortcut and pause_shortcut are the same ({take}); use two different shortcuts"
            ),
        ));
    }
    Ok(())
}

/// Checks the meeting list: names not blank or too long, none twice
/// (case ignored), at most [`MAX_APPS`]. `list` is the span of the whole
/// array; each name may carry its own span. Names are checked as given:
/// the parser trims them first.
fn check_apps(
    src: &str,
    names: &[(&str, Option<Range<usize>>)],
    list: Option<Range<usize>>,
) -> Result<(), ConfigError> {
    if names.len() > MAX_APPS {
        return Err(error_at(
            src,
            list,
            format!("apps can list at most {MAX_APPS} apps, not {}", names.len()),
        ));
    }
    for (i, (name, span)) in names.iter().enumerate() {
        let message = if name.trim().is_empty() {
            Some("an app name in apps is empty".to_string())
        } else if name.chars().count() > MAX_APP_NAME {
            Some(format!(
                "an app name in apps is longer than {MAX_APP_NAME} characters"
            ))
        } else if names[..i]
            .iter()
            .any(|(other, _)| other.trim().eq_ignore_ascii_case(name.trim()))
        {
            Some(format!("{} is in apps twice", name.trim()))
        } else {
            None
        };
        if let Some(message) = message {
            return Err(error_at(src, span.clone().or(list.clone()), message));
        }
    }
    Ok(())
}

/// Where an exercise's parts are in the file, when it came from one.
#[derive(Default)]
struct ExerciseSpans {
    name: Option<Range<usize>>,
    why: Option<Range<usize>>,
    steps: Option<Range<usize>>,
    step: Vec<Option<Range<usize>>>,
}

/// Checks the exercise list: at most [`MAX_EXERCISES`], at least one on,
/// names present, short and not used twice (case ignored), a short
/// reason, and 1 to [`MAX_STEPS`] short steps that are not blank.
/// Texts are checked as given: the parser trims them first.
fn check_exercises(
    src: &str,
    list: &[(&ExerciseSetting, &ExerciseSpans)],
    whole: Option<Range<usize>>,
) -> Result<(), ConfigError> {
    let err = |span: &Option<Range<usize>>, message: String| {
        Err(error_at(src, span.clone().or(whole.clone()), message))
    };
    if list.len() > MAX_EXERCISES {
        return err(
            &whole,
            format!(
                "exercises can list at most {MAX_EXERCISES}, not {}",
                list.len()
            ),
        );
    }
    for (i, (ex, at)) in list.iter().enumerate() {
        let name = ex.name.trim();
        if name.is_empty() {
            return err(&at.name, "an exercise has no name".into());
        }
        if name.chars().count() > MAX_EXERCISE_NAME {
            return err(
                &at.name,
                format!("an exercise name is longer than {MAX_EXERCISE_NAME} characters"),
            );
        }
        if list[..i]
            .iter()
            .any(|(other, _)| other.name.trim().eq_ignore_ascii_case(name))
        {
            return err(&at.name, format!("{name} is in exercises twice"));
        }
        if ex.why.trim().chars().count() > MAX_EXERCISE_TEXT {
            return err(
                &at.why,
                format!("the reason for {name} is longer than {MAX_EXERCISE_TEXT} characters"),
            );
        }
        if ex.steps.is_empty() || ex.steps.len() > MAX_STEPS {
            return err(
                &at.steps,
                format!(
                    "{name} needs 1 to {MAX_STEPS} steps, not {}",
                    ex.steps.len()
                ),
            );
        }
        for (j, step) in ex.steps.iter().enumerate() {
            let span = at.step.get(j).cloned().flatten().or(at.steps.clone());
            if step.trim().is_empty() {
                return err(&span, format!("a step of {name} is empty"));
            }
            if step.trim().chars().count() > MAX_EXERCISE_TEXT {
                return err(
                    &span,
                    format!("a step of {name} is longer than {MAX_EXERCISE_TEXT} characters"),
                );
            }
        }
    }
    if !list.iter().any(|(ex, _)| ex.on) {
        return err(&whole, "keep at least 1 exercise on".into());
    }
    Ok(())
}

/// File layout as written, with spans for error lines. Numbers are read
/// as `i64` so a negative or huge value gets a range message, not a type error.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawFile {
    breaks: RawBreaks,
    active_hours: RawActiveHours,
    exercises: RawExercises,
    meetings: RawMeetings,
    sound_and_keys: RawSoundAndKeys,
    general: RawGeneral,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawSoundAndKeys {
    sound: Option<bool>,
    volume: Option<Spanned<i64>>,
    take_break_shortcut: Option<Spanned<String>>,
    pause_shortcut: Option<Spanned<String>>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawMeetings {
    wait_during_fullscreen: Option<bool>,
    apps: Option<Spanned<Vec<Spanned<String>>>>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawExercises {
    list: Option<Spanned<Vec<Spanned<RawExercise>>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExercise {
    name: Spanned<String>,
    why: Option<Spanned<String>>,
    steps: Spanned<Vec<Spanned<String>>>,
    on: Option<bool>,
}

impl RawExercise {
    /// The exercise, trimmed, and where its parts are.
    fn read(self) -> (ExerciseSetting, ExerciseSpans) {
        let spans = ExerciseSpans {
            name: Some(self.name.span()),
            why: self.why.as_ref().map(Spanned::span),
            steps: Some(self.steps.span()),
            step: self
                .steps
                .get_ref()
                .iter()
                .map(|s| Some(s.span()))
                .collect(),
        };
        let exercise = ExerciseSetting {
            name: self.name.into_inner().trim().to_string(),
            why: self
                .why
                .map(|w| w.into_inner().trim().to_string())
                .unwrap_or_default(),
            steps: self
                .steps
                .into_inner()
                .into_iter()
                .map(|s| s.into_inner().trim().to_string())
                .collect(),
            on: self.on.unwrap_or(true),
        };
        (exercise, spans)
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawBreaks {
    sitting_time: Option<Spanned<i64>>,
    break_time: Option<Spanned<i64>>,
    idle_time: Option<Spanned<i64>>,
    long_breaks: Option<bool>,
    long_break_after: Option<Spanned<i64>>,
    long_break_time: Option<Spanned<i64>>,
    warn_before_break: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawActiveHours {
    start_time: Option<Spanned<String>>,
    end_time: Option<Spanned<String>>,
    active_days: Option<Vec<Spanned<String>>>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawGeneral {
    check_for_updates: Option<bool>,
    start_at_login: Option<bool>,
    theme: Option<Theme>,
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
        long_breaks: raw
            .breaks
            .long_breaks
            .unwrap_or(defaults.breaks.long_breaks),
        long_break_after: minutes(
            "long_break_after",
            LONG_BREAK_AFTER,
            raw.breaks.long_break_after,
            defaults.breaks.long_break_after,
        )?,
        long_break_time: minutes(
            "long_break_time",
            LONG_BREAK_TIME,
            raw.breaks.long_break_time,
            defaults.breaks.long_break_time,
        )?,
        warn_before_break: raw
            .breaks
            .warn_before_break
            .unwrap_or(defaults.breaks.warn_before_break),
    };
    let active_hours = parse_active_hours(src, raw.active_hours, defaults.active_hours)?;
    let general = General {
        check_for_updates: raw
            .general
            .check_for_updates
            .unwrap_or(defaults.general.check_for_updates),
        start_at_login: raw
            .general
            .start_at_login
            .unwrap_or(defaults.general.start_at_login),
        theme: raw.general.theme.unwrap_or(defaults.general.theme),
    };
    let sound_and_keys = parse_sound_and_keys(src, raw.sound_and_keys, defaults.sound_and_keys)?;
    let apps = match raw.meetings.apps {
        None => defaults.meetings.apps,
        Some(list) => {
            let span = list.span();
            let items = list.into_inner();
            let names: Vec<(&str, Option<Range<usize>>)> = items
                .iter()
                .map(|n| (n.get_ref().trim(), Some(n.span())))
                .collect();
            check_apps(src, &names, Some(span))?;
            names.iter().map(|(n, _)| n.to_string()).collect()
        }
    };
    let exercises = match raw.exercises.list {
        None => defaults.exercises,
        Some(list) => {
            let whole = list.span();
            let read: Vec<(ExerciseSetting, ExerciseSpans)> = list
                .into_inner()
                .into_iter()
                .map(|e| e.into_inner().read())
                .collect();
            let refs: Vec<(&ExerciseSetting, &ExerciseSpans)> =
                read.iter().map(|(e, at)| (e, at)).collect();
            check_exercises(src, &refs, Some(whole))?;
            Exercises {
                list: read.into_iter().map(|(e, _)| e).collect(),
            }
        }
    };
    let meetings = Meetings {
        wait_during_fullscreen: raw
            .meetings
            .wait_during_fullscreen
            .unwrap_or(defaults.meetings.wait_during_fullscreen),
        apps,
    };
    Ok(Settings {
        breaks,
        active_hours,
        exercises,
        meetings,
        sound_and_keys,
        general,
    })
}

fn parse_sound_and_keys(
    src: &str,
    raw: RawSoundAndKeys,
    defaults: SoundAndKeys,
) -> Result<SoundAndKeys, ConfigError> {
    let volume = match raw.volume {
        None => defaults.volume,
        Some(v) => check("volume", VOLUME, *v.get_ref(), Some((src, v.span())))?,
    };
    let shortcut = |name, field: Option<Spanned<String>>, default: String| match field {
        None => Ok((default, None)),
        Some(v) => {
            let span = v.span();
            check_shortcut(name, v.get_ref(), Some((src, span.clone()))).map(|s| (s, Some(span)))
        }
    };
    let (take_break_shortcut, take_span) = shortcut(
        "take_break_shortcut",
        raw.take_break_shortcut,
        defaults.take_break_shortcut,
    )?;
    let (pause_shortcut, pause_span) = shortcut(
        "pause_shortcut",
        raw.pause_shortcut,
        defaults.pause_shortcut,
    )?;
    check_shortcuts_differ(
        &take_break_shortcut,
        &pause_shortcut,
        pause_span.or(take_span).map(|span| (src, span)),
    )?;
    Ok(SoundAndKeys {
        sound: raw.sound.unwrap_or(defaults.sound),
        volume,
        take_break_shortcut,
        pause_shortcut,
    })
}

/// One time from the file: its minutes and where it was written.
fn read_time(
    src: &str,
    field: Option<Spanned<String>>,
    default: u32,
    (name, min, max, example): (&str, u32, u32, &str),
) -> Result<(u32, Option<Range<usize>>), ConfigError> {
    let Some(v) = field else {
        return Ok((default, None));
    };
    match parse_time(v.get_ref()) {
        Some(t) => Ok((t, Some(v.span()))),
        None => Err(error_at(
            src,
            Some(v.span()),
            time_message(name, min, max, example, v.get_ref()),
        )),
    }
}

fn parse_active_hours(
    src: &str,
    raw: RawActiveHours,
    defaults: ActiveHoursSettings,
) -> Result<ActiveHoursSettings, ConfigError> {
    let (start, start_span) = read_time(
        src,
        raw.start_time,
        defaults.start_time,
        ("start_time", 0, DAY_MINUTES - 1, "08:00"),
    )?;
    let (end, end_span) = read_time(
        src,
        raw.end_time,
        defaults.end_time,
        ("end_time", 1, DAY_MINUTES, "18:00"),
    )?;
    check_hours(start, end, src, (start_span, end_span))?;
    let active_days = match raw.active_days {
        None => defaults.active_days,
        Some(names) => {
            let mut days = [false; 7];
            for name in names {
                let Some(i) = DAY_NAMES
                    .iter()
                    .position(|d| d.eq_ignore_ascii_case(name.get_ref()))
                else {
                    let message = format!(
                        "active_days takes {}, not \"{}\"",
                        DAY_NAMES.join(", "),
                        name.get_ref()
                    );
                    return Err(error_at(src, Some(name.span()), message));
                };
                days[i] = true;
            }
            days
        }
    };
    Ok(ActiveHoursSettings {
        start_time: start,
        end_time: end,
        active_days,
    })
}

/// Write `config.toml`, with a comment for every key.
pub fn encode(settings: &Settings) -> String {
    let b = &settings.breaks;
    let a = &settings.active_hours;
    let g = &settings.general;
    let k = &settings.sound_and_keys;
    let days = DAY_NAMES
        .iter()
        .zip(a.active_days)
        .filter(|(_, on)| *on)
        .map(|(d, _)| format!("\"{d}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let m = &settings.meetings;
    let apps: Vec<String> = m
        .apps
        .iter()
        .map(|a| toml::Value::String(a.clone()).to_string())
        .collect();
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
         # A longer walking break after some short breaks: true or false.\n\
         long_breaks = {}\n\
         # Number of short breaks before a long one: {} to {}.\n\
         long_break_after = {}\n\
         # How long each long break lasts: {} to {}.\n\
         long_break_time = {}\n\
         # A notice {} seconds before each break, with Start now and OK: true or false.\n\
         warn_before_break = {}\n\
         \n\
         [active_hours]\n\
         # Outside these hours and days, Sitless stays quiet. Local time, \"HH:MM\".\n\
         # Reminders start at this time: 00:00 to 23:59.\n\
         start_time = \"{}\"\n\
         # Reminders stop at this time, later than start_time: up to 24:00.\n\
         end_time = \"{}\"\n\
         # Days with reminders: {}.\n\
         active_days = [{}]\n\
         \n\
         [meetings]\n\
         # No break while a video, slide show or game fills the screen.\n\
         wait_during_fullscreen = {}\n\
         # No break while one of these apps is in front; it starts when you leave the app.\n\
         # Write the app's name as macOS shows it, or its bundle id. At most {} apps.\n\
         apps = [{}]\n\
         \n\
         [sound_and_keys]\n\
         # A soft sound at the start and end of a break.\n\
         sound = {}\n\
         # Sound volume in percent: {} to {}.\n\
         volume = {}\n\
         # Global shortcuts: one or more of CmdOrCtrl, Ctrl, Alt, Shift, Super and one\n\
         # key (A to Z, 0 to 9 or F1 to F24), such as \"CmdOrCtrl+Shift+B\".\n\
         take_break_shortcut = {}\n\
         pause_shortcut = {}\n\
         \n\
         [general]\n\
         # Look for a new version once a day. Sitless asks before it installs.\n\
         check_for_updates = {}\n\
         # Open Sitless when you sign in to this computer.\n\
         start_at_login = {}\n\
         # Look of the windows: \"system\" follows your computer; or \"light\" or \"dark\".\n\
         theme = \"{}\"\n",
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
        b.long_breaks,
        LONG_BREAK_AFTER.min,
        LONG_BREAK_AFTER.max,
        b.long_break_after,
        LONG_BREAK_TIME.min,
        LONG_BREAK_TIME.max,
        b.long_break_time,
        WARNING_SECS,
        b.warn_before_break,
        format_time(a.start_time),
        format_time(a.end_time),
        DAY_NAMES.join(", "),
        days,
        m.wait_during_fullscreen,
        MAX_APPS,
        apps.join(", "),
        k.sound,
        VOLUME.min,
        VOLUME.max,
        k.volume,
        toml::Value::String(k.take_break_shortcut.clone()),
        toml::Value::String(k.pause_shortcut.clone()),
        g.check_for_updates,
        g.start_at_login,
        g.theme.as_str(),
    ) + &encode_exercises(&settings.exercises)
}

/// The `[exercises]` section, written after the others because each
/// exercise is its own `[[exercises.list]]` table.
fn encode_exercises(exercises: &Exercises) -> String {
    let quote = |t: &str| toml::Value::String(t.to_string()).to_string();
    let mut out = format!(
        "\n\
         [exercises]\n\
         # The exercises breaks use, in this order. Each has a name, one sentence\n\
         # on why it helps (why), 1 to {MAX_STEPS} steps, and on = true or false.\n\
         # Keep at least 1 on. Add your own with another [[exercises.list]].\n"
    );
    for ex in &exercises.list {
        let steps: Vec<String> = ex.steps.iter().map(|s| quote(s)).collect();
        out.push_str(&format!(
            "\n[[exercises.list]]\nname = {}\nwhy = {}\nsteps = [{}]\non = {}\n",
            quote(&ex.name),
            quote(&ex.why),
            steps.join(", "),
            ex.on,
        ));
    }
    out
}

/// The text of `config.toml` after saving `settings` into `existing`, the
/// file as it is now. Only values that differ are rewritten, each keeping
/// its trailing comment; the user's comments, blank lines and key order
/// stay. Keys the file lacks are added with the comments [`encode`] gives
/// them, and keys Sitless does not know are dropped so the file loads
/// again. Works on every key [`encode`] writes, so a new section needs
/// nothing here. Text that is empty or not TOML is replaced by [`encode`].
pub fn update(existing: &str, settings: &Settings) -> String {
    use toml_edit::DocumentMut;
    let fresh = encode(settings);
    if existing.trim().is_empty() {
        return fresh;
    }
    let defaults = encode(&Settings::default());
    let (Ok(mut doc), Ok(wanted), Ok(defaults)) = (
        existing.parse::<DocumentMut>(),
        fresh.parse::<DocumentMut>(),
        defaults.parse::<DocumentMut>(),
    ) else {
        return fresh;
    };
    merge_table(
        doc.as_table_mut(),
        wanted.as_table(),
        Some(defaults.as_table()),
        false,
    );
    let text = doc.to_string();
    // A layout this merge cannot keep (say, a table written twice in
    // different styles) gets the plain file rather than wrong settings.
    if parse(&text).as_ref() == Ok(settings) {
        text
    } else {
        fresh
    }
}

/// Make `old` hold the values of `new`, keeping `old`'s formatting.
/// A key `old` lacks is only added when its value is not the default
/// (a missing key means the default), so a save changes no more than it
/// must. `inline` is true inside `{ ... }`, where comments cannot go.
fn merge_table(
    old: &mut dyn toml_edit::TableLike,
    new: &dyn toml_edit::TableLike,
    defaults: Option<&dyn toml_edit::TableLike>,
    inline: bool,
) {
    use toml_edit::Item;
    let unknown: Vec<String> = old
        .iter()
        .filter(|(k, _)| !new.contains_key(k))
        .map(|(k, _)| k.to_string())
        .collect();
    for key in unknown {
        old.remove(&key);
    }
    for (key, new_item) in new.iter() {
        let default = defaults.and_then(|d| d.get(key));
        let Some(old_item) = old.get_mut(key) else {
            if default.is_some_and(|d| same_item(d, new_item)) {
                continue;
            }
            let mut item = new_item.clone();
            if inline {
                if let Item::Table(t) = item {
                    item = Item::Value(t.into_inline_table().into());
                }
                if let Some(v) = item.as_value_mut() {
                    v.decor_mut().clear();
                }
                old.insert(key, item);
            } else {
                if let Item::Table(t) = &mut item {
                    // Goes after the tables already in the file.
                    t.set_position(None);
                }
                let (full_key, _) = new.get_key_value(key).expect("key is in new");
                old.entry_format(full_key).or_insert(item);
            }
            continue;
        };
        if let (Some(old_list), Some(new_list)) = (
            old_item.as_array_of_tables_mut(),
            new_item.as_array_of_tables(),
        ) {
            merge_array_of_tables(old_list, new_list);
            continue;
        }
        match (old_item.is_table_like(), new_item.as_table_like()) {
            (true, Some(new_table)) => {
                let is_inline = inline || old_item.is_inline_table();
                let old_table = old_item.as_table_like_mut().expect("table-like");
                let default = default.and_then(|d| d.as_table_like());
                merge_table(old_table, new_table, default, is_inline);
            }
            _ => match (old_item.as_value_mut(), new_item.as_value()) {
                (Some(old_value), Some(new_value)) => {
                    if !same_value(old_value, new_value) {
                        let decor = old_value.decor().clone();
                        *old_value = new_value.clone();
                        *old_value.decor_mut() = decor;
                    }
                }
                _ => *old_item = new_item.clone(),
            },
        }
    }
}

/// Make the `[[...]]` tables of `old` (such as `[[exercises.list]]`) hold
/// those of `new`, one by one, so each keeps its comments; extra ones in
/// `old` go, extra ones in `new` are added after the last one.
fn merge_array_of_tables(old: &mut toml_edit::ArrayOfTables, new: &toml_edit::ArrayOfTables) {
    while old.len() > new.len() {
        old.remove(old.len() - 1);
    }
    for (i, new_table) in new.iter().enumerate() {
        if let Some(old_table) = old.get_mut(i) {
            merge_table(old_table, new_table, None, false);
        } else {
            let after = old.iter().last().and_then(|t| t.position());
            let mut table = new_table.clone();
            table.set_position(after);
            old.push(table);
        }
    }
}

/// Equal as TOML, whatever the formatting.
fn same_item(a: &toml_edit::Item, b: &toml_edit::Item) -> bool {
    if let (Some(a), Some(b)) = (a.as_array_of_tables(), b.as_array_of_tables()) {
        return a.len() == b.len()
            && a.iter().zip(b.iter()).all(|(a, b)| {
                same_item(
                    &toml_edit::Item::Table(a.clone()),
                    &toml_edit::Item::Table(b.clone()),
                )
            });
    }
    match (a.as_table_like(), b.as_table_like()) {
        (Some(a), Some(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| same_item(v, w)))
        }
        _ => match (a.as_value(), b.as_value()) {
            (Some(a), Some(b)) => same_value(a, b),
            _ => false,
        },
    }
}

/// Equal as TOML values, whatever the formatting.
fn same_value(a: &toml_edit::Value, b: &toml_edit::Value) -> bool {
    use toml_edit::Value as V;
    match (a, b) {
        (V::String(a), V::String(b)) => a.value() == b.value(),
        (V::Integer(a), V::Integer(b)) => a.value() == b.value(),
        (V::Float(a), V::Float(b)) => a.value().to_bits() == b.value().to_bits(),
        (V::Boolean(a), V::Boolean(b)) => a.value() == b.value(),
        (V::Datetime(a), V::Datetime(b)) => a.value() == b.value(),
        (V::Array(a), V::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| same_value(a, b))
        }
        (V::InlineTable(a), V::InlineTable(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| same_value(v, w)))
        }
        _ => false,
    }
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
                    self.settings = s.clone();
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
