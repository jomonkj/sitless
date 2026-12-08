//! The update flow, as a pure reducer.
//!
//! Rules: an automatic check runs only while updates are on, one check
//! runs at a time, and an update is installed only after the user says
//! yes to the version they were shown.

/// Who asked for a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// The shell's timer (at start and once a day). Skipped when updates are off.
    Automatic,
    /// The user picked "Check for updates" in the menu. Runs even when
    /// automatic checks are off, because the user asked for it.
    Manual,
}

/// Inputs to the update flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    CheckRequested(Check),
    /// The server has this newer version.
    Found(String),
    /// The server has nothing newer.
    NothingNew,
    /// The check, download or install failed.
    Failed,
    /// The user's answer to [`UpdateEffect::Ask`].
    Answered {
        install: bool,
    },
    /// The `check_for_updates` setting changed.
    SetEnabled(bool),
}

/// Work the shell must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEffect {
    /// Ask the update server whether a newer version exists.
    Check,
    /// Ask the user whether to install this version.
    Ask(String),
    /// Download and install this version, then restart.
    Install(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Checking,
    Asking(String),
    Installing,
}

/// Update flow state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateFlow {
    enabled: bool,
    phase: Phase,
}

impl UpdateFlow {
    /// `enabled` is the `check_for_updates` setting.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            phase: Phase::Idle,
        }
    }

    /// Whether automatic checks are on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The reducer: next state and effects for `event`.
    pub fn step(&self, event: UpdateEvent) -> (Self, Vec<UpdateEffect>) {
        let mut next = self.clone();
        let mut effects = Vec::new();
        match (event, &self.phase) {
            (UpdateEvent::SetEnabled(on), _) => next.enabled = on,
            (UpdateEvent::CheckRequested(who), Phase::Idle)
                if self.enabled || who == Check::Manual =>
            {
                next.phase = Phase::Checking;
                effects.push(UpdateEffect::Check);
            }
            (UpdateEvent::Found(version), Phase::Checking) => {
                next.phase = Phase::Asking(version.clone());
                effects.push(UpdateEffect::Ask(version));
            }
            (
                UpdateEvent::NothingNew | UpdateEvent::Failed,
                Phase::Checking | Phase::Installing,
            ) => {
                next.phase = Phase::Idle;
            }
            (UpdateEvent::Answered { install: true }, Phase::Asking(version)) => {
                effects.push(UpdateEffect::Install(version.clone()));
                next.phase = Phase::Installing;
            }
            (UpdateEvent::Answered { install: false }, Phase::Asking(_)) => {
                next.phase = Phase::Idle;
            }
            // Anything else arrived out of order: ignore it.
            _ => {}
        }
        (next, effects)
    }
}
