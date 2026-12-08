//! Windows adapter. Idle time from `GetLastInputInfo`; sleep and wake from
//! `WM_POWERBROADCAST`; lock and unlock from `WM_WTSSESSION_CHANGE`; the
//! front app from the foreground window's program file; full screen when
//! that window covers its monitor or the shell reports a full-screen or
//! presentation state. None of these need a permission prompt.
//!
//! The rules (message values, tick wrap-around, program names, the
//! full-screen test) are plain functions so they are tested on any OS;
//! the Win32 calls are in `imp`, compiled only on Windows.

use std::time::Duration;

use sitless_core::SystemEvent;

/// `WM_POWERBROADCAST` wParam: the system is about to sleep.
const PBT_APMSUSPEND: usize = 0x4;
/// `WM_POWERBROADCAST` wParam: the system woke. Always sent on resume
/// (`PBT_APMRESUMESUSPEND` comes too, but only when a user woke it).
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
/// `WM_WTSSESSION_CHANGE` wParam values.
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;
/// `SHQueryUserNotificationState` results that mean a full-screen app.
const QUNS_BUSY: i32 = 2;
const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
const QUNS_PRESENTATION_MODE: i32 = 4;

/// The event for a `WM_POWERBROADCAST` wParam, if it is sleep or wake.
fn power_event(wparam: usize) -> Option<SystemEvent> {
    match wparam {
        PBT_APMSUSPEND => Some(SystemEvent::Sleep),
        PBT_APMRESUMEAUTOMATIC => Some(SystemEvent::Wake),
        _ => None,
    }
}

/// The event for a `WM_WTSSESSION_CHANGE` wParam, if it is lock or unlock.
fn session_event(wparam: usize) -> Option<SystemEvent> {
    match wparam {
        WTS_SESSION_LOCK => Some(SystemEvent::Lock),
        WTS_SESSION_UNLOCK => Some(SystemEvent::Unlock),
        _ => None,
    }
}

/// Time since the last input, from two `GetTickCount` readings in
/// milliseconds. The counter wraps every 49.7 days.
fn idle_since(now_ms: u32, last_input_ms: u32) -> Duration {
    Duration::from_millis(u64::from(now_ms.wrapping_sub(last_input_ms)))
}

/// The name the meeting list is matched against: the program's file name
/// without `.exe`, e.g. `Zoom` for `C:\...\Zoom\bin\Zoom.exe`.
fn program_name(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = match file.len().checked_sub(4) {
        Some(i) if file.is_char_boundary(i) && file[i..].eq_ignore_ascii_case(".exe") => &file[..i],
        _ => file,
    };
    stem.to_string()
}

/// A screen rectangle, as Win32 `RECT`: right and bottom are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// A window fills its monitor when it covers all of it. A maximised window
/// stops at the taskbar (the work area), so it does not.
fn covers(window: Rect, monitor: Rect) -> bool {
    monitor.right > monitor.left
        && monitor.bottom > monitor.top
        && window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

/// Window classes of the desktop and the taskbar. The desktop (`Progman`,
/// or a `WorkerW` behind the icons) covers its monitor and is in front
/// whenever the user clicks it, so it must never count as a full-screen app.
const DESKTOP_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// Is `class` (from `GetClassNameW`) the desktop or the taskbar?
fn is_desktop_class(class: &str) -> bool {
    DESKTOP_CLASSES.contains(&class)
}

/// Does `SHQueryUserNotificationState` say a full-screen app or a
/// presentation is running?
fn shell_says_full_screen(state: i32) -> bool {
    matches!(
        state,
        QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
    )
}

#[cfg(windows)]
pub use imp::WindowsPlatform;

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    use sitless_core::{FrontApp, Platform, SystemEvent};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClassNameW, GetDesktopWindow,
        GetForegroundWindow, GetMessageW, GetShellWindow, GetWindowRect, GetWindowThreadProcessId,
        KillTimer, MSG, RegisterClassW, SetTimer, TranslateMessage, WM_POWERBROADCAST, WM_TIMER,
        WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED,
    };

    use super::{
        Rect, covers, idle_since, is_desktop_class, power_event, program_name, session_event,
    };

    // The values the pure rules match on are the SDK's.
    const _: () = {
        use windows_sys::Win32::UI::Shell as shell;
        use windows_sys::Win32::UI::WindowsAndMessaging as wm;
        assert!(super::PBT_APMSUSPEND == wm::PBT_APMSUSPEND as usize);
        assert!(super::PBT_APMRESUMEAUTOMATIC == wm::PBT_APMRESUMEAUTOMATIC as usize);
        assert!(super::WTS_SESSION_LOCK == wm::WTS_SESSION_LOCK as usize);
        assert!(super::WTS_SESSION_UNLOCK == wm::WTS_SESSION_UNLOCK as usize);
        assert!(super::QUNS_BUSY == shell::QUNS_BUSY);
        assert!(super::QUNS_RUNNING_D3D_FULL_SCREEN == shell::QUNS_RUNNING_D3D_FULL_SCREEN);
        assert!(super::QUNS_PRESENTATION_MODE == shell::QUNS_PRESENTATION_MODE);
    };

    /// Timer that retries the lock notification registration.
    const RETRY_TIMER: usize = 1;
    const RETRY_MS: u32 = 5_000;

    thread_local! {
        /// Where the window procedure sends events; set on the event thread.
        static EVENTS: RefCell<Option<Sender<SystemEvent>>> = const { RefCell::new(None) };
    }

    pub struct WindowsPlatform {
        events: Receiver<SystemEvent>,
    }

    impl WindowsPlatform {
        /// Starts the event thread. Any thread may call this.
        pub fn start() -> Self {
            let (tx, events) = channel();
            let spawned = std::thread::Builder::new()
                .name("sitless-win-events".into())
                .spawn(move || event_thread(tx));
            if let Err(e) = spawned {
                eprintln!("sitless: no sleep or lock events: {e}");
            }
            Self { events }
        }
    }

    impl Platform for WindowsPlatform {
        fn idle(&self) -> Option<Duration> {
            let mut info = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            // SAFETY: `info` is a valid LASTINPUTINFO with cbSize set.
            if unsafe { GetLastInputInfo(&mut info) } == 0 {
                return None;
            }
            // SAFETY: no arguments.
            let now = unsafe { GetTickCount() };
            Some(idle_since(now, info.dwTime))
        }

        fn drain_events(&mut self) -> Vec<SystemEvent> {
            self.events.try_iter().collect()
        }

        fn front_app(&self) -> Option<FrontApp> {
            // SAFETY: no arguments.
            let hwnd = unsafe { GetForegroundWindow() };
            if hwnd.is_null() {
                return Some(FrontApp::default());
            }
            Some(FrontApp {
                name: window_program(hwnd)
                    .map(|p| program_name(&p))
                    .unwrap_or_default(),
                bundle_id: None,
                fullscreen: fills_monitor(hwnd) || shell_full_screen(),
            })
        }
    }

    /// The full path of the program that owns `hwnd`.
    fn window_program(hwnd: HWND) -> Option<String> {
        let mut pid = 0u32;
        // SAFETY: `hwnd` came from GetForegroundWindow; `pid` is valid.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == 0 {
            return None;
        }
        // SAFETY: plain call; the handle is closed below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` u16s; `process` is open.
        let ok = unsafe {
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
        };
        // SAFETY: `process` is open and not used again.
        unsafe { CloseHandle(process) };
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }

    /// Does `hwnd` cover its whole monitor? The desktop and shell windows
    /// always do, so they never count.
    fn fills_monitor(hwnd: HWND) -> bool {
        // SAFETY: no arguments.
        if hwnd == unsafe { GetShellWindow() } || hwnd == unsafe { GetDesktopWindow() } {
            return false;
        }
        if window_class(hwnd).is_some_and(|c| is_desktop_class(&c)) {
            return false;
        }
        // SAFETY: zeroed RECT and MONITORINFO are valid; cbSize is set.
        let mut window: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetWindowRect(hwnd, &mut window) } == 0 {
            return false;
        }
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return false;
        }
        covers(rect(window), rect(info.rcMonitor))
    }

    /// The window's class name, such as `Progman`.
    fn window_class(hwnd: HWND) -> Option<String> {
        let mut buf = [0u16; 256];
        // SAFETY: `buf` holds `buf.len()` u16s.
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }

    fn rect(r: RECT) -> Rect {
        Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }

    fn shell_full_screen() -> bool {
        let mut state = 0;
        // SAFETY: `state` is a valid out pointer.
        let ok = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
        ok && super::shell_says_full_screen(state)
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let event = match msg {
            WM_POWERBROADCAST => power_event(wparam),
            WM_WTSSESSION_CHANGE => session_event(wparam),
            WM_TIMER if wparam == RETRY_TIMER => {
                if register_session_notification(hwnd) {
                    // SAFETY: the timer was set on this window.
                    unsafe { KillTimer(hwnd, RETRY_TIMER) };
                }
                return 0;
            }
            // SAFETY: default handling for every other message.
            _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        };
        if let Some(event) = event {
            EVENTS.with_borrow(|tx| {
                if let Some(tx) = tx {
                    // The receiver only goes away when the app quits.
                    let _ = tx.send(event);
                }
            });
        }
        // TRUE for WM_POWERBROADCAST; ignored for WM_WTSSESSION_CHANGE.
        1
    }

    fn register_session_notification(hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is this thread's live window.
        unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0 }
    }

    /// A hidden top-level window and its message loop. Not a message-only
    /// window (`HWND_MESSAGE`): those miss broadcasts like
    /// `WM_POWERBROADCAST`.
    fn event_thread(tx: Sender<SystemEvent>) {
        EVENTS.set(Some(tx));
        let class: Vec<u16> = "SitlessEvents\0".encode_utf16().collect();
        // SAFETY: Win32 window setup on this thread; `class` outlives the
        // window because this function never returns while it is used.
        unsafe {
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&wc) == 0 {
                eprintln!("sitless: no sleep or lock events: RegisterClassW failed");
                return;
            }
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                eprintln!("sitless: no sleep or lock events: CreateWindowExW failed");
                return;
            }
            // At login this can run before Remote Desktop Services is up;
            // keep trying until it is.
            if !register_session_notification(hwnd) {
                SetTimer(hwnd, RETRY_TIMER, RETRY_MS, None);
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_broadcasts_map_to_sleep_and_wake() {
        assert_eq!(power_event(0x4), Some(SystemEvent::Sleep));
        assert_eq!(power_event(0x12), Some(SystemEvent::Wake));
        // PBT_APMRESUMESUSPEND follows PBT_APMRESUMEAUTOMATIC on a user
        // wake; one Wake is enough. PBT_POWERSETTINGCHANGE is not a wake.
        assert_eq!(power_event(0x7), None);
        assert_eq!(power_event(0x8013), None);
    }

    #[test]
    fn session_changes_map_to_lock_and_unlock() {
        assert_eq!(session_event(0x7), Some(SystemEvent::Lock));
        assert_eq!(session_event(0x8), Some(SystemEvent::Unlock));
        // Logon, logoff, remote connect: not lock changes.
        assert_eq!(session_event(0x5), None);
        assert_eq!(session_event(0x1), None);
    }

    #[test]
    fn idle_time_survives_the_tick_counter_wrapping() {
        assert_eq!(idle_since(10_000, 4_000), Duration::from_secs(6));
        assert_eq!(idle_since(1_000, u32::MAX - 999), Duration::from_secs(2));
        assert_eq!(idle_since(5, 5), Duration::ZERO);
    }

    #[test]
    fn the_program_name_is_the_file_name_without_exe() {
        assert_eq!(
            program_name(r"C:\Users\me\AppData\Roaming\Zoom\bin\Zoom.exe"),
            "Zoom"
        );
        assert_eq!(
            program_name(r"C:\Program Files\WindowsApps\MSTeams_1.0\ms-teams.exe"),
            "ms-teams"
        );
        assert_eq!(program_name(r"C:\Tools\slack.EXE"), "slack");
        assert_eq!(program_name("notepad"), "notepad");
        assert_eq!(program_name(""), "");
    }

    #[test]
    fn a_window_covering_its_monitor_is_full_screen() {
        let monitor = Rect {
            left: 1920,
            top: 0,
            right: 4480,
            bottom: 1440,
        };
        assert!(covers(monitor, monitor));
        // Borderless games often overhang by a few pixels.
        let bigger = Rect {
            left: 1912,
            top: -8,
            right: 4488,
            bottom: 1448,
        };
        assert!(covers(bigger, monitor));
    }

    #[test]
    fn a_maximised_or_small_window_is_not_full_screen() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // Maximised: stops at the taskbar.
        let maximised = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        assert!(!covers(maximised, monitor));
        let small = Rect {
            left: 100,
            top: 100,
            right: 900,
            bottom: 700,
        };
        assert!(!covers(small, monitor));
        let empty = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        assert!(!covers(empty, empty));
    }

    #[test]
    fn the_desktop_and_taskbar_never_count_as_full_screen() {
        // Clicking the desktop puts Progman or WorkerW in front; both
        // cover the monitor.
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ] {
            assert!(is_desktop_class(class), "{class}");
        }
        for class in [
            "Chrome_WidgetWin_1",
            "MozillaWindowClass",
            "ApplicationFrameWindow",
            "",
        ] {
            assert!(!is_desktop_class(class), "{class}");
        }
    }

    #[test]
    fn the_shell_reports_full_screen_and_presentations() {
        for state in [2, 3, 4] {
            assert!(shell_says_full_screen(state), "{state}");
        }
        // Not present, accepts notifications, quiet time, Windows Store app.
        for state in [1, 5, 6, 7] {
            assert!(!shell_says_full_screen(state), "{state}");
        }
    }
}
