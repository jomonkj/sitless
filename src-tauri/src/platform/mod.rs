//! Operating system adapters for the engine's `Platform` trait: macOS,
//! Windows and Linux (best effort). The Windows and Linux rules are also
//! built for tests on every OS.

use sitless_core::Platform;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, test))]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::{bring_to_front, cover_menu_bar_and_dock};

/// Adapter for any other OS: no idle time, no events, no front app.
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
struct Unsupported;

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
impl Platform for Unsupported {
    fn idle(&self) -> Option<std::time::Duration> {
        None
    }

    fn drain_events(&mut self) -> Vec<sitless_core::SystemEvent> {
        Vec::new()
    }

    fn front_app(&self) -> Option<sitless_core::FrontApp> {
        None
    }
}

/// The adapter for this OS. Call on the main thread (in Tauri `setup`):
/// the macOS observers run on the main run loop.
pub fn start() -> Box<dyn Platform + Send> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacPlatform::start())
    }
    #[cfg(windows)]
    {
        Box::new(windows::WindowsPlatform::start())
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxPlatform::start())
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        Box::new(Unsupported)
    }
}
