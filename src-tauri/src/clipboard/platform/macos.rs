//! macOS: `NSPasteboard`, `NSWorkspace` and Quartz keyboard events.
//!
//! Pasteboard and workspace calls are made from the watcher thread and from
//! blocking command threads; each call runs in its own autorelease pool.

use std::{ffi::c_void, io, sync::Arc};

use objc2::rc::{autoreleasepool, Retained};
use objc2_app_kit::{NSBitmapImageRep, NSPasteboard, NSWorkspace};
use objc2_foundation::{NSData, NSString};

use crate::clipboard::{
    model::{Captured, ClipContent, RawImage, Snapshot, SourceApp},
    rules::{self, MAX_IMAGE_BYTES, MAX_RAW_IMAGE_BYTES, MAX_TEXT_BYTES},
    ClipboardSystem,
};

const TEXT_TYPE: &str = "public.utf8-plain-text";
const PNG_TYPE: &str = "public.png";
const TIFF_TYPE: &str = "public.tiff";

/// The general pasteboard, or a private named one (tests).
pub struct MacClipboard {
    name: Option<String>,
}

impl MacClipboard {
    fn pasteboard(&self) -> Retained<NSPasteboard> {
        match &self.name {
            None => NSPasteboard::generalPasteboard(),
            Some(name) => NSPasteboard::pasteboardWithName(&NSString::from_str(name)),
        }
    }
}

fn types_of(pasteboard: &NSPasteboard) -> Vec<String> {
    let Some(types) = pasteboard.types() else {
        return Vec::new();
    };
    (0..types.count())
        .map(|index| types.objectAtIndex(index).to_string())
        .collect()
}

fn read_text(pasteboard: &NSPasteboard) -> Captured {
    let Some(text) = pasteboard.stringForType(&NSString::from_str(TEXT_TYPE)) else {
        return Captured::Nothing;
    };
    // UTF-8 needs at least one byte per UTF-16 unit, so a string with more
    // units than the limit is too large without converting it.
    let units = text.length();
    if units > MAX_TEXT_BYTES {
        return Captured::TooLarge { bytes: units };
    }
    Captured::Text(text.to_string())
}

fn read_data(pasteboard: &NSPasteboard, kind: &str, limit: usize) -> Result<Vec<u8>, Captured> {
    let Some(data) = pasteboard.dataForType(&NSString::from_str(kind)) else {
        return Err(Captured::Nothing);
    };
    let bytes = data.length();
    if bytes > limit {
        return Err(Captured::TooLarge { bytes });
    }
    Ok(data.to_vec())
}

fn read_image(pasteboard: &NSPasteboard, types: &[String]) -> Captured {
    let has = |kind: &str| types.iter().any(|found| found == kind);
    if has(PNG_TYPE) {
        return match read_data(pasteboard, PNG_TYPE, MAX_IMAGE_BYTES) {
            Ok(png) => Captured::Image(RawImage::Png(png)),
            Err(captured) => captured,
        };
    }
    if has(TIFF_TYPE) {
        return match read_data(pasteboard, TIFF_TYPE, MAX_RAW_IMAGE_BYTES) {
            // Decoded later by `image::prepare`, within its limits.
            Ok(tiff) => Captured::Image(RawImage::Tiff(tiff)),
            Err(captured) => captured,
        };
    }
    Captured::Nothing
}

impl ClipboardSystem for MacClipboard {
    fn change_count(&self) -> i64 {
        autoreleasepool(|_| self.pasteboard().changeCount() as i64)
    }

    fn read(&self) -> Snapshot {
        autoreleasepool(|_| {
            let pasteboard = self.pasteboard();
            let types = types_of(&pasteboard);
            let flags = rules::mac_flags(types.iter().map(String::as_str));
            if flags.sensitive || flags.files {
                return Snapshot::flagged(flags);
            }
            if types.is_empty() {
                return Snapshot {
                    flags,
                    content: Captured::Empty,
                };
            }
            // Text wins over an image (a spreadsheet copies both).
            let content = if types.iter().any(|kind| kind == TEXT_TYPE) {
                read_text(&pasteboard)
            } else {
                read_image(&pasteboard, &types)
            };
            Snapshot { flags, content }
        })
    }

    fn write(&self, content: &ClipContent) -> io::Result<i64> {
        autoreleasepool(|_| {
            let pasteboard = self.pasteboard();
            pasteboard.clearContents();
            let written = match content {
                ClipContent::Text(text) => pasteboard
                    .setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT_TYPE)),
                ClipContent::Image(png) => {
                    let data = NSData::with_bytes(png);
                    let png_written =
                        pasteboard.setData_forType(Some(&data), &NSString::from_str(PNG_TYPE));
                    // Older apps only read TIFF; offer it too when possible.
                    if let Some(tiff) = NSBitmapImageRep::imageRepWithData(&data)
                        .and_then(|bitmap| bitmap.TIFFRepresentation())
                    {
                        pasteboard.setData_forType(Some(&tiff), &NSString::from_str(TIFF_TYPE));
                    }
                    png_written
                }
            };
            if written {
                Ok(pasteboard.changeCount() as i64)
            } else {
                Err(io::Error::other("the pasteboard refused the content"))
            }
        })
    }

    fn frontmost_app(&self) -> Option<SourceApp> {
        autoreleasepool(|_| {
            let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            let bundle = application.bundleIdentifier().map(|id| id.to_string());
            let name = application.localizedName().map(|name| name.to_string());
            match (bundle, name) {
                (Some(id), Some(name)) => Some(SourceApp { id, name }),
                (Some(id), None) => Some(SourceApp {
                    name: id.clone(),
                    id,
                }),
                (None, Some(name)) => Some(SourceApp {
                    id: name.clone(),
                    name,
                }),
                (None, None) => None,
            }
        })
    }
}

pub fn system() -> Arc<dyn ClipboardSystem> {
    Arc::new(MacClipboard { name: None })
}

type CFTypeRef = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CFTypeRef);
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceCreate(state: i32) -> CFTypeRef;
    fn CGEventCreateKeyboardEvent(source: CFTypeRef, key: u16, down: bool) -> CFTypeRef;
    fn CGEventSetFlags(event: CFTypeRef, flags: u64);
    fn CGEventPost(tap: u32, event: CFTypeRef);
}

/// `kCGEventSourceStateCombinedSessionState`.
const COMBINED_SESSION_STATE: i32 = 0;
/// `kCGSessionEventTap`.
const SESSION_EVENT_TAP: u32 = 1;
/// `kCGEventFlagMaskCommand`.
const COMMAND_FLAG: u64 = 0x0010_0000;
/// `kVK_ANSI_V`: the V key's position on an ANSI (QWERTY) keyboard.
const V_KEY: u16 = 9;

/// Whether ratelpaw may send keystrokes to other apps (Accessibility).
/// Only checks; never prompts.
pub fn paste_permitted() -> bool {
    crate::platform::accessibility_granted()
}

/// Asks for Accessibility at the user's request: macOS adds ratelpaw to the
/// list and shows its prompt, and the settings pane opens.
pub fn request_paste_permission() -> io::Result<()> {
    crate::platform::request_accessibility()
}

/// Presses ⌘V in the frontmost app. Needs Accessibility; without it macOS
/// drops the events silently, so callers check `paste_permitted` first.
pub fn synthesize_paste() -> io::Result<()> {
    // SAFETY: every object created here is checked for null and released.
    unsafe {
        let source = CGEventSourceCreate(COMBINED_SESSION_STATE);
        if source.is_null() {
            return Err(io::Error::other("no keyboard event source"));
        }
        let down = CGEventCreateKeyboardEvent(source, V_KEY, true);
        let up = CGEventCreateKeyboardEvent(source, V_KEY, false);
        let result = if down.is_null() || up.is_null() {
            Err(io::Error::other("the paste keystroke could not be created"))
        } else {
            CGEventSetFlags(down, COMMAND_FLAG);
            CGEventSetFlags(up, COMMAND_FLAG);
            CGEventPost(SESSION_EVENT_TAP, down);
            CGEventPost(SESSION_EVENT_TAP, up);
            Ok(())
        };
        for object in [down, up, source] {
            if !object.is_null() {
                CFRelease(object);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{image::sample_png, model::Flags};

    /// A private pasteboard, so the tests never touch the user's clipboard.
    struct PrivatePasteboard(MacClipboard);

    impl PrivatePasteboard {
        fn new(test: &str) -> Self {
            Self(MacClipboard {
                name: Some(format!(
                    "dev.harry.ratelpaw.test.{test}.{}",
                    std::process::id()
                )),
            })
        }
    }

    impl Drop for PrivatePasteboard {
        fn drop(&mut self) {
            autoreleasepool(|_| {
                let pasteboard = self.0.pasteboard();
                // SAFETY: `releaseGlobally` takes no arguments and returns nothing.
                unsafe {
                    let _: () = objc2::msg_send![&*pasteboard, releaseGlobally];
                }
            });
        }
    }

    #[test]
    #[ignore = "uses the pasteboard server (a private named pasteboard)"]
    fn writes_and_reads_text_on_a_private_pasteboard() {
        let board = PrivatePasteboard::new("text");
        let before = board.0.change_count();
        let after = board
            .0
            .write(&ClipContent::Text("안녕 clipboard".into()))
            .unwrap();
        assert!(after > before);
        assert_eq!(board.0.change_count(), after);
        assert_eq!(
            board.0.read(),
            Snapshot {
                flags: Flags::default(),
                content: Captured::Text("안녕 clipboard".into()),
            }
        );
    }

    #[test]
    #[ignore = "uses the pasteboard server (a private named pasteboard)"]
    fn a_cleared_pasteboard_reads_as_empty_and_unknown_types_as_nothing() {
        let board = PrivatePasteboard::new("cleared");
        board.0.write(&ClipContent::Text("x".into())).unwrap();
        autoreleasepool(|_| {
            board.0.pasteboard().clearContents();
        });
        assert_eq!(board.0.read().content, Captured::Empty);
        // Only an app's own type: not empty, just nothing ratelpaw records.
        // (Rich text alone is not such a case: AppKit offers it as text.)
        autoreleasepool(|_| {
            let pasteboard = board.0.pasteboard();
            pasteboard.clearContents();
            assert!(pasteboard.setData_forType(
                Some(&NSData::with_bytes(b"opaque")),
                &NSString::from_str("dev.harry.ratelpaw.test-object")
            ));
        });
        assert_eq!(board.0.read().content, Captured::Nothing);
    }

    #[test]
    #[ignore = "uses the pasteboard server (a private named pasteboard)"]
    fn writes_and_reads_an_image_on_a_private_pasteboard() {
        let board = PrivatePasteboard::new("image");
        let png = sample_png(12, 8, 3);
        board.0.write(&ClipContent::Image(png.clone())).unwrap();
        assert_eq!(board.0.read().content, Captured::Image(RawImage::Png(png)));
        // TIFF only (as screenshots from some apps are): converted to PNG
        // by `image::prepare`.
        autoreleasepool(|_| {
            let pasteboard = board.0.pasteboard();
            pasteboard.clearContents();
            let bitmap =
                NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&sample_png(5, 4, 1)))
                    .unwrap();
            let tiff = bitmap.TIFFRepresentation().unwrap();
            assert!(pasteboard.setData_forType(Some(&tiff), &NSString::from_str(TIFF_TYPE)));
        });
        let Captured::Image(raw @ RawImage::Tiff(_)) = board.0.read().content else {
            panic!("expected a TIFF");
        };
        let prepared = crate::clipboard::image::prepare(raw).unwrap();
        assert_eq!((prepared.width, prepared.height), (5, 4));
    }

    #[test]
    #[ignore = "uses the pasteboard server (a private named pasteboard)"]
    fn concealed_items_are_flagged_and_not_read() {
        let board = PrivatePasteboard::new("concealed");
        autoreleasepool(|_| {
            let pasteboard = board.0.pasteboard();
            pasteboard.clearContents();
            pasteboard.setString_forType(
                &NSString::from_str("hunter2"),
                &NSString::from_str(TEXT_TYPE),
            );
            pasteboard.setString_forType(
                &NSString::from_str(""),
                &NSString::from_str("org.nspasteboard.ConcealedType"),
            );
        });
        let snapshot = board.0.read();
        assert!(snapshot.flags.sensitive);
        assert_eq!(snapshot.content, Captured::Nothing);
    }

    #[test]
    #[ignore = "uses the pasteboard server (a private named pasteboard)"]
    fn the_history_records_a_private_pasteboard_end_to_end() {
        use crate::{
            clipboard::{store::Store, ClipboardHistory},
            settings::ClipboardSettings,
        };
        let board = PrivatePasteboard::new("history");
        let name = board.0.name.clone();
        let history = ClipboardHistory::new(
            Some(Store::in_memory()),
            Arc::new(MacClipboard { name: name.clone() }),
            ClipboardSettings::default(),
            true,
        );
        // Another app copies, through its own handle on the same pasteboard.
        let other_app = MacClipboard { name };
        let copy = |text: &str, concealed: bool| {
            autoreleasepool(|_| {
                let pasteboard = other_app.pasteboard();
                pasteboard.clearContents();
                pasteboard
                    .setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT_TYPE));
                if concealed {
                    pasteboard.setString_forType(
                        &NSString::from_str(""),
                        &NSString::from_str("org.nspasteboard.ConcealedType"),
                    );
                }
            });
        };
        let now = crate::clipboard::now_ms();
        copy("before launch", false);
        history.tick(now);
        copy("first", false);
        history.tick(now + 1);
        copy("secret", true);
        history.tick(now + 2);
        copy("second", false);
        history.tick(now + 3);
        copy("first", false);
        history.tick(now + 4);
        let texts: Vec<String> = history
            .list("")
            .unwrap()
            .into_iter()
            .filter_map(|item| item.text)
            .collect();
        assert_eq!(texts, ["first", "second"]);
        // Putting "second" back is not recorded again, only promoted.
        let second = history.list("second").unwrap()[0].id.clone();
        history.copy(&second).unwrap();
        history.tick(now + 5);
        let after: Vec<String> = history
            .list("")
            .unwrap()
            .into_iter()
            .filter_map(|item| item.text)
            .collect();
        assert_eq!(after, ["second", "first"]);
        assert_eq!(other_app.read().content, Captured::Text("second".into()));
    }

    #[test]
    #[ignore = "reads the frontmost app and the Accessibility state"]
    fn reads_the_frontmost_app_and_permission() {
        let front = MacClipboard { name: None }.frontmost_app();
        eprintln!(
            "frontmost: {front:?}, paste permitted: {}",
            paste_permitted()
        );
        assert!(front.is_some_and(|app| !app.id.is_empty()));
    }
}
