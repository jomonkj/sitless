//! What the shell needs from the operating system, as a trait. Real
//! adapters live in the shell (one per OS); [`FakePlatform`] drives tests.

use std::collections::VecDeque;
use std::time::Duration;

use crate::Event;
use crate::meetings::is_meeting_app;

/// Notifications the OS pushes when the user leaves or comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    Sleep,
    Wake,
    Lock,
    Unlock,
}

impl From<SystemEvent> for Event {
    fn from(e: SystemEvent) -> Self {
        match e {
            SystemEvent::Sleep => Event::Sleep,
            SystemEvent::Wake => Event::Wake,
            SystemEvent::Lock => Event::Lock,
            SystemEvent::Unlock => Event::Unlock,
        }
    }
}

/// The app in front, as the OS reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontApp {
    /// The app's own name, such as "zoom.us".
    pub name: String,
    /// The app's id, such as "us.zoom.xos", where the OS has one.
    pub bundle_id: Option<String>,
    /// One of its windows fills a screen.
    pub fullscreen: bool,
}

/// One operating system adapter.
pub trait Platform {
    /// Time since the last keyboard or mouse input, if the OS reports it.
    fn idle(&self) -> Option<Duration>;
    /// Sleep, wake, lock and unlock notifications received since the last
    /// call, oldest first.
    fn drain_events(&mut self) -> Vec<SystemEvent>;
    /// The app in front now, or `None` if this OS adapter cannot tell.
    fn front_app(&self) -> Option<FrontApp>;
}

/// The engine events for one scheduler tick, in order: pushed OS
/// notifications, then the front app (checked against the meeting list
/// `apps`), then the idle time, then `Tick`.
pub fn tick_events<P: Platform + ?Sized>(platform: &mut P, apps: &[String]) -> Vec<Event> {
    let mut events: Vec<Event> = platform
        .drain_events()
        .into_iter()
        .map(Event::from)
        .collect();
    events.extend(platform.front_app().map(|front| Event::FrontApp {
        meeting: is_meeting_app(apps, &front.name, front.bundle_id.as_deref()),
        fullscreen: front.fullscreen,
    }));
    events.extend(platform.idle().map(Event::IdleFor));
    events.push(Event::Tick);
    events
}

/// Scripted platform for tests.
#[derive(Debug, Default)]
pub struct FakePlatform {
    idle: Option<Duration>,
    queued: VecDeque<SystemEvent>,
    front: Option<FrontApp>,
}

impl FakePlatform {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_idle(&mut self, idle: Option<Duration>) {
        self.idle = idle;
    }

    pub fn set_front(&mut self, front: Option<FrontApp>) {
        self.front = front;
    }

    pub fn push(&mut self, event: SystemEvent) {
        self.queued.push_back(event);
    }
}

impl Platform for FakePlatform {
    fn idle(&self) -> Option<Duration> {
        self.idle
    }

    fn drain_events(&mut self) -> Vec<SystemEvent> {
        self.queued.drain(..).collect()
    }

    fn front_app(&self) -> Option<FrontApp> {
        self.front.clone()
    }
}
