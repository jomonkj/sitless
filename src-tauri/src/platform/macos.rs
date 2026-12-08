//! macOS adapter. Idle time from IOKit `HIDIdleTime`; sleep and wake from
//! `NSWorkspace` notifications; lock and unlock from the
//! `com.apple.screenIsLocked` / `com.apple.screenIsUnlocked` distributed
//! notifications; the front app from `NSWorkspace`, and whether it fills a
//! screen from the window bounds in `CGWindowListCopyWindowInfo`. None of
//! these need a permission prompt: window titles (which need Screen
//! Recording) are never read, and the camera and microphone are not used.

use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::NSObjectProtocol;
use objc2_app_kit::{
    NSApplication, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWorkspace,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidWakeNotification,
    NSWorkspaceWillSleepNotification,
};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGGetActiveDisplayList,
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};
use objc2_io_kit::{
    IOObjectRelease, IORegistryEntryCreateCFProperty, IOServiceGetMatchingService,
    IOServiceMatching, kIOMainPortDefault,
};
use sitless_core::{FrontApp, Platform, SystemEvent};

const SCREEN_LOCKED: &str = "com.apple.screenIsLocked";
const SCREEN_UNLOCKED: &str = "com.apple.screenIsUnlocked";

/// The front app as last seen on the main thread.
#[derive(Clone, Debug, Default)]
struct Front {
    name: String,
    bundle_id: Option<String>,
    pid: i32,
}

pub struct MacPlatform {
    events: Receiver<SystemEvent>,
    front: Arc<Mutex<Front>>,
}

impl MacPlatform {
    /// Registers the observers. Must run on the main thread: with no
    /// operation queue, the blocks run on the posting (main) thread.
    pub fn start() -> Self {
        let (tx, events) = channel();
        let ws_center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: the notification names are AppKit's own statics.
        let (will_sleep, did_wake) = unsafe {
            (
                NSWorkspaceWillSleepNotification,
                NSWorkspaceDidWakeNotification,
            )
        };
        for (name, event) in [
            (will_sleep, SystemEvent::Sleep),
            (did_wake, SystemEvent::Wake),
        ] {
            let block = forward(tx.clone(), event);
            // SAFETY: the block is 'static and only sends on a channel.
            let observer = unsafe {
                ws_center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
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
        // NSWorkspace's front app is read on the main thread, when it
        // changes; the scheduler thread only reads the copy.
        let front = Arc::new(Mutex::new(read_front()));
        let block = {
            let front = Arc::clone(&front);
            RcBlock::new(move |_: NonNull<NSNotification>| {
                *front.lock().expect("front app lock") = read_front();
            })
        };
        // SAFETY: as above; the block only writes a mutex.
        let observer = unsafe {
            ws_center.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                None,
                &block,
            )
        };
        std::mem::forget(observer);
        Self { events, front }
    }
}

/// The front app now. Call on the main thread.
fn read_front() -> Front {
    match NSWorkspace::sharedWorkspace().frontmostApplication() {
        Some(app) => Front {
            name: app
                .localizedName()
                .map(|s| s.to_string())
                .unwrap_or_default(),
            bundle_id: app.bundleIdentifier().map(|s| s.to_string()),
            pid: app.processIdentifier(),
        },
        None => Front::default(),
    }
}

/// Does a normal-level, on-screen window of process `pid` cover a whole
/// display? Uses only window bounds, owner and layer, which macOS gives
/// without the Screen Recording permission.
fn has_full_screen_window(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    let displays = display_bounds();
    let Some(list) = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        kCGNullWindowID,
    ) else {
        return false;
    };
    // SAFETY: CGWindowListCopyWindowInfo returns an array of dictionaries
    // with CFString keys.
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> =
        unsafe { CFRetained::cast_unchecked(list) };
    // SAFETY: the keys are CoreGraphics' own statics.
    let (owner_key, layer_key, bounds_key) =
        unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
    list.iter().any(|window| {
        let number = |key: &CFString| {
            window
                .get(key)
                .and_then(|v| v.downcast::<CFNumber>().ok())
                .and_then(|n| n.as_i64())
        };
        if number(owner_key) != Some(i64::from(pid)) || number(layer_key) != Some(0) {
            return false;
        }
        let Some(bounds) = window
            .get(bounds_key)
            .and_then(|v| v.downcast::<CFDictionary>().ok())
        else {
            return false;
        };
        let mut rect = CGRect::default();
        // SAFETY: `bounds` is a CGRect dictionary and `rect` is valid.
        let ok = unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut rect) };
        ok && covers_a_display(rect, &displays)
    })
}

/// Bounds of every active display, in the same global coordinates as
/// window bounds.
fn display_bounds() -> Vec<CGRect> {
    let mut ids: [CGDirectDisplayID; 16] = [0; 16];
    let mut count = 0u32;
    // SAFETY: the buffer holds 16 ids and `count` is a valid out pointer.
    let err = unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
    if err.0 != 0 {
        return Vec::new();
    }
    ids[..count.min(16) as usize]
        .iter()
        .map(|&id| CGDisplayBounds(id))
        .collect()
}

/// A window fills a display when it covers all of it. A zoomed (maximised)
/// window stops below the menu bar, so it does not.
fn covers_a_display(window: CGRect, displays: &[CGRect]) -> bool {
    let w_right = window.origin.x + window.size.width;
    let w_bottom = window.origin.y + window.size.height;
    displays.iter().any(|d| {
        d.size.width > 0.0
            && d.size.height > 0.0
            && window.origin.x <= d.origin.x
            && window.origin.y <= d.origin.y
            && w_right >= d.origin.x + d.size.width
            && w_bottom >= d.origin.y + d.size.height
    })
}

fn forward(
    tx: Sender<SystemEvent>,
    event: SystemEvent,
) -> RcBlock<dyn Fn(NonNull<NSNotification>)> {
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

    fn front_app(&self) -> Option<FrontApp> {
        let front = self.front.lock().expect("front app lock").clone();
        Some(FrontApp {
            fullscreen: has_full_screen_window(front.pid),
            name: front.name,
            bundle_id: front.bundle_id,
        })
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

/// Bring `window` in front of other apps' windows and make Sitless the
/// active app, so the window gets the keyboard. A tray app (Accessory
/// policy) is not activated just by focusing its window.
pub fn bring_to_front(window: &tauri::WebviewWindow) {
    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let ptr = ptr as usize;
    let keep = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        // `activate` (macOS 14 and later) is the one current macOS honours.
        if app.respondsToSelector(objc2::sel!(activate)) {
            app.activate();
        } else {
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }
        // SAFETY: `ptr` is the NSWindow of `keep`, which is still open; we
        // are on the main thread.
        let ns: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        ns.makeKeyAndOrderFront(None);
        ns.orderFrontRegardless();
        drop(keep);
    });
}

/// Raise a pause window above the menu bar and the Dock (screen saver
/// level), show it on every Space and over full-screen apps, and stretch it
/// over its whole screen, menu bar included. The window closes when the
/// break ends, so nothing needs restoring.
pub fn cover_menu_bar_and_dock(window: &tauri::WebviewWindow) {
    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let ptr = ptr as usize;
    // Keeps the window alive until the closure has run.
    let keep = window.clone();
    let _ = window.run_on_main_thread(move || {
        // SAFETY: `ptr` is the NSWindow of `keep`, which is still open; we
        // are on the main thread.
        let ns: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        ns.setLevel(NSScreenSaverWindowLevel);
        ns.setCollectionBehavior(
            ns.collectionBehavior()
                | NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        if let Some(screen) = ns.screen() {
            ns.setFrame_display(screen.frame(), true);
        }
        drop(keep);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::{CGPoint, CGSize};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
    }

    #[test]
    fn hid_idle_time_is_readable_without_permissions() {
        let idle = hid_idle_time().expect("IOKit HIDIdleTime");
        // Any machine has seen input within 30 days.
        assert!(idle < Duration::from_secs(30 * 86_400), "{idle:?}");
    }

    #[test]
    fn a_window_the_size_of_a_display_fills_it() {
        let main = rect(0.0, 0.0, 1512.0, 982.0);
        let right = rect(1512.0, -200.0, 2560.0, 1440.0);
        let displays = [main, right];
        assert!(covers_a_display(main, &displays));
        assert!(covers_a_display(right, &displays));
    }

    #[test]
    fn a_zoomed_window_below_the_menu_bar_does_not_fill_the_display() {
        let displays = [rect(0.0, 0.0, 1512.0, 982.0)];
        assert!(!covers_a_display(rect(0.0, 33.0, 1512.0, 949.0), &displays));
        assert!(!covers_a_display(
            rect(100.0, 100.0, 800.0, 600.0),
            &displays
        ));
        assert!(!covers_a_display(
            rect(0.0, 0.0, 0.0, 0.0),
            &[rect(0.0, 0.0, 0.0, 0.0)]
        ));
    }

    #[test]
    fn the_front_app_is_readable_without_permissions() {
        let front = read_front();
        // Under `cargo test` there may be no front app; when there is one,
        // the full-screen check must not fail or prompt.
        let _ = has_full_screen_window(front.pid);
        assert!(!has_full_screen_window(0));
    }
}
