//! Sitless engine: a pure reducer with no I/O.
//!
//! `step(state, event, now)` returns the next state and the effects the
//! shell must apply. Time is always passed in, so tests drive it with a
//! [`FakeClock`].

mod clock;

use std::time::Duration;

pub use clock::{Clock, FakeClock, Mono, SystemClock};

/// Schedule settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sitting: Duration,
    pub short_break: Duration,
    /// How long before a break the warning appears; `None` turns it off.
    pub warning: Option<Duration>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sitting: Duration::from_secs(30 * 60),
            short_break: Duration::from_secs(2 * 60),
            warning: Some(Duration::from_secs(60)),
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
}

/// Sounds the shell can play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {}

/// Kind of break. Only short breaks exist so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Short,
}

/// Work the shell must do after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Show the notice that a break starts in `starts_in`.
    ShowWarning { starts_in: Duration },
    /// Hide the warning notice.
    HideWarning,
    /// Open the pause window and count down `duration`.
    StartBreak { kind: BreakKind, duration: Duration },
    /// Close the pause window.
    EndBreak { outcome: Outcome },
}

/// How a break ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The break ran to 0:00.
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Sitting { break_due: Mono, warned: bool },
    OnBreak { kind: BreakKind, ends: Mono },
}

/// Engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    config: Config,
    phase: Phase,
}

impl State {
    pub fn new(config: Config, now: Mono) -> Self {
        Self {
            config,
            phase: Phase::Sitting {
                break_due: now + config.sitting,
                warned: false,
            },
        }
    }

    /// Whole minutes (rounded up) until the next break, or `None` during a break.
    pub fn minutes_to_break(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { break_due, .. } => {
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
        Event::User(UserAction::DismissWarning) => (*state, vec![Effect::HideWarning]),
    }
}

fn tick(state: &State, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    let mut effects = Vec::new();
    match state.phase {
        Phase::Sitting { break_due, .. } if now >= break_due => {
            let kind = BreakKind::Short;
            let duration = state.config.short_break;
            next.phase = Phase::OnBreak {
                kind,
                ends: now + duration,
            };
            effects.push(Effect::StartBreak { kind, duration });
        }
        Phase::Sitting {
            break_due,
            warned: false,
        } => {
            if let Some(lead) = state.config.warning
                && now + lead >= break_due
            {
                next.phase = Phase::Sitting {
                    break_due,
                    warned: true,
                };
                effects.push(Effect::ShowWarning {
                    starts_in: break_due.saturating_since(now),
                });
            }
        }
        Phase::OnBreak { ends, .. } if now >= ends => {
            next.phase = Phase::Sitting {
                break_due: now + state.config.sitting,
                warned: false,
            };
            effects.push(Effect::EndBreak {
                outcome: Outcome::Taken,
            });
        }
        _ => {}
    }
    (next, effects)
}
