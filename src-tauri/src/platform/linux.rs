//! Linux adapter, best effort. What works depends on the desktop:
//!
//! - **Sleep and wake**: logind's `PrepareForSleep` signal (system D-Bus).
//! - **Lock and unlock**: the logind session's `LockedHint` property,
//!   which GNOME, KDE and most lockers set.
//! - **Idle time**: on X11, the XScreenSaver extension. On Wayland,
//!   `ext-idle-notify-v1` (KDE, wlroots compositors, COSMIC), else GNOME
//!   Mutter's `IdleMonitor` on the session D-Bus.
//! - **Front app and full screen**: on X11 only, from `_NET_ACTIVE_WINDOW`,
//!   its `WM_CLASS` and `_NET_WM_STATE_FULLSCREEN`. Wayland gives apps no
//!   way to see other apps' windows, so there breaks are never held for
//!   meetings or full-screen apps.
//!
//! The rules (which session, `WM_CLASS` parsing, signal mapping, the idle
//! clock) are plain functions so they are tested on any OS; the system
//! calls are in `imp`, compiled only on Linux.

use std::time::{Duration, Instant};

use sitless_core::SystemEvent;

/// The kind of graphical session Sitless runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Session {
    X11,
    Wayland,
}

/// The session from `XDG_SESSION_TYPE`, `WAYLAND_DISPLAY` and `DISPLAY`.
/// A Wayland session also has `DISPLAY` (for XWayland), but X11 calls
/// there only see X apps, so Wayland wins.
fn session_kind(
    session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
) -> Option<Session> {
    let set = |v: Option<&str>| v.is_some_and(|v| !v.trim().is_empty());
    match session_type.map(str::trim) {
        Some(t) if t.eq_ignore_ascii_case("wayland") => Some(Session::Wayland),
        Some(t) if t.eq_ignore_ascii_case("x11") => Some(Session::X11),
        _ if set(wayland_display) => Some(Session::Wayland),
        _ if set(display) => Some(Session::X11),
        _ => None,
    }
}

/// `WM_CLASS` holds two NUL-terminated strings: the instance, then the
/// class. Returns `(class, instance)`; the class is the app's name
/// (`Slack`), the instance often a more exact id (a Chrome app's
/// `crx_<id>`).
fn parse_wm_class(bytes: &[u8]) -> Option<(String, String)> {
    let mut parts = bytes
        .split(|&b| b == 0)
        .map(|s| String::from_utf8_lossy(s).into_owned());
    let instance = parts.next().unwrap_or_default();
    let class = parts.next().unwrap_or_default();
    match (class.is_empty(), instance.is_empty()) {
        (true, true) => None,
        (true, false) => Some((instance.clone(), instance)),
        _ => Some((class, instance)),
    }
}

/// logind's `PrepareForSleep(start)`: true before sleep, false after wake.
fn sleep_event(start: bool) -> SystemEvent {
    if start {
        SystemEvent::Sleep
    } else {
        SystemEvent::Wake
    }
}

/// The lock event when `LockedHint` becomes `locked`, given the last value
/// seen. Repeats (property streams resend the current value) give none.
fn lock_change(last: &mut Option<bool>, locked: bool) -> Option<SystemEvent> {
    let changed = *last != Some(locked);
    let first = last.is_none();
    *last = Some(locked);
    match (changed, first) {
        // The first value only sets the baseline, unless it says locked.
        (true, true) if !locked => None,
        (true, _) if locked => Some(SystemEvent::Lock),
        (true, _) => Some(SystemEvent::Unlock),
        (false, _) => None,
    }
}

/// Idle time kept from pushed updates: `ext-idle-notify` says when input
/// stopped and started again, and Mutter is polled for a count.
#[derive(Clone, Copy, Debug, Default)]
struct IdleClock {
    /// False until the first update: the idle time is unknown.
    known: bool,
    /// When the last input was, if the user is idle now.
    since: Option<Instant>,
}

impl IdleClock {
    /// No input since `after` before `now`.
    fn idled(&mut self, now: Instant, after: Duration) {
        self.known = true;
        self.since = Some(now.checked_sub(after).unwrap_or(now));
    }

    /// Input again.
    fn resumed(&mut self) {
        self.known = true;
        self.since = None;
    }

    /// A polled idle time `idle`, read at `now`.
    fn sampled(&mut self, now: Instant, idle: Duration) {
        self.idled(now, idle);
    }

    fn idle(&self, now: Instant) -> Option<Duration> {
        self.known.then(|| {
            self.since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
        })
    }
}

#[cfg(target_os = "linux")]
pub use imp::LinuxPlatform;

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use futures_util::StreamExt;
    use sitless_core::{FrontApp, Platform, SystemEvent};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::screensaver::ConnectionExt as _;
    use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, Window};
    use x11rb::rust_connection::RustConnection;

    use super::{IdleClock, Session, lock_change, parse_wm_class, session_kind, sleep_event};

    /// How long without input before `ext-idle-notify` reports idle. Short
    /// idle times read as zero, which the engine does not mind.
    const IDLE_NOTIFY_AFTER: Duration = Duration::from_secs(5);
    /// How often Mutter is asked for the idle time.
    const MUTTER_POLL: Duration = Duration::from_secs(1);

    #[zbus::proxy(
        interface = "org.freedesktop.login1.Manager",
        default_service = "org.freedesktop.login1",
        default_path = "/org/freedesktop/login1"
    )]
    trait Login1Manager {
        #[zbus(signal)]
        fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
        fn get_session_by_pid(&self, pid: u32) -> zbus::Result<zbus::OwnedObjectPath>;
        fn get_session(&self, id: &str) -> zbus::Result<zbus::OwnedObjectPath>;
    }

    #[zbus::proxy(
        interface = "org.freedesktop.login1.Session",
        default_service = "org.freedesktop.login1"
    )]
    trait Login1Session {
        #[zbus(property)]
        fn locked_hint(&self) -> zbus::Result<bool>;
    }

    #[zbus::proxy(
        interface = "org.gnome.Mutter.IdleMonitor",
        default_service = "org.gnome.Mutter.IdleMonitor",
        default_path = "/org/gnome/Mutter/IdleMonitor/Core"
    )]
    trait IdleMonitor {
        fn get_idletime(&self) -> zbus::Result<u64>;
    }

    /// Where the idle time comes from.
    enum Idle {
        X11,
        Clock(Arc<Mutex<IdleClock>>),
        Unknown,
    }

    pub struct LinuxPlatform {
        events: Receiver<SystemEvent>,
        idle: Idle,
        x11: Option<X11>,
    }

    impl LinuxPlatform {
        /// Connects to the display and D-Bus. Any thread may call this.
        pub fn start() -> Self {
            let (tx, events) = channel();
            let env = |name| std::env::var(name).ok();
            let session = session_kind(
                env("XDG_SESSION_TYPE").as_deref(),
                env("WAYLAND_DISPLAY").as_deref(),
                env("DISPLAY").as_deref(),
            );
            let x11 = match session {
                Some(Session::X11) => X11::connect()
                    .inspect_err(|e| eprintln!("sitless: no X11 idle or front app: {e}"))
                    .ok(),
                _ => None,
            };
            let mut mutter = None;
            let idle = match session {
                Some(Session::X11) if x11.is_some() => Idle::X11,
                Some(Session::Wayland) => {
                    let clock = Arc::new(Mutex::new(IdleClock::default()));
                    match wayland::watch(Arc::clone(&clock)) {
                        Ok(()) => {}
                        Err(e) => {
                            eprintln!("sitless: no ext-idle-notify ({e}); trying GNOME Mutter");
                            mutter = Some(Arc::clone(&clock));
                        }
                    }
                    Idle::Clock(clock)
                }
                _ => Idle::Unknown,
            };
            let spawned = std::thread::Builder::new()
                .name("sitless-dbus".into())
                .spawn(move || dbus_thread(tx, mutter));
            if let Err(e) = spawned {
                eprintln!("sitless: no sleep or lock events: {e}");
            }
            Self { events, idle, x11 }
        }
    }

    impl Platform for LinuxPlatform {
        fn idle(&self) -> Option<Duration> {
            match &self.idle {
                Idle::X11 => self.x11.as_ref()?.idle(),
                Idle::Clock(clock) => clock.lock().expect("idle lock").idle(Instant::now()),
                Idle::Unknown => None,
            }
        }

        fn drain_events(&mut self) -> Vec<SystemEvent> {
            self.events.try_iter().collect()
        }

        fn front_app(&self) -> Option<FrontApp> {
            self.x11.as_ref()?.front_app()
        }
    }

    /// One X11 connection, for idle time and the active window.
    struct X11 {
        conn: RustConnection,
        root: Window,
        active_window: Atom,
        wm_state: Atom,
        wm_state_fullscreen: Atom,
    }

    impl X11 {
        fn connect() -> Result<Self, Box<dyn std::error::Error>> {
            let (conn, screen) = x11rb::connect(None)?;
            let root = conn.setup().roots[screen].root;
            let atom = |name: &str| -> Result<Atom, Box<dyn std::error::Error>> {
                Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
            };
            Ok(Self {
                active_window: atom("_NET_ACTIVE_WINDOW")?,
                wm_state: atom("_NET_WM_STATE")?,
                wm_state_fullscreen: atom("_NET_WM_STATE_FULLSCREEN")?,
                conn,
                root,
            })
        }

        fn idle(&self) -> Option<Duration> {
            let info = self
                .conn
                .screensaver_query_info(self.root)
                .ok()?
                .reply()
                .ok()?;
            Some(Duration::from_millis(u64::from(info.ms_since_user_input)))
        }

        fn front_app(&self) -> Option<FrontApp> {
            let active = self
                .conn
                .get_property(false, self.root, self.active_window, AtomEnum::WINDOW, 0, 1)
                .ok()?
                .reply()
                .ok()?
                .value32()?
                .next()
                .unwrap_or(0);
            if active == 0 {
                return Some(FrontApp::default());
            }
            let class = self
                .conn
                .get_property(false, active, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
                .ok()?
                .reply()
                .ok()?;
            let (name, instance) = parse_wm_class(&class.value).unwrap_or_default();
            let fullscreen = self
                .conn
                .get_property(false, active, self.wm_state, AtomEnum::ATOM, 0, 64)
                .ok()
                .and_then(|c| c.reply().ok())
                .and_then(|r| {
                    r.value32()
                        .map(|mut atoms| atoms.any(|a| a == self.wm_state_fullscreen))
                })
                .unwrap_or(false);
            Some(FrontApp {
                name,
                bundle_id: (!instance.is_empty()).then_some(instance),
                fullscreen,
            })
        }
    }

    mod wayland {
        use std::sync::{Arc, Mutex};
        use std::time::Instant;

        use wayland_client::globals::{GlobalListContents, registry_queue_init};
        use wayland_client::protocol::{wl_registry, wl_seat};
        use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
        use wayland_protocols::ext::idle_notify::v1::client::{
            ext_idle_notification_v1::{self, ExtIdleNotificationV1},
            ext_idle_notifier_v1::ExtIdleNotifierV1,
        };

        use super::{IDLE_NOTIFY_AFTER, IdleClock};

        struct State {
            clock: Arc<Mutex<IdleClock>>,
        }

        /// Asks the compositor to say when input stops and starts, and
        /// follows its answers on a thread. Fails when the compositor has
        /// no `ext-idle-notify-v1` (GNOME).
        pub fn watch(clock: Arc<Mutex<IdleClock>>) -> Result<(), Box<dyn std::error::Error>> {
            let conn = Connection::connect_to_env()?;
            let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
            let qh = queue.handle();
            let notifier: ExtIdleNotifierV1 = globals.bind(&qh, 1..=2, ())?;
            let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ())?;
            let timeout = IDLE_NOTIFY_AFTER.as_millis() as u32;
            // Version 2 counts only input and ignores idle inhibitors (a
            // video playing), which is what "away from the desk" means.
            let notification = if notifier.version() >= 2 {
                notifier.get_input_idle_notification(timeout, &seat, &qh, ())
            } else {
                notifier.get_idle_notification(timeout, &seat, &qh, ())
            };
            clock.lock().expect("idle lock").resumed();
            let mut state = State { clock };
            std::thread::Builder::new()
                .name("sitless-wayland-idle".into())
                .spawn(move || {
                    // Keep the objects alive as long as the loop runs.
                    let _objects = (conn, notifier, seat, notification);
                    loop {
                        if let Err(e) = queue.blocking_dispatch(&mut state) {
                            eprintln!("sitless: Wayland idle notifications stopped: {e}");
                            state.clock.lock().expect("idle lock").known = false;
                            return;
                        }
                    }
                })?;
            Ok(())
        }

        impl Dispatch<ExtIdleNotificationV1, ()> for State {
            fn event(
                state: &mut Self,
                _: &ExtIdleNotificationV1,
                event: ext_idle_notification_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                let mut clock = state.clock.lock().expect("idle lock");
                match event {
                    ext_idle_notification_v1::Event::Idled => {
                        clock.idled(Instant::now(), IDLE_NOTIFY_AFTER)
                    }
                    ext_idle_notification_v1::Event::Resumed => clock.resumed(),
                    _ => {}
                }
            }
        }

        impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
            fn event(
                _: &mut Self,
                _: &wl_registry::WlRegistry,
                _: wl_registry::Event,
                _: &GlobalListContents,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for State {
            fn event(
                _: &mut Self,
                _: &wl_seat::WlSeat,
                _: wl_seat::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<ExtIdleNotifierV1, ()> for State {
            fn event(
                _: &mut Self,
                _: &ExtIdleNotifierV1,
                _: <ExtIdleNotifierV1 as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    }

    /// Runs the D-Bus watchers on their own small runtime, so they do not
    /// depend on when Tauri starts its own.
    fn dbus_thread(tx: Sender<SystemEvent>, mutter: Option<Arc<Mutex<IdleClock>>>) {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("sitless: no sleep or lock events: {e}");
                return;
            }
        };
        runtime.block_on(async move {
            let logind = async {
                if let Err(e) = watch_logind(tx).await {
                    eprintln!("sitless: no sleep or lock events from logind: {e}");
                }
            };
            let idle = async {
                if let Some(clock) = mutter
                    && let Err(e) = poll_mutter(clock).await
                {
                    eprintln!("sitless: no idle time from GNOME Mutter: {e}");
                }
            };
            tokio::join!(logind, idle);
        });
    }

    async fn watch_logind(tx: Sender<SystemEvent>) -> zbus::Result<()> {
        let system = zbus::Connection::system().await?;
        let manager = Login1ManagerProxy::new(&system).await?;
        let mut sleep = manager.receive_prepare_for_sleep().await?;
        // Our own session; "auto" is the caller's session when the app was
        // started outside one (e.g. by a user service).
        let path = match manager.get_session_by_pid(std::process::id()).await {
            Ok(path) => path,
            Err(_) => manager.get_session("auto").await?,
        };
        let session = Login1SessionProxy::builder(&system)
            .path(path)
            .build()
            .await?;
        let mut last_locked = None;
        if let Ok(locked) = session.locked_hint().await {
            lock_change(&mut last_locked, locked);
        }
        let mut locked = session.receive_locked_hint_changed().await;
        loop {
            let event = tokio::select! {
                Some(signal) = sleep.next() => Some(sleep_event(signal.args()?.start)),
                Some(change) = locked.next() => {
                    change.get().await.ok().and_then(|l| lock_change(&mut last_locked, l))
                }
                else => return Ok(()),
            };
            if let Some(event) = event
                && tx.send(event).is_err()
            {
                // The app is quitting.
                return Ok(());
            }
        }
    }

    async fn poll_mutter(clock: Arc<Mutex<IdleClock>>) -> zbus::Result<()> {
        let session = zbus::Connection::session().await?;
        let monitor = IdleMonitorProxy::new(&session).await?;
        let mut interval = tokio::time::interval(MUTTER_POLL);
        loop {
            interval.tick().await;
            let ms = monitor.get_idletime().await?;
            clock
                .lock()
                .expect("idle lock")
                .sampled(Instant::now(), Duration::from_millis(ms));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_type_decides_x11_or_wayland() {
        assert_eq!(
            session_kind(Some("wayland"), Some("wayland-0"), Some(":0")),
            Some(Session::Wayland)
        );
        assert_eq!(
            session_kind(Some("x11"), None, Some(":0")),
            Some(Session::X11)
        );
        // No XDG_SESSION_TYPE (started from a plain shell): the sockets.
        assert_eq!(
            session_kind(None, Some("wayland-0"), Some(":0")),
            Some(Session::Wayland)
        );
        assert_eq!(
            session_kind(Some("tty"), None, Some(":1")),
            Some(Session::X11)
        );
        assert_eq!(
            session_kind(None, Some(""), Some(":99")),
            Some(Session::X11)
        );
        assert_eq!(session_kind(Some("tty"), None, None), None);
    }

    #[test]
    fn wm_class_gives_the_class_as_name_and_the_instance_as_id() {
        assert_eq!(
            parse_wm_class(b"slack\0Slack\0"),
            Some(("Slack".into(), "slack".into()))
        );
        assert_eq!(
            parse_wm_class(b"crx_kjgfgldnnfoeklkmfkjfagphfepbbdan\0Google-chrome\0"),
            Some((
                "Google-chrome".into(),
                "crx_kjgfgldnnfoeklkmfkjfagphfepbbdan".into()
            ))
        );
        // Some apps set only one string, or forget the last NUL.
        assert_eq!(
            parse_wm_class(b"zoom\0"),
            Some(("zoom".into(), "zoom".into()))
        );
        assert_eq!(
            parse_wm_class(b"zoom\0Zoom"),
            Some(("Zoom".into(), "zoom".into()))
        );
        assert_eq!(parse_wm_class(b""), None);
        assert_eq!(parse_wm_class(b"\0\0"), None);
    }

    #[test]
    fn prepare_for_sleep_maps_to_sleep_then_wake() {
        assert_eq!(sleep_event(true), SystemEvent::Sleep);
        assert_eq!(sleep_event(false), SystemEvent::Wake);
    }

    #[test]
    fn locked_hint_changes_give_one_lock_and_one_unlock() {
        let mut last = None;
        // The starting value unlocked is no event; repeats are none.
        assert_eq!(lock_change(&mut last, false), None);
        assert_eq!(lock_change(&mut last, false), None);
        assert_eq!(lock_change(&mut last, true), Some(SystemEvent::Lock));
        assert_eq!(lock_change(&mut last, true), None);
        assert_eq!(lock_change(&mut last, false), Some(SystemEvent::Unlock));
    }

    #[test]
    fn starting_while_locked_is_a_lock() {
        let mut last = None;
        assert_eq!(lock_change(&mut last, true), Some(SystemEvent::Lock));
        assert_eq!(lock_change(&mut last, false), Some(SystemEvent::Unlock));
    }

    #[test]
    fn the_idle_clock_is_unknown_until_told() {
        let clock = IdleClock::default();
        assert_eq!(clock.idle(Instant::now()), None);
    }

    #[test]
    fn the_idle_clock_counts_from_the_last_input() {
        let t0 = Instant::now();
        let mut clock = IdleClock::default();
        clock.resumed();
        assert_eq!(clock.idle(t0), Some(Duration::ZERO));
        // Idled after 5 s without input, read 60 s later.
        clock.idled(t0, Duration::from_secs(5));
        assert_eq!(
            clock.idle(t0 + Duration::from_secs(60)),
            Some(Duration::from_secs(65))
        );
        clock.resumed();
        assert_eq!(
            clock.idle(t0 + Duration::from_secs(61)),
            Some(Duration::ZERO)
        );
    }

    #[test]
    fn a_polled_idle_time_keeps_counting_between_polls() {
        let t0 = Instant::now();
        let mut clock = IdleClock::default();
        clock.sampled(t0, Duration::from_secs(120));
        assert_eq!(
            clock.idle(t0 + Duration::from_millis(900)),
            Some(Duration::from_millis(120_900))
        );
        clock.sampled(t0 + Duration::from_secs(1), Duration::ZERO);
        assert_eq!(
            clock.idle(t0 + Duration::from_secs(1)),
            Some(Duration::ZERO)
        );
    }
}
