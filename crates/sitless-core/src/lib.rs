//! Sitless engine: a pure reducer with no I/O.
//!
//! `step(state, event, now)` returns the next state and the effects the
//! shell must apply. Time is always passed in, so tests drive it with a
//! [`FakeClock`].

mod clock;
pub mod data;
mod exercises;
pub mod update;

use std::time::Duration;

pub use clock::{Clock, FakeClock, Mono, SystemClock};
pub use exercises::{BUILTIN_EXERCISES, Exercise, SAFETY_LINE};

/// Schedule settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sitting: Duration,
    pub short_break: Duration,
    /// How long before a break the warning appears; `None` turns it off.
    pub warning: Option<Duration>,
    /// How far **Snooze** pushes a break back.
    pub snooze: Duration,
    /// How long **Pause** stops reminders.
    pub pause: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sitting: Duration::from_secs(30 * 60),
            short_break: Duration::from_secs(2 * 60),
            warning: Some(Duration::from_secs(60)),
            snooze: Duration::from_secs(5 * 60),
            pause: Duration::from_secs(60 * 60),
        }
    }
}

/// Inputs to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Time passed; sent by the shell about once a second.
    Tick,
    /// The user pressed a button, a tray item or a shortcut.
    User(UserAction),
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
}

/// Sounds the shell can play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    BreakStart,
    BreakEnd,
}

/// Kind of break. Only short breaks exist so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Short,
}

/// Work the shell must do after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Show the notice that a break with `BUILTIN_EXERCISES[exercise]`
    /// starts in `starts_in`.
    ShowWarning { starts_in: Duration, exercise: usize },
    /// Hide the warning notice.
    HideWarning,
    /// Open the pause windows, count down `duration` and show
    /// `BUILTIN_EXERCISES[exercise]` on the main monitor.
    StartBreak {
        kind: BreakKind,
        duration: Duration,
        exercise: usize,
    },
    /// Close the pause window.
    EndBreak { outcome: Outcome },
    /// Play a short sound.
    PlaySound(Sound),
}

/// How a break ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The break ran to 0:00.
    Taken,
    /// Pushed back by a snooze; the same break comes back later.
    Snoozed,
    /// The user confirmed **Skip break**.
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Sitting { break_due: Mono, warned: bool },
    OnBreak {
        kind: BreakKind,
        ends: Mono,
        exercise: usize,
        skip_armed: bool,
    },
    Paused { until: Mono },
}

/// Engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    config: Config,
    phase: Phase,
    /// The current break has been snoozed once already.
    snooze_used: bool,
    /// Index into `BUILTIN_EXERCISES` for the next break.
    next_exercise: usize,
}

impl State {
    pub fn new(config: Config, now: Mono) -> Self {
        Self {
            config,
            phase: sitting_from(&config, now),
            snooze_used: false,
            next_exercise: 0,
        }
    }

    /// Index into `BUILTIN_EXERCISES` of the exercise for the current
    /// break, or `None` outside a break.
    pub fn current_exercise(&self) -> Option<usize> {
        match self.phase {
            Phase::OnBreak { exercise, .. } => Some(exercise),
            Phase::Sitting { .. } | Phase::Paused { .. } => None,
        }
    }

    /// Index into `BUILTIN_EXERCISES` of the exercise the next break will use.
    pub fn next_exercise(&self) -> usize {
        self.next_exercise
    }

    /// Whole minutes (rounded up) until the next break, or `None` during a
    /// break or a pause.
    pub fn minutes_to_break(&self, now: Mono) -> Option<u64> {
        self.seconds_to_break(now).map(|s| s.div_ceil(60))
    }

    /// Whole seconds (rounded up) until the next break, or `None` during a
    /// break or a pause.
    pub fn seconds_to_break(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { break_due, .. } => Some(ceil_secs(break_due.saturating_since(now))),
            Phase::OnBreak { .. } | Phase::Paused { .. } => None,
        }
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

    /// Whole seconds (rounded up) left in the current break, or `None` while sitting.
    pub fn break_seconds_left(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { .. } | Phase::Paused { .. } => None,
            Phase::OnBreak { ends, .. } => Some(ceil_secs(ends.saturating_since(now))),
        }
    }
}

fn ceil_secs(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

/// The reducer: next state and effects for `event` at time `now`.
pub fn step(state: &State, event: &Event, now: Mono) -> (State, Vec<Effect>) {
    match event {
        Event::Tick => tick(state, now),
        Event::User(UserAction::DismissWarning) => (*state, vec![Effect::HideWarning]),
        Event::User(UserAction::TakeBreakNow) => match state.phase {
            Phase::Sitting { .. } | Phase::Paused { .. } => begin_break(state, now),
            Phase::OnBreak { .. } => (*state, Vec::new()),
        },
        Event::User(UserAction::Snooze) => match state.phase {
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
        Event::User(UserAction::Skip) => match state.phase {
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
            Phase::Sitting { .. } | Phase::Paused { .. } => (*state, Vec::new()),
        },
        Event::User(UserAction::Pause) => match state.phase {
            Phase::Sitting { warned, .. } => {
                let mut next = *state;
                next.phase = Phase::Paused {
                    until: now + state.config.pause,
                };
                // Pausing gives up the coming break, so its snooze resets too.
                next.snooze_used = false;
                let effects = if warned {
                    vec![Effect::HideWarning]
                } else {
                    Vec::new()
                };
                (next, effects)
            }
            // The pause screen has its own Snooze and Skip; a pause there
            // would be a skip without the confirm.
            Phase::OnBreak { .. } | Phase::Paused { .. } => (*state, Vec::new()),
        },
        Event::User(UserAction::Resume) => match state.phase {
            Phase::Paused { .. } => resume(state, now),
            _ => (*state, Vec::new()),
        },
    }
}

fn resume(state: &State, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    next.phase = sitting_from(&state.config, now);
    (next, Vec::new())
}

fn tick(state: &State, now: Mono) -> (State, Vec<Effect>) {
    match state.phase {
        Phase::Sitting { break_due, .. } if now >= break_due => begin_break(state, now),
        Phase::Paused { until } if now >= until => resume(state, now),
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
                (next, vec![Effect::ShowWarning { starts_in, exercise }])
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
    let mut effects = Vec::new();
    if let Phase::Sitting { warned: true, .. } = state.phase {
        effects.push(Effect::HideWarning);
    }
    let kind = BreakKind::Short;
    let duration = state.config.short_break;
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
    // A snoozed break keeps its exercise; a taken or skipped one moves on.
    if outcome != Outcome::Snoozed {
        next.next_exercise = (state.next_exercise + 1) % BUILTIN_EXERCISES.len();
    }
    (next, vec![Effect::EndBreak { outcome }])
}

fn sitting_from(config: &Config, now: Mono) -> Phase {
    Phase::Sitting {
        break_due: now + config.sitting,
        warned: false,
    }
}
