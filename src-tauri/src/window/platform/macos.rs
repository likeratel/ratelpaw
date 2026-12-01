//! macOS: the Accessibility API (`AXUIElement`) for the target window and
//! `NSScreen` for the displays.
//!
//! The target is the focused window (`AXFocusedWindow`) of an app, found by
//! process id, so it does not matter which app is in front by the time the
//! frame is applied. Every call to the app waits at most
//! `MESSAGING_TIMEOUT_SECONDS`. Without the Accessibility permission the
//! calls fail with `kAXErrorAPIDisabled`; callers check first.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_core_foundation::{CFBoolean, CFHash, CFRetained, CFString, CFType};
use objc2_foundation::NSRect;
use tauri::AppHandle;

use crate::{
    platform::{self as system, PreviousFocus},
    window::{
        cycle::{LastArrangement, Repeat},
        layout::{from_cocoa, Display, Rect},
        NativeWindow, WindowCommand, WindowError,
    },
};

type AXError = i32;
const AX_SUCCESS: AXError = 0;
/// `kAXErrorCannotComplete`: the app did not answer (busy or hung).
const AX_ERROR_CANNOT_COMPLETE: AXError = -25204;
/// `kAXErrorAPIDisabled`: ratelpaw lacks the Accessibility permission.
const AX_ERROR_API_DISABLED: AXError = -25211;
/// `kAXValueCGPointType` and `kAXValueCGSizeType`.
const AX_VALUE_CG_POINT: u32 = 1;
const AX_VALUE_CG_SIZE: u32 = 2;
/// How long one call to the target app may take before it counts as not
/// responding (the system default is 6 s).
const MESSAGING_TIMEOUT_SECONDS: f32 = 1.0;

const FOCUSED_WINDOW: &str = "AXFocusedWindow";
const POSITION: &str = "AXPosition";
const SIZE: &str = "AXSize";
const ROLE: &str = "AXRole";
const SUBROLE: &str = "AXSubrole";
const FULL_SCREEN: &str = "AXFullScreen";
const MINIMIZED: &str = "AXMinimized";
/// Set by assistive apps (and turned on by some apps, such as Chrome, for
/// VoiceOver). While it is on, apps animate frame changes and drop sizes
/// set during the animation, so it is turned off while arranging.
const ENHANCED_USER_INTERFACE: &str = "AXEnhancedUserInterface";
const WINDOW_ROLE: &str = "AXWindow";
/// May be centred or moved to another display (see `NativeWindow::is_dialog`).
const DIALOG_SUBROLE: &str = "AXDialog";
/// System alerts are never arranged.
const SYSTEM_DIALOG_SUBROLE: &str = "AXSystemDialog";
/// A failed restore of `AXEnhancedUserInterface` is tried once more after
/// this pause (the app may still be applying the frame).
const RESTORE_RETRY: std::time::Duration = std::time::Duration::from_millis(50);

#[repr(C)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
struct CGSize {
    width: f64,
    height: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut c_void;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *mut *mut c_void,
    ) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *const c_void,
    ) -> AXError;
    fn AXUIElementIsAttributeSettable(
        element: *const c_void,
        attribute: *const c_void,
        settable: *mut u8,
    ) -> AXError;
    fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> AXError;
    fn AXValueCreate(kind: u32, value: *const c_void) -> *mut c_void;
    fn AXValueGetType(value: *const c_void) -> u32;
    fn AXValueGetValue(value: *const c_void, kind: u32, out: *mut c_void) -> u8;
    fn AXUIElementGetTypeID() -> usize;
    fn AXValueGetTypeID() -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFGetTypeID(object: *const c_void) -> usize;
}

/// The app whose focused window is arranged: its process id and the
/// identity it had when it was recorded (when the panel opened, or when the
/// shortcut was pressed), so a later process reusing the id is not touched.
#[derive(Clone, Debug)]
pub struct Target {
    previous: PreviousFocus,
}

pub fn target_of(previous: PreviousFocus) -> Target {
    Target { previous }
}

/// The frontmost app, unless it is ratelpaw.
pub fn frontmost_target() -> Option<Target> {
    system::capture_focus().map(target_of)
}

fn raw(object: &CFType) -> *const c_void {
    (object as *const CFType).cast()
}

/// Takes ownership of an object returned by a Create or Copy function.
fn owned(pointer: *mut c_void) -> Option<CFRetained<CFType>> {
    // SAFETY: the pointer comes from a Create/Copy call, which returns a +1
    // reference that is released when the `CFRetained` drops.
    NonNull::new(pointer.cast::<CFType>()).map(|pointer| unsafe { CFRetained::from_raw(pointer) })
}

/// An accessibility element (an app or a window).
struct Element(CFRetained<CFType>);

impl Element {
    fn application(pid: i32) -> Option<Self> {
        // SAFETY: a plain constructor; the result is owned.
        let element = owned(unsafe { AXUIElementCreateApplication(pid) })?;
        let element = Self(element);
        element.limit_waiting();
        Some(element)
    }

    fn limit_waiting(&self) {
        // SAFETY: a valid element.
        let result =
            unsafe { AXUIElementSetMessagingTimeout(raw(&self.0), MESSAGING_TIMEOUT_SECONDS) };
        if result != AX_SUCCESS {
            log::warn!("The accessibility timeout could not be set ({result}).");
        }
    }

    /// An element attribute (`AXFocusedWindow`), checked to be one.
    fn copy_element(&self, attribute: &str) -> Result<Self, AXError> {
        let value = self.copy(attribute)?;
        // SAFETY: plain type queries on a valid object.
        let is_element = unsafe { CFGetTypeID(raw(&value)) == AXUIElementGetTypeID() };
        if is_element {
            Ok(Self(value))
        } else {
            Err(AX_ERROR_CANNOT_COMPLETE)
        }
    }

    fn copy(&self, attribute: &str) -> Result<CFRetained<CFType>, AXError> {
        let name = CFString::from_str(attribute);
        let mut value: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid element and attribute name; `value` receives a +1
        // reference on success.
        let result = unsafe { AXUIElementCopyAttributeValue(raw(&self.0), raw(&name), &mut value) };
        if result != AX_SUCCESS {
            return Err(result);
        }
        owned(value).ok_or(AX_ERROR_CANNOT_COMPLETE)
    }

    fn flag(&self, attribute: &str) -> bool {
        self.copy(attribute)
            .ok()
            .and_then(|value| value.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool))
            .unwrap_or(false)
    }

    fn text(&self, attribute: &str) -> Option<String> {
        let value = self.copy(attribute).ok()?;
        value.downcast_ref::<CFString>().map(ToString::to_string)
    }

    fn settable(&self, attribute: &str) -> bool {
        let name = CFString::from_str(attribute);
        let mut settable = 0u8;
        // SAFETY: valid element and attribute name; writes one byte.
        let result =
            unsafe { AXUIElementIsAttributeSettable(raw(&self.0), raw(&name), &mut settable) };
        result == AX_SUCCESS && settable != 0
    }

    fn set(&self, attribute: &str, value: &CFType) -> Result<(), AXError> {
        let name = CFString::from_str(attribute);
        // SAFETY: valid element, attribute name and value.
        let result = unsafe { AXUIElementSetAttributeValue(raw(&self.0), raw(&name), raw(value)) };
        if result == AX_SUCCESS {
            Ok(())
        } else {
            Err(result)
        }
    }

    fn value<T>(&self, attribute: &str, kind: u32, mut out: T) -> Result<T, AXError> {
        let value = self.copy(attribute)?;
        // SAFETY: the value is checked to be an AXValue of `kind` before it
        // is read into `out`, the C struct matching `kind`.
        let read = unsafe {
            CFGetTypeID(raw(&value)) == AXValueGetTypeID()
                && AXValueGetType(raw(&value)) == kind
                && AXValueGetValue(raw(&value), kind, (&mut out as *mut T).cast()) != 0
        };
        if read {
            Ok(out)
        } else {
            Err(AX_ERROR_CANNOT_COMPLETE)
        }
    }

    fn set_value<T>(&self, attribute: &str, kind: u32, value: &T) -> Result<(), AXError> {
        // SAFETY: `value` is the C struct matching `kind`; the result is owned.
        let value = owned(unsafe { AXValueCreate(kind, (value as *const T).cast()) })
            .ok_or(AX_ERROR_CANNOT_COMPLETE)?;
        self.set(attribute, &value)
    }
}

fn window_error(code: AXError) -> WindowError {
    match code {
        AX_ERROR_API_DISABLED => WindowError::NotPermitted,
        AX_ERROR_CANNOT_COMPLETE => WindowError::NotResponding,
        _ => {
            log::warn!("An accessibility call failed with {code}.");
            WindowError::Failed
        }
    }
}

/// Tells one window from another across arrangements (`cycle`): the app's
/// process id and the accessibility element's hash. `CFHash` agrees with
/// `CFEqual`, which compares accessibility elements by what they refer to,
/// so the same window found again hashes the same. Two windows of one app
/// whose hashes collide would also need the very same frame to be taken for
/// each other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowId {
    process: i32,
    element: usize,
}

/// The focused window of an app, checked to be one that can be arranged.
struct AxWindow {
    process: i32,
    app: Element,
    window: Element,
    resizable: bool,
    dialog: bool,
}

impl AxWindow {
    fn open(target: &Target) -> Result<Self, WindowError> {
        // The process must still be the app that was recorded.
        if !target.previous.is_same_app_running() {
            return Err(WindowError::NoWindow);
        }
        let app =
            Element::application(target.previous.process_id()).ok_or(WindowError::NoWindow)?;
        let window = match app.copy_element(FOCUSED_WINDOW) {
            Ok(window) => window,
            Err(AX_ERROR_API_DISABLED) => return Err(WindowError::NotPermitted),
            Err(AX_ERROR_CANNOT_COMPLETE) => return Err(WindowError::NotResponding),
            // No focused window (kAXErrorNoValue), or the app has no
            // windows at all.
            Err(_) => return Err(WindowError::NoWindow),
        };
        window.limit_waiting();
        if window.flag(FULL_SCREEN) {
            return Err(WindowError::FullScreen);
        }
        if window.flag(MINIMIZED) {
            return Err(WindowError::Minimized);
        }
        if window.text(ROLE).as_deref() != Some(WINDOW_ROLE) {
            return Err(WindowError::Dialog);
        }
        let subrole = window.text(SUBROLE);
        if subrole.as_deref() == Some(SYSTEM_DIALOG_SUBROLE) {
            return Err(WindowError::Dialog);
        }
        if !window.settable(POSITION) {
            return Err(WindowError::Unmovable);
        }
        let resizable = window.settable(SIZE);
        Ok(Self {
            process: target.previous.process_id(),
            app,
            window,
            resizable,
            dialog: subrole.as_deref() == Some(DIALOG_SUBROLE),
        })
    }
}

impl NativeWindow for AxWindow {
    type Id = WindowId;

    fn id(&self) -> WindowId {
        WindowId {
            process: self.process,
            element: CFHash(Some(&self.window.0)),
        }
    }

    fn frame(&self) -> Result<Rect, WindowError> {
        let origin = self
            .window
            .value(POSITION, AX_VALUE_CG_POINT, CGPoint { x: 0.0, y: 0.0 })
            .map_err(window_error)?;
        let size = self
            .window
            .value(
                SIZE,
                AX_VALUE_CG_SIZE,
                CGSize {
                    width: 0.0,
                    height: 0.0,
                },
            )
            .map_err(window_error)?;
        Ok(Rect::new(origin.x, origin.y, size.width, size.height))
    }

    fn resizable(&self) -> bool {
        self.resizable
    }

    fn is_dialog(&self) -> bool {
        self.dialog
    }

    fn set_position(&self, x: f64, y: f64) -> Result<(), WindowError> {
        self.window
            .set_value(POSITION, AX_VALUE_CG_POINT, &CGPoint { x, y })
            .map_err(window_error)
    }

    fn set_size(&self, width: f64, height: f64) -> Result<(), WindowError> {
        self.window
            .set_value(SIZE, AX_VALUE_CG_SIZE, &CGSize { width, height })
            .map_err(window_error)
    }
}

/// Turns `AXEnhancedUserInterface` off for the app while it lives, and back
/// on afterwards if it was on.
struct PlainInterface<'a> {
    app: &'a Element,
    was_enhanced: bool,
}

impl<'a> PlainInterface<'a> {
    fn new(app: &'a Element) -> Self {
        let was_enhanced = app.flag(ENHANCED_USER_INTERFACE);
        if was_enhanced {
            if let Err(code) = app.set(ENHANCED_USER_INTERFACE, CFBoolean::new(false)) {
                log::warn!("Enhanced user interface could not be turned off ({code}).");
            }
        }
        Self { app, was_enhanced }
    }
}

impl Drop for PlainInterface<'_> {
    fn drop(&mut self) {
        if !self.was_enhanced {
            return;
        }
        let on = CFBoolean::new(true);
        if self.app.set(ENHANCED_USER_INTERFACE, on).is_ok() {
            return;
        }
        std::thread::sleep(RESTORE_RETRY);
        if let Err(code) = self.app.set(ENHANCED_USER_INTERFACE, on) {
            log::warn!("Enhanced user interface could not be turned back on ({code}).");
        }
    }
}

pub fn check(
    target: Target,
    command: WindowCommand,
    displays: &[Display],
) -> Result<(), WindowError> {
    objc2::rc::autoreleasepool(|_| {
        let window = AxWindow::open(&target)?;
        crate::window::check(&window, command, displays)
    })
}

pub fn arrange(
    target: Target,
    command: WindowCommand,
    displays: &[Display],
    last: Option<&LastArrangement<WindowId>>,
    repeat: Repeat,
) -> Result<LastArrangement<WindowId>, WindowError> {
    objc2::rc::autoreleasepool(|_| {
        let window = AxWindow::open(&target)?;
        let _plain = PlainInterface::new(&window.app);
        crate::window::arrange(&window, command, displays, last, repeat)
    })
}

/// Bundle ids of the running apps.
pub fn running_bundle_ids() -> Vec<String> {
    objc2::rc::autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter_map(|application| application.bundleIdentifier())
            .map(|id| id.to_string())
            .collect()
    })
}

fn rect(rect: NSRect) -> Rect {
    Rect::new(
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    )
}

/// Every display, read on the main thread (AppKit requires it). The first
/// screen is the primary one, whose bottom-left corner is AppKit's origin.
fn read_screens() -> Vec<Display> {
    let Some(main_thread) = MainThreadMarker::new() else {
        log::error!("The displays were not read on the main thread.");
        return Vec::new();
    };
    objc2::rc::autoreleasepool(|_| {
        let screens = NSScreen::screens(main_thread);
        let Some(primary) = screens.iter().next() else {
            return Vec::new();
        };
        let primary_height = primary.frame().size.height;
        screens
            .iter()
            .map(|screen| Display {
                frame: from_cocoa(rect(screen.frame()), primary_height),
                visible: from_cocoa(rect(screen.visibleFrame()), primary_height),
                pixels_per_unit: screen.backingScaleFactor(),
            })
            .collect()
    })
}

pub async fn displays(app: &AppHandle) -> Result<Vec<Display>, WindowError> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        // The receiver only goes away if the command was abandoned.
        let _ = sender.send(read_screens());
    })
    .map_err(|error| {
        log::error!("Could not schedule reading the displays: {error}");
        WindowError::NoDisplay
    })?;
    let displays = receiver.await.map_err(|_| WindowError::NoDisplay)?;
    if displays.is_empty() {
        Err(WindowError::NoDisplay)
    } else {
        Ok(displays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads (never changes) the frame of the frontmost app's focused
    /// window. Needs the Accessibility permission for the test binary, so
    /// it is ignored by default: `cargo test -- --ignored reads_the_front`.
    #[test]
    #[ignore = "needs the Accessibility permission and a window in front"]
    fn reads_the_frontmost_window_without_moving_it() {
        let target = frontmost_target().expect("an app in front");
        let window = AxWindow::open(&target).expect("its focused window");
        let frame = window.frame().expect("its frame");
        assert!(frame.width > 0.0 && frame.height > 0.0, "{frame:?}");
    }

    #[test]
    fn a_missing_app_has_no_window() {
        // No process has id -1; the element exists but answers nothing.
        let result = AxWindow::open(&target_of(PreviousFocus::unknown(-1)));
        assert!(matches!(result, Err(WindowError::NoWindow)));
    }
}
