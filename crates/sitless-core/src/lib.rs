//! Sitless engine: a pure reducer with no I/O.
//!
//! `step(state, event, now)` returns the next state and the effects the
//! shell must apply. Time is always passed in, so tests drive it with a
//! [`FakeClock`].

mod clock;
pub mod data;
mod exercises;
pub mod settings;

use std::time::Duration;

pub use clock::{Clock, FakeClock, Mono, SystemClock};
pub use exercises::{BUILTIN_EXERCISES, Exercise, SAFETY_LINE};

/// Schedule settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sitting: Duration,
    pub short_break: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sitting: Duration::from_secs(30 * 60),
            short_break: Duration::from_secs(2 * 60),
        }
    }
}

/// Inputs to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Time passed; sent by the shell about once a second.
    Tick,
    /// The settings changed (Settings window, import or an edit of
    /// `config.toml`). A break in progress keeps its length; time already
    /// sat counts toward the new sitting time.
    ConfigChanged(Config),
}

/// Kind of break. Only short breaks exist so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Short,
}

/// Work the shell must do after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Open the pause windows, count down `duration` and show
    /// `BUILTIN_EXERCISES[exercise]` on the main monitor.
    StartBreak {
        kind: BreakKind,
        duration: Duration,
        exercise: usize,
    },
    /// Close the pause window.
    EndBreak { outcome: Outcome },
}

/// How a break ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The break ran to 0:00.
    Taken,
    /// The user skipped the break.
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Sitting {
        break_due: Mono,
    },
    OnBreak {
        kind: BreakKind,
        ends: Mono,
        exercise: usize,
    },
}

/// Engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    config: Config,
    phase: Phase,
    /// Index into `BUILTIN_EXERCISES` for the next break.
    next_exercise: usize,
}

impl State {
    pub fn new(config: Config, now: Mono) -> Self {
        Self {
            config,
            phase: Phase::Sitting {
                break_due: now + config.sitting,
            },
            next_exercise: 0,
        }
    }

    /// Index into `BUILTIN_EXERCISES` of the exercise for the current
    /// break, or `None` while sitting.
    pub fn current_exercise(&self) -> Option<usize> {
        match self.phase {
            Phase::Sitting { .. } => None,
            Phase::OnBreak { exercise, .. } => Some(exercise),
        }
    }

    /// Whole minutes (rounded up) until the next break, or `None` during a break.
    pub fn minutes_to_break(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { break_due } => {
                Some(ceil_secs(break_due.saturating_since(now)).div_ceil(60))
            }
            Phase::OnBreak { .. } => None,
        }
    }

    /// Whole seconds (rounded up) left in the current break, or `None` while sitting.
    pub fn break_seconds_left(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { .. } => None,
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
        Event::ConfigChanged(config) => (config_changed(state, *config), Vec::new()),
    }
}

fn config_changed(state: &State, config: Config) -> State {
    let mut next = *state;
    next.config = config;
    if let Phase::Sitting { break_due } = state.phase {
        let started = break_due.saturating_sub(state.config.sitting);
        next.phase = Phase::Sitting {
            break_due: started + config.sitting,
        };
    }
    next
}

fn tick(state: &State, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    let mut effects = Vec::new();
    match state.phase {
        Phase::Sitting { break_due } if now >= break_due => {
            let kind = BreakKind::Short;
            let duration = state.config.short_break;
            let exercise = state.next_exercise;
            next.phase = Phase::OnBreak {
                kind,
                ends: now + duration,
                exercise,
            };
            next.next_exercise = (exercise + 1) % BUILTIN_EXERCISES.len();
            effects.push(Effect::StartBreak {
                kind,
                duration,
                exercise,
            });
        }
        Phase::OnBreak { ends, .. } if now >= ends => {
            next.phase = Phase::Sitting {
                break_due: now + state.config.sitting,
            };
            effects.push(Effect::EndBreak {
                outcome: Outcome::Taken,
            });
        }
        _ => {}
    }
    (next, effects)
}
