//! macOS adapter. Idle time from IOKit `HIDIdleTime`; sleep and wake from
//! `NSWorkspace` notifications; lock and unlock from the
//! `com.apple.screenIsLocked` / `com.apple.screenIsUnlocked` distributed
//! notifications. None of these need a permission prompt.

use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use block2::RcBlock;
use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification};
use objc2_core_foundation::{CFNumber, CFRetained, CFString};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};
use objc2_io_kit::{
    IOObjectRelease, IORegistryEntryCreateCFProperty, IOServiceGetMatchingService,
    IOServiceMatching, kIOMainPortDefault,
};
use sitless_core::{Platform, SystemEvent};

const SCREEN_LOCKED: &str = "com.apple.screenIsLocked";
const SCREEN_UNLOCKED: &str = "com.apple.screenIsUnlocked";

pub struct MacPlatform {
    events: Receiver<SystemEvent>,
}

impl MacPlatform {
    /// Registers the observers. Must run on the main thread: with no
    /// operation queue, the blocks run on the posting (main) thread.
    pub fn start() -> Self {
        let (tx, events) = channel();
        let ws_center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: the notification names are AppKit's own statics.
        let (will_sleep, did_wake) =
            unsafe { (NSWorkspaceWillSleepNotification, NSWorkspaceDidWakeNotification) };
        for (name, event) in [(will_sleep, SystemEvent::Sleep), (did_wake, SystemEvent::Wake)] {
            let block = forward(tx.clone(), event);
            // SAFETY: the block is 'static and only sends on a channel.
            let observer = unsafe {
                ws_center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    None,
                    None,
                    &block,
                )
            };
            // Observers live as long as the process; they are not Send, so
            // they cannot sit in Tauri state.
            std::mem::forget(observer);
        }
        let dist_center = NSDistributedNotificationCenter::defaultCenter();
        for (name, event) in [
            (SCREEN_LOCKED, SystemEvent::Lock),
            (SCREEN_UNLOCKED, SystemEvent::Unlock),
        ] {
            let block = forward(tx.clone(), event);
            let name = NSString::from_str(name);
            // SAFETY: as above.
            let observer = unsafe {
                dist_center.addObserverForName_object_queue_usingBlock(
                    Some(&name),
                    None,
                    None,
                    &block,
                )
            };
            std::mem::forget(observer);
        }
        Self { events }
    }
}

fn forward(tx: Sender<SystemEvent>, event: SystemEvent) -> RcBlock<dyn Fn(NonNull<NSNotification>)> {
    RcBlock::new(move |_: NonNull<NSNotification>| {
        // The receiver only goes away when the app quits.
        let _ = tx.send(event);
    })
}

impl Platform for MacPlatform {
    fn idle(&self) -> Option<Duration> {
        hid_idle_time()
    }

    fn drain_events(&mut self) -> Vec<SystemEvent> {
        self.events.try_iter().collect()
    }
}

/// IOKit `HIDIdleTime`: nanoseconds since the last keyboard, mouse or
/// trackpad input.
fn hid_idle_time() -> Option<Duration> {
    // SAFETY: plain IOKit registry calls; the service handle is released
    // before returning and the matching dictionary is consumed by
    // IOServiceGetMatchingService.
    unsafe {
        let matching = IOServiceMatching(c"IOHIDSystem".as_ptr())?;
        let service = IOServiceGetMatchingService(
            kIOMainPortDefault,
            Some(CFRetained::cast_unchecked(matching)),
        );
        if service == 0 {
            return None;
        }
        let key = CFString::from_static_str("HIDIdleTime");
        let value = IORegistryEntryCreateCFProperty(service, Some(&key), None, 0);
        IOObjectRelease(service);
        let nanos = value?.downcast::<CFNumber>().ok()?.as_i64()?;
        u64::try_from(nanos).ok().map(Duration::from_nanos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_idle_time_is_readable_without_permissions() {
        let idle = hid_idle_time().expect("IOKit HIDIdleTime");
        // Any machine has seen input within 30 days.
        assert!(idle < Duration::from_secs(30 * 86_400), "{idle:?}");
    }
}
