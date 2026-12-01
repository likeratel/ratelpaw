//! macOS: the Text Input Sources API (Carbon's HIToolbox).
//!
//! The API must be used on the main thread; every function here takes a
//! `MainThreadMarker` to prove it. Input sources are system-wide (unless
//! the user turned on "Automatically switch to a document's input
//! source"), so the panel changes the one in use for every app and puts it
//! back when it hides.
//!
//! Listed: enabled keyboard input sources (layouts and input modes) that
//! can be selected (`kTISPropertyInputSourceIsSelectCapable`), so an input
//! method with modes (Korean) shows its modes, not itself.

use std::ffi::c_void;

use objc2::MainThreadMarker;
use objc2_core_foundation::CFString;
use tauri::AppHandle;

use super::{Backend, SelectError};

type CFTypeRef = *const c_void;
type CFArrayRef = *const c_void;
type CFStringRef = *const CFString;
type TISInputSourceRef = *const c_void;
type OSStatus = i32;
const NO_ERR: OSStatus = 0;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn TISCreateInputSourceList(properties: CFTypeRef, include_all_installed: u8) -> CFArrayRef;
    fn TISCopyCurrentKeyboardInputSource() -> TISInputSourceRef;
    fn TISGetInputSourceProperty(source: TISInputSourceRef, key: CFStringRef) -> CFTypeRef;
    fn TISSelectInputSource(source: TISInputSourceRef) -> OSStatus;
    static kTISPropertyInputSourceID: CFStringRef;
    static kTISPropertyLocalizedName: CFStringRef;
    static kTISPropertyInputSourceCategory: CFStringRef;
    static kTISPropertyInputSourceIsSelectCapable: CFStringRef;
    static kTISCategoryKeyboardInputSource: CFStringRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CFTypeRef);
    fn CFGetTypeID(object: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> u8;
    fn CFEqual(left: CFTypeRef, right: CFTypeRef) -> u8;
    fn CFArrayGetCount(array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, index: isize) -> CFTypeRef;
}

/// A +1 reference from a Create or Copy function, released on drop.
struct Owned(CFTypeRef);

impl Owned {
    fn new(pointer: CFTypeRef) -> Option<Self> {
        (!pointer.is_null()).then_some(Self(pointer))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a non-null +1 reference this value owns.
        unsafe { CFRelease(self.0) }
    }
}

/// A string property of `source`, if it has one.
///
/// # Safety
/// `source` must be a live input source and `key` a TIS property key.
unsafe fn string_property(source: TISInputSourceRef, key: CFStringRef) -> Option<String> {
    // Get rule: the value belongs to `source` and is not released here.
    let value = TISGetInputSourceProperty(source, key);
    (!value.is_null() && CFGetTypeID(value) == CFStringGetTypeID())
        .then(|| (*value.cast::<CFString>()).to_string())
}

/// Whether `source` is a keyboard input source that can be selected.
///
/// # Safety
/// `source` must be a live input source.
unsafe fn is_selectable_keyboard(source: TISInputSourceRef) -> bool {
    let category = TISGetInputSourceProperty(source, kTISPropertyInputSourceCategory);
    let keyboard =
        !category.is_null() && CFEqual(category, kTISCategoryKeyboardInputSource.cast()) != 0;
    let capable = TISGetInputSourceProperty(source, kTISPropertyInputSourceIsSelectCapable);
    let selectable = !capable.is_null()
        && CFGetTypeID(capable) == CFBooleanGetTypeID()
        && CFBooleanGetValue(capable) != 0;
    keyboard && selectable
}

/// The enabled sources, kept alive by the returned array.
fn enabled_sources(_main: MainThreadMarker) -> Option<(Owned, isize)> {
    // SAFETY: no filter (null) and installed-but-disabled sources left out;
    // the array is a +1 reference owned by `Owned`.
    let array = Owned::new(unsafe { TISCreateInputSourceList(std::ptr::null(), 0) })?;
    // SAFETY: `array` is a live CFArray.
    let count = unsafe { CFArrayGetCount(array.0) };
    Some((array, count))
}

/// The selectable keyboard input sources: id and localized name.
pub fn list() -> Vec<(String, String)> {
    let Some(main) = MainThreadMarker::new() else {
        log::error!("Input sources were listed off the main thread.");
        return Vec::new();
    };
    let Some((array, count)) = enabled_sources(main) else {
        log::warn!("The input sources could not be listed.");
        return Vec::new();
    };
    (0..count)
        .filter_map(|index| {
            // SAFETY: `index` is within the array, which keeps its values
            // alive while `array` lives.
            unsafe {
                let source = CFArrayGetValueAtIndex(array.0, index);
                if source.is_null() || !is_selectable_keyboard(source) {
                    return None;
                }
                let id = string_property(source, kTISPropertyInputSourceID)?;
                let name = string_property(source, kTISPropertyLocalizedName).unwrap_or_default();
                Some((id, name))
            }
        })
        .collect()
}

/// The system's input sources, used on the main thread.
pub struct Native {
    main: MainThreadMarker,
}

impl Native {
    /// `None` (and logged) off the main thread.
    pub fn for_panel(_app: &AppHandle) -> Option<Self> {
        let main = MainThreadMarker::new();
        if main.is_none() {
            log::error!("The input source was to be changed off the main thread.");
        }
        main.map(|main| Self { main })
    }
}

impl Backend for Native {
    fn current(&self) -> Option<String> {
        // SAFETY: on the main thread (`self.main`); the copy is released
        // by `Owned`.
        unsafe {
            let source = Owned::new(TISCopyCurrentKeyboardInputSource())?;
            string_property(source.0, kTISPropertyInputSourceID)
        }
    }

    fn select(&self, id: &str) -> Result<(), SelectError> {
        let (array, count) = enabled_sources(self.main)
            .ok_or_else(|| SelectError::Failed("the input sources could not be listed".into()))?;
        for index in 0..count {
            // SAFETY: as in `list`; selecting happens on the main thread.
            unsafe {
                let source = CFArrayGetValueAtIndex(array.0, index);
                if source.is_null()
                    || string_property(source, kTISPropertyInputSourceID).as_deref() != Some(id)
                {
                    continue;
                }
                if !is_selectable_keyboard(source) {
                    return Err(SelectError::Unavailable);
                }
                let status = TISSelectInputSource(source);
                return if status == NO_ERR {
                    Ok(())
                } else {
                    Err(SelectError::Failed(format!(
                        "TISSelectInputSource returned {status}"
                    )))
                };
            }
        }
        Err(SelectError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the system's sources without changing anything. The test
    /// harness runs tests off the main thread, so this checks the guard.
    #[test]
    fn listing_off_the_main_thread_is_refused() {
        if MainThreadMarker::new().is_none() {
            assert!(list().is_empty());
        }
    }

    /// Selects another input source and puts the first back: it changes
    /// the user's real input source, so it only runs by hand
    /// (`cargo test -- --ignored`), and needs the main thread, which the
    /// test harness does not offer; kept as documentation of the check.
    #[test]
    #[ignore = "changes the real input source; needs the main thread"]
    fn selects_and_restores_a_real_input_source() {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let native = Native { main };
        let before = native.current().unwrap();
        let other = list().into_iter().find(|(id, _)| *id != before).unwrap();
        native.select(&other.0).unwrap();
        assert_eq!(native.current().as_deref(), Some(other.0.as_str()));
        native.select(&before).unwrap();
    }
}
