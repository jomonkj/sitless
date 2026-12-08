//! Sitless engine: a pure reducer with no I/O.
//!
//! `step(state, event, now)` returns the next state and the effects the
//! shell must apply. Time is always passed in, so tests drive it with a
//! [`FakeClock`].

mod active_hours;
mod clock;
pub mod data;
mod exercises;
pub mod meetings;
mod platform;
pub mod settings;
mod sitting;
pub mod update;

use std::time::Duration;

pub use active_hours::{ActiveHours, DAY_MINUTES};
pub use clock::{Clock, FakeClock, Mono, Now, SystemClock, Wall};
pub use data::Progress;
pub use exercises::{
    BUILTIN_EXERCISES, Exercise, Rotation, SAFETY_LINE, WALKING_BREAK, exercise_for,
};
pub use platform::{FakePlatform, FrontApp, Platform, SystemEvent, tick_events};
pub use sitting::SittingTime;

/// Schedule settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sitting: Duration,
    pub short_break: Duration,
    /// Time without input that counts as a break.
    pub idle_limit: Duration,
    /// How long before a break the warning appears; `None` turns it off.
    pub warning: Option<Duration>,
    /// How far **Snooze** pushes a break back.
    pub snooze: Duration,
    /// How long **Pause** stops reminders.
    pub pause: Duration,
    /// A full-screen app in front holds a due break, like a meeting app.
    pub wait_fullscreen: bool,
    /// Which exercises breaks use, in turn.
    pub exercises: Rotation,
    /// A longer break after some short ones; `None` turns long breaks off.
    pub long_break: Option<LongBreak>,
    /// When reminders run. Needs wall time; steps without it always run.
    pub active_hours: ActiveHours,
}

/// Long-break settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongBreak {
    /// Completed short breaks before a long one.
    pub after: u32,
    /// How long each long break lasts.
    pub duration: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sitting: Duration::from_secs(30 * 60),
            short_break: Duration::from_secs(2 * 60),
            idle_limit: Duration::from_secs(2 * 60),
            warning: Some(Duration::from_secs(60)),
            snooze: Duration::from_secs(5 * 60),
            pause: Duration::from_secs(60 * 60),
            long_break: None,
            active_hours: ActiveHours::ALWAYS,
            wait_fullscreen: true,
            exercises: Rotation::default(),
        }
    }
}

/// Inputs to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Time passed; sent by the shell about once a second.
    Tick,
    /// Time since the last keyboard or mouse input. The shell sends it
    /// before each `Tick`.
    IdleFor(Duration),
    /// The computer is going to sleep.
    Sleep,
    /// The computer woke from sleep.
    Wake,
    /// The screen locked.
    Lock,
    /// The screen unlocked.
    Unlock,
    /// The settings changed (Settings window, import or an edit of
    /// `config.toml`). A break in progress keeps its length; time already
    /// sat counts toward the new sitting time.
    ConfigChanged(Config),
    /// The user pressed a button, a tray item or a shortcut.
    User(UserAction),
    /// What is in front now: an app from the meeting list, and whether
    /// the front app fills a screen. The shell sends it before each `Tick`.
    FrontApp { meeting: bool, fullscreen: bool },
}

/// Things the user can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserAction {
    /// **OK** on the warning: hide it, keep the break time.
    DismissWarning,
    /// Tray item, shortcut or **Start now**: start a break at once.
    TakeBreakNow,
    /// Push the current break back by `Config::snooze`. Once per break.
    Snooze,
    /// **Skip break**: the first press arms the confirm, the second skips.
    Skip,
    /// Stop reminders for `Config::pause`.
    Pause,
    /// End a pause early.
    Resume,
    /// **I understand, start** on the first-run screen: begin the first
    /// sitting period. Does nothing once started.
    Start,
}

/// Sounds the shell can play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    BreakStart,
    BreakEnd,
}

/// Kind of break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Short,
    /// The walking break after `LongBreak::after` completed short breaks.
    Long,
}

/// Work the shell must do after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Show the notice that a break with exercise `exercise` (an index
    /// into the settings' exercise list) starts in `starts_in`.
    ShowWarning {
        starts_in: Duration,
        exercise: usize,
    },
    /// Hide the warning notice.
    HideWarning,
    /// Open the pause windows, count down `duration` and show exercise
    /// `exercise` (an index into the settings' exercise list) on the main
    /// monitor.
    StartBreak {
        kind: BreakKind,
        duration: Duration,
        exercise: usize,
    },
    /// Close the pause window.
    EndBreak { outcome: Outcome },
    /// Play a short sound.
    PlaySound(Sound),
    /// Ask the daily pain check-in ("How is your back today?"). Sent after
    /// the first taken break of each local day, once.
    AskPain,
    /// Save the break history and this progress, so a restart carries on
    /// with the same exercise and long-break count.
    Persist(Progress),
}

/// How a break ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The break ran to 0:00, or the user left the computer during it.
    Taken,
    /// Pushed back by a snooze; the same break comes back later.
    Snoozed,
    /// The user confirmed **Skip break**.
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Sitting {
        break_due: Mono,
        warned: bool,
    },
    OnBreak {
        kind: BreakKind,
        ends: Mono,
        exercise: usize,
        skip_armed: bool,
    },
    /// Reminders are off until `until` or **Resume**.
    Paused {
        until: Mono,
    },
    /// Outside active hours or days: no countdown, no warning, no break
    /// unless the user asks for one.
    Quiet,
    /// The countdown is stopped until the computer is awake and unlocked.
    Away {
        asleep: bool,
        locked: bool,
    },
    /// First run: nothing counts down until [`UserAction::Start`].
    NotStarted,
}

/// Engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    config: Config,
    phase: Phase,
    /// The current break has been snoozed once already.
    snooze_used: bool,
    /// Index into the exercise list for the next break; always one that is on.
    next_exercise: usize,
    breaks_since_long_break: u32,
    /// Local day of the last step that carried wall time.
    today: Option<i64>,
    /// Local day the pain check-in was last asked or answered.
    pain_day: Option<i64>,
    /// No input for at least `Config::idle_limit`: away from the desk.
    idle: bool,
    /// The front app is on the meeting list.
    meeting_in_front: bool,
    /// The front app fills a screen.
    fullscreen_in_front: bool,
}

impl State {
    pub fn new(config: Config, now: Mono) -> Self {
        Self {
            config,
            phase: sitting_from(&config, now),
            snooze_used: false,
            next_exercise: config.exercises.first_from(0),
            breaks_since_long_break: 0,
            today: None,
            pain_day: None,
            idle: false,
            meeting_in_front: false,
            fullscreen_in_front: false,
        }
    }

    /// The first-run screen is up: no countdown and no reminders until
    /// [`UserAction::Start`]. Settings changes are kept for the start.
    pub fn before_first_run(config: Config) -> Self {
        Self {
            phase: Phase::NotStarted,
            ..Self::new(config, Mono::ZERO)
        }
    }

    /// False until the first-run screen's **I understand, start**.
    pub fn is_started(&self) -> bool {
        !matches!(self.phase, Phase::NotStarted)
    }

    /// Index into the exercise list of the exercise for the current
    /// break, or `None` outside a break.
    pub fn current_exercise(&self) -> Option<usize> {
        match self.phase {
            Phase::OnBreak { exercise, .. } => Some(exercise),
            Phase::Sitting { .. }
            | Phase::Paused { .. }
            | Phase::Away { .. }
            | Phase::Quiet
            | Phase::NotStarted => None,
        }
    }

    /// Index into the exercise list of the exercise the next break will use.
    pub fn next_exercise(&self) -> usize {
        self.next_exercise
    }

    /// Carry on from progress saved before a restart: the next exercise
    /// (the next one on from there, so a shorter list starts again from
    /// the top) and the short breaks since the last long one.
    pub fn with_progress(mut self, progress: Progress) -> Self {
        let rotation = self.config.exercises;
        self.next_exercise = if progress.next_exercise < rotation.len() {
            rotation.first_from(progress.next_exercise)
        } else {
            rotation.first_from(0)
        };
        self.breaks_since_long_break = progress.breaks_since_long_break;
        self
    }

    /// The pain check-in was already answered on `wall`'s local day (before
    /// a restart), so it is not asked again that day.
    pub fn with_pain_answered(mut self, wall: Wall) -> Self {
        self.pain_day = Some(wall.local_day());
        self
    }

    /// What a restart must keep.
    pub fn progress(&self) -> Progress {
        Progress {
            next_exercise: self.next_exercise,
            breaks_since_long_break: self.breaks_since_long_break,
        }
    }

    /// The schedule is running and the user is at the desk: started, not
    /// on a break, paused, quiet, asleep, locked or idle. Only this time
    /// counts as sitting in History.
    pub fn is_sitting(&self) -> bool {
        matches!(self.phase, Phase::Sitting { .. }) && !self.idle
    }

    /// Short breaks taken since the last long break. Idle resets do not count.
    pub fn breaks_since_long_break(&self) -> u32 {
        self.breaks_since_long_break
    }

    /// The schedule in use.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Kind of the break in progress, or `None` outside a break.
    pub fn current_break_kind(&self) -> Option<BreakKind> {
        match self.phase {
            Phase::OnBreak { kind, .. } => Some(kind),
            _ => None,
        }
    }

    /// Kind of the next break that is not already running.
    pub fn next_break_kind(&self) -> BreakKind {
        match self.config.long_break {
            Some(long) if self.breaks_since_long_break >= long.after => BreakKind::Long,
            _ => BreakKind::Short,
        }
    }

    /// Short breaks still to take before the long break: `Some(0)` when the
    /// next break is long, `None` when long breaks are off. During a long
    /// break this counts from after it.
    pub fn breaks_until_long(&self) -> Option<u32> {
        let long = self.config.long_break?;
        if self.current_break_kind() == Some(BreakKind::Long) {
            return Some(long.after);
        }
        Some(long.after.saturating_sub(self.breaks_since_long_break))
    }

    /// Whole minutes (rounded up) until the next break, or `None` during a
    /// break or a pause. While the countdown is stopped (sleep or lock) this
    /// is the full sitting time, because that is where it restarts.
    pub fn minutes_to_break(&self, now: Mono) -> Option<u64> {
        self.seconds_to_break(now).map(|s| s.div_ceil(60))
    }

    /// Whole seconds (rounded up) until the next break, or `None` during a
    /// break or a pause.
    pub fn seconds_to_break(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { break_due, .. } => Some(ceil_secs(break_due.saturating_since(now))),
            Phase::Away { .. } => Some(ceil_secs(self.config.sitting)),
            Phase::OnBreak { .. } | Phase::Paused { .. } | Phase::Quiet | Phase::NotStarted => None,
        }
    }

    /// When the sitting countdown reaches zero, or `None` outside it. The
    /// shell logs each break start against this, for the timer-accuracy
    /// measurement.
    pub fn break_due(&self) -> Option<Mono> {
        match self.phase {
            Phase::Sitting { break_due, .. } => Some(break_due),
            Phase::OnBreak { .. }
            | Phase::Paused { .. }
            | Phase::Away { .. }
            | Phase::Quiet
            | Phase::NotStarted => None,
        }
    }

    /// The break is due but waits for a meeting app or a full-screen app
    /// to leave the front.
    pub fn waiting_for_app(&self, now: Mono) -> bool {
        matches!(self.phase, Phase::Sitting { break_due, .. } if now >= break_due) && self.holding()
    }

    /// A meeting app, or a full-screen app with the switch on, is in front:
    /// no scheduled break or warning may start.
    fn holding(&self) -> bool {
        self.meeting_in_front || (self.fullscreen_in_front && self.config.wait_fullscreen)
    }

    /// True while sleep or lock has stopped the countdown.
    pub fn is_stopped(&self) -> bool {
        matches!(self.phase, Phase::Away { .. })
    }

    /// Outside active hours or days.
    pub fn is_quiet(&self) -> bool {
        matches!(self.phase, Phase::Quiet)
    }

    /// Reminders are paused.
    pub fn is_paused(&self) -> bool {
        matches!(self.phase, Phase::Paused { .. })
    }

    /// The coming or current break was already snoozed, so **Snooze** is spent.
    pub fn snooze_used(&self) -> bool {
        self.snooze_used
    }

    /// **Skip break** was pressed once in this break; the next press skips it.
    pub fn skip_armed(&self) -> bool {
        matches!(
            self.phase,
            Phase::OnBreak {
                skip_armed: true,
                ..
            }
        )
    }

    /// Whole seconds (rounded up) left in the current break, or `None` outside a break.
    pub fn break_seconds_left(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::OnBreak { ends, .. } => Some(ceil_secs(ends.saturating_since(now))),
            Phase::Sitting { .. }
            | Phase::Paused { .. }
            | Phase::Away { .. }
            | Phase::Quiet
            | Phase::NotStarted => None,
        }
    }

    /// Follows the local day of the step, in either direction (midnight, a
    /// time-zone change, a clock change). A new day asks the pain check-in
    /// again after its first taken break.
    fn on_day(&self, wall: Option<Wall>) -> State {
        let mut next = *self;
        if let Some(day) = wall.map(Wall::local_day) {
            next.today = Some(day);
        }
        next
    }

    /// The warning is showing.
    fn warned(&self) -> bool {
        matches!(self.phase, Phase::Sitting { warned: true, .. })
    }
}

/// `HideWarning` if the warning is up, else nothing.
fn hide_warning(warned: bool) -> Vec<Effect> {
    if warned {
        vec![Effect::HideWarning]
    } else {
        Vec::new()
    }
}

fn ceil_secs(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

/// The reducer: next state and effects for `event` at time `now`.
///
/// `now` is a [`Mono`] or a [`Now`] that also carries wall time. Wall time
/// only decides the local day; every duration uses `now.mono`.
pub fn step(state: &State, event: &Event, now: impl Into<Now>) -> (State, Vec<Effect>) {
    let now = now.into();
    let wall = now.wall;
    let state = &state.on_day(wall);
    let now = now.mono;
    if !state.is_started() {
        return before_start(state, event, now);
    }
    // Checked before the event, so nothing starts outside active hours,
    // and after it, so a new state or new hours take effect at once.
    let (state, mut effects) = follow_active_hours(state, wall, now);
    let (state, more) = match event {
        Event::Tick => tick(&state, now),
        Event::IdleFor(idle) => idle_for(&state, *idle, now),
        Event::Sleep => go_away(&state, Reason::Sleep, now),
        Event::Wake => come_back(&state, Reason::Sleep, now),
        Event::Lock => go_away(&state, Reason::Lock, now),
        Event::Unlock => come_back(&state, Reason::Lock, now),
        Event::ConfigChanged(config) => config_changed(&state, *config, now),
        Event::User(action) => user(&state, *action, now),
        Event::FrontApp {
            meeting,
            fullscreen,
        } => front_app(&state, *meeting, *fullscreen),
    };
    effects.extend(more);
    let (state, more) = follow_active_hours(&state, wall, now);
    effects.extend(more);
    (state, effects)
}

/// Sitting outside active hours goes quiet (hiding the warning); quiet
/// inside them starts a fresh sitting countdown. A break, a pause or time
/// away carries on and is checked again when it ends.
fn follow_active_hours(state: &State, wall: Option<Wall>, now: Mono) -> (State, Vec<Effect>) {
    let active = wall.is_none_or(|w| state.config.active_hours.contains(w));
    match state.phase {
        Phase::Sitting { warned, .. } if !active => {
            let mut next = *state;
            next.phase = Phase::Quiet;
            next.snooze_used = false;
            let effects = hide_warning(warned);
            (next, effects)
        }
        Phase::Quiet if active => restart_sitting(state, now),
        _ => (*state, Vec::new()),
    }
}

/// A new front app. While it holds breaks, a warning that is up hides; it
/// shows again if the app leaves before the break is due.
fn front_app(state: &State, meeting: bool, fullscreen: bool) -> (State, Vec<Effect>) {
    let mut next = *state;
    next.meeting_in_front = meeting;
    next.fullscreen_in_front = fullscreen;
    let effects = hide_warning_if_holding(&mut next);
    (next, effects)
}

/// Takes the warning down while breaks are held.
fn hide_warning_if_holding(state: &mut State) -> Vec<Effect> {
    match state.phase {
        Phase::Sitting {
            break_due,
            warned: true,
        } if state.holding() => {
            state.phase = Phase::Sitting {
                break_due,
                warned: false,
            };
            vec![Effect::HideWarning]
        }
        _ => Vec::new(),
    }
}

/// Before the first run ends only the settings and **Start** count.
fn before_start(state: &State, event: &Event, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    match event {
        Event::ConfigChanged(config) => {
            next.config = *config;
            next.next_exercise = config.exercises.first_from(state.next_exercise);
        }
        Event::User(UserAction::Start) => next.phase = sitting_from(&state.config, now),
        _ => {}
    }
    (next, Vec::new())
}

fn user(state: &State, action: UserAction, now: Mono) -> (State, Vec<Effect>) {
    match action {
        UserAction::DismissWarning => (*state, vec![Effect::HideWarning]),
        UserAction::TakeBreakNow => match state.phase {
            Phase::OnBreak { .. } | Phase::NotStarted => (*state, Vec::new()),
            Phase::Sitting { .. } | Phase::Paused { .. } | Phase::Away { .. } | Phase::Quiet => {
                begin_break(state, now)
            }
        },
        UserAction::Snooze => match state.phase {
            Phase::OnBreak { .. } if !state.snooze_used => {
                let (mut next, effects) = end_break(state, now, Outcome::Snoozed);
                next.phase = Phase::Sitting {
                    break_due: now + state.config.snooze,
                    warned: false,
                };
                (next, effects)
            }
            _ => (*state, Vec::new()),
        },
        UserAction::Skip => match state.phase {
            Phase::OnBreak {
                skip_armed: true, ..
            } => end_break(state, now, Outcome::Skipped),
            Phase::OnBreak {
                kind,
                ends,
                exercise,
                ..
            } => {
                let mut next = *state;
                next.phase = Phase::OnBreak {
                    kind,
                    ends,
                    exercise,
                    skip_armed: true,
                };
                (next, Vec::new())
            }
            Phase::Sitting { .. }
            | Phase::Paused { .. }
            | Phase::Away { .. }
            | Phase::Quiet
            | Phase::NotStarted => (*state, Vec::new()),
        },
        UserAction::Pause => match state.phase {
            Phase::Sitting { warned, .. } => {
                let mut next = *state;
                next.phase = Phase::Paused {
                    until: now + state.config.pause,
                };
                // Pausing gives up the coming break, so its snooze resets too.
                next.snooze_used = false;
                let effects = hide_warning(warned);
                (next, effects)
            }
            // The pause screen has its own Snooze and Skip; a pause there
            // would be a skip without the confirm. Away, nobody can press it.
            // Quiet, there is nothing to pause.
            Phase::OnBreak { .. }
            | Phase::Paused { .. }
            | Phase::Away { .. }
            | Phase::Quiet
            | Phase::NotStarted => (*state, Vec::new()),
        },
        UserAction::Resume => match state.phase {
            Phase::Paused { .. } => restart_sitting(state, now),
            _ => (*state, Vec::new()),
        },
        // Handled before the first run ends; afterwards it does nothing.
        UserAction::Start => (*state, Vec::new()),
    }
}

/// Why the countdown is stopped.
#[derive(Clone, Copy)]
enum Reason {
    Sleep,
    Lock,
}

/// Sleep or lock stops the countdown. A break in progress ends as taken:
/// the user has left the computer. A pause keeps running on its own clock.
fn go_away(state: &State, reason: Reason, now: Mono) -> (State, Vec<Effect>) {
    let (mut next, effects, (mut asleep, mut locked)) = match state.phase {
        Phase::Paused { .. } | Phase::NotStarted => return (*state, Vec::new()),
        Phase::Quiet => (*state, Vec::new(), (false, false)),
        Phase::Away { asleep, locked } => (*state, Vec::new(), (asleep, locked)),
        Phase::OnBreak { .. } => {
            let (next, effects) = end_break(state, now, Outcome::Taken);
            (next, effects, (false, false))
        }
        Phase::Sitting { warned, .. } => {
            let effects = hide_warning(warned);
            (*state, effects, (false, false))
        }
    };
    match reason {
        Reason::Sleep => asleep = true,
        Reason::Lock => locked = true,
    }
    next.phase = Phase::Away { asleep, locked };
    (next, effects)
}

/// Wake or unlock. Once the computer is both awake and unlocked, the
/// countdown restarts from the full sitting time. A wake or unlock with no
/// matching sleep or lock (a missed notification) also restarts it.
fn come_back(state: &State, reason: Reason, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    next.phase = match (state.phase, reason) {
        (Phase::OnBreak { .. } | Phase::Paused { .. } | Phase::Quiet | Phase::NotStarted, _) => {
            state.phase
        }
        (Phase::Away { locked: true, .. }, Reason::Sleep) => Phase::Away {
            asleep: false,
            locked: true,
        },
        (Phase::Away { asleep: true, .. }, Reason::Lock) => Phase::Away {
            asleep: true,
            locked: false,
        },
        (Phase::Sitting { .. } | Phase::Away { .. }, _) => {
            return restart_sitting(state, now);
        }
    };
    (next, Vec::new())
}

/// Idle at or over the limit is a completed break: the sitting countdown
/// restarts from full. It is not a taken break, so it is not counted.
fn idle_for(state: &State, idle: Duration, now: Mono) -> (State, Vec<Effect>) {
    let away = idle >= state.config.idle_limit;
    let (mut next, effects) = match state.phase {
        Phase::Sitting { .. } if away => restart_sitting(state, now),
        _ => (*state, Vec::new()),
    };
    next.idle = away;
    (next, effects)
}

/// A fresh sitting countdown after a pause, an idle spell or time away.
/// The coming break is a new one, so its snooze is available again.
fn restart_sitting(state: &State, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    next.phase = sitting_from(&state.config, now);
    next.snooze_used = false;
    let effects = hide_warning(state.warned());
    (next, effects)
}

fn config_changed(state: &State, config: Config, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    next.config = config;
    // An exercise turned off or removed hands the next break to the next one on.
    next.next_exercise = config.exercises.first_from(state.next_exercise);
    let mut effects = Vec::new();
    if let Phase::Sitting { break_due, warned } = state.phase {
        let started = break_due.saturating_sub(state.config.sitting);
        let break_due = started + config.sitting;
        // A warning already shown stays only if the break is still that close.
        let still_warned = warned && config.warning.is_some_and(|lead| now + lead >= break_due);
        if warned && !still_warned {
            effects.push(Effect::HideWarning);
        }
        next.phase = Phase::Sitting {
            break_due,
            warned: still_warned,
        };
    }
    effects.extend(hide_warning_if_holding(&mut next));
    (next, effects)
}

fn tick(state: &State, now: Mono) -> (State, Vec<Effect>) {
    match state.phase {
        Phase::Sitting { .. } if state.holding() => (*state, Vec::new()),
        Phase::Sitting { break_due, .. } if now >= break_due => begin_break(state, now),
        Phase::Paused { until } if now >= until => restart_sitting(state, now),
        Phase::Sitting {
            break_due,
            warned: false,
        } => match state.config.warning {
            Some(lead) if now + lead >= break_due => {
                let mut next = *state;
                next.phase = Phase::Sitting {
                    break_due,
                    warned: true,
                };
                let starts_in = break_due.saturating_since(now);
                let exercise = state.next_exercise;
                (
                    next,
                    vec![Effect::ShowWarning {
                        starts_in,
                        exercise,
                    }],
                )
            }
            _ => (*state, Vec::new()),
        },
        Phase::OnBreak { ends, .. } if now >= ends => {
            let (next, mut effects) = end_break(state, now, Outcome::Taken);
            effects.push(Effect::PlaySound(Sound::BreakEnd));
            (next, effects)
        }
        _ => (*state, Vec::new()),
    }
}

/// Open a short break now, hiding the warning if it is up.
fn begin_break(state: &State, now: Mono) -> (State, Vec<Effect>) {
    let mut effects = hide_warning(state.warned());
    let kind = state.next_break_kind();
    let duration = match (kind, state.config.long_break) {
        (BreakKind::Long, Some(long)) => long.duration,
        _ => state.config.short_break,
    };
    let exercise = state.next_exercise;
    let mut next = *state;
    next.phase = Phase::OnBreak {
        kind,
        ends: now + duration,
        exercise,
        skip_armed: false,
    };
    effects.push(Effect::StartBreak {
        kind,
        duration,
        exercise,
    });
    effects.push(Effect::PlaySound(Sound::BreakStart));
    (next, effects)
}

/// Close the break and start a fresh sitting countdown.
fn end_break(state: &State, now: Mono, outcome: Outcome) -> (State, Vec<Effect>) {
    let mut next = *state;
    next.phase = sitting_from(&state.config, now);
    // A snoozed break comes back as the same break; any other end starts a new one.
    next.snooze_used = outcome == Outcome::Snoozed;
    let kind = state.current_break_kind();
    // A snoozed break keeps its exercise; a taken or skipped short one moves
    // on to the next one on. A long break is a walk, so the exercise waits
    // for the next short one.
    if outcome != Outcome::Snoozed && kind != Some(BreakKind::Long) {
        next.next_exercise = state.config.exercises.next_after(state.next_exercise);
    }
    let mut effects = vec![Effect::EndBreak { outcome }];
    if outcome == Outcome::Taken {
        next.breaks_since_long_break = match kind {
            Some(BreakKind::Long) => 0,
            _ => state.breaks_since_long_break.saturating_add(1),
        };
        // The first taken break of the day asks how the back is.
        if state.today.is_some() && state.pain_day != state.today {
            next.pain_day = state.today;
            effects.push(Effect::AskPain);
        }
    }
    // A snoozed break comes back, so there is nothing new to keep yet.
    if outcome != Outcome::Snoozed {
        effects.push(Effect::Persist(next.progress()));
    }
    (next, effects)
}

fn sitting_from(config: &Config, now: Mono) -> Phase {
    Phase::Sitting {
        break_due: now + config.sitting,
        warned: false,
    }
}
