//! Sitless engine: a pure reducer with no I/O.
//!
//! `step(state, event, now)` returns the next state and the effects the
//! shell must apply. Time is always passed in, so tests drive it with a
//! [`FakeClock`].

mod clock;
pub mod data;
mod exercises;
mod platform;
pub mod settings;
pub mod update;

use std::time::Duration;

pub use clock::{Clock, FakeClock, Mono, Now, SystemClock, Wall};
pub use exercises::{BUILTIN_EXERCISES, Exercise, SAFETY_LINE};
pub use platform::{FakePlatform, Platform, SystemEvent, tick_events};

/// Schedule settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sitting: Duration,
    pub short_break: Duration,
    /// Time without input that counts as a break.
    pub idle_limit: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sitting: Duration::from_secs(30 * 60),
            short_break: Duration::from_secs(2 * 60),
            idle_limit: Duration::from_secs(2 * 60),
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
    /// The countdown is stopped until the computer is awake and unlocked.
    Away {
        asleep: bool,
        locked: bool,
    },
}

/// Engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    config: Config,
    phase: Phase,
    /// Index into `BUILTIN_EXERCISES` for the next break.
    next_exercise: usize,
    breaks_since_long_break: u32,
    /// Local day of the last step that carried wall time.
    today: Option<i64>,
    breaks_taken_today: u32,
}

impl State {
    pub fn new(config: Config, now: Mono) -> Self {
        Self {
            config,
            phase: Phase::Sitting {
                break_due: now + config.sitting,
            },
            next_exercise: 0,
            breaks_since_long_break: 0,
            today: None,
            breaks_taken_today: 0,
        }
    }

    /// Index into `BUILTIN_EXERCISES` of the exercise for the current
    /// break, or `None` while sitting or stopped.
    pub fn current_exercise(&self) -> Option<usize> {
        match self.phase {
            Phase::Sitting { .. } | Phase::Away { .. } => None,
            Phase::OnBreak { exercise, .. } => Some(exercise),
        }
    }

    /// Breaks taken since local midnight.
    pub fn breaks_taken_today(&self) -> u32 {
        self.breaks_taken_today
    }

    /// Short breaks taken since the last long break. Idle resets do not count.
    pub fn breaks_since_long_break(&self) -> u32 {
        self.breaks_since_long_break
    }

    /// Whole minutes (rounded up) until the next break, or `None` during a break.
    /// While the countdown is stopped (sleep or lock) this is the full
    /// sitting time, because that is where it restarts.
    pub fn minutes_to_break(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { break_due } => {
                Some(ceil_secs(break_due.saturating_since(now)).div_ceil(60))
            }
            Phase::OnBreak { .. } => None,
            Phase::Away { .. } => Some(ceil_secs(self.config.sitting).div_ceil(60)),
        }
    }

    /// True while sleep or lock has stopped the countdown.
    pub fn is_stopped(&self) -> bool {
        matches!(self.phase, Phase::Away { .. })
    }

    /// Whole seconds (rounded up) left in the current break, or `None` while sitting.
    pub fn break_seconds_left(&self, now: Mono) -> Option<u64> {
        match self.phase {
            Phase::Sitting { .. } | Phase::Away { .. } => None,
            Phase::OnBreak { ends, .. } => Some(ceil_secs(ends.saturating_since(now))),
        }
    }
}

impl State {
    /// Starts a new local day when the date differs from the last one seen,
    /// in either direction (midnight, a time-zone change, a clock change).
    fn on_day(&self, wall: Option<Wall>) -> State {
        let mut next = *self;
        if let Some(day) = wall.map(Wall::local_day)
            && self.today != Some(day)
        {
            next.today = Some(day);
            next.breaks_taken_today = 0;
        }
        next
    }

    /// Records a taken break and returns the effect that ends it.
    fn break_taken(&mut self) -> Effect {
        self.breaks_since_long_break += 1;
        self.breaks_taken_today += 1;
        Effect::EndBreak {
            outcome: Outcome::Taken,
        }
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
    let state = &state.on_day(now.wall);
    let now = now.mono;
    match event {
        Event::Tick => tick(state, now),
        Event::IdleFor(idle) => idle_for(state, *idle, now),
        Event::Sleep => go_away(state, Reason::Sleep),
        Event::Wake => come_back(state, Reason::Sleep, now),
        Event::Lock => go_away(state, Reason::Lock),
        Event::Unlock => come_back(state, Reason::Lock, now),
        Event::ConfigChanged(config) => (config_changed(state, *config), Vec::new()),
    }
}

/// Why the countdown is stopped.
#[derive(Clone, Copy)]
enum Reason {
    Sleep,
    Lock,
}

/// Sleep or lock stops the countdown. A break in progress ends as taken:
/// the user has left the computer.
fn go_away(state: &State, reason: Reason) -> (State, Vec<Effect>) {
    let mut next = *state;
    let mut effects = Vec::new();
    let (mut asleep, mut locked) = match state.phase {
        Phase::Away { asleep, locked } => (asleep, locked),
        Phase::OnBreak { .. } => {
            effects.push(next.break_taken());
            (false, false)
        }
        Phase::Sitting { .. } => (false, false),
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
        (Phase::OnBreak { .. }, _) => state.phase,
        (Phase::Away { locked: true, .. }, Reason::Sleep) => Phase::Away {
            asleep: false,
            locked: true,
        },
        (Phase::Away { asleep: true, .. }, Reason::Lock) => Phase::Away {
            asleep: true,
            locked: false,
        },
        _ => Phase::Sitting {
            break_due: now + state.config.sitting,
        },
    };
    (next, Vec::new())
}

/// Idle at or over the limit is a completed break: the sitting countdown
/// restarts from full. It is not a taken break, so it emits no effect.
fn idle_for(state: &State, idle: Duration, now: Mono) -> (State, Vec<Effect>) {
    let mut next = *state;
    if let Phase::Sitting { .. } = state.phase
        && idle >= state.config.idle_limit
    {
        next.phase = Phase::Sitting {
            break_due: now + state.config.sitting,
        };
    }
    (next, Vec::new())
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
            effects.push(next.break_taken());
        }
        _ => {}
    }
    (next, effects)
}
