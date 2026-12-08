//! Operating system adapters for the engine's `Platform` trait.
//! macOS is real; Windows and Linux report nothing until their ticket
//! (no front app either, so breaks are never held there yet).

use sitless_core::Platform;

#[cfg(target_os = "macos")]
mod macos;

/// Adapter used on systems without one yet: no idle time, no events.
#[cfg(not(target_os = "macos"))]
struct Unsupported;

#[cfg(not(target_os = "macos"))]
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
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(Unsupported)
    }
}
