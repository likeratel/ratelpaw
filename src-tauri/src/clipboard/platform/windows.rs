//! Windows: the clipboard API, the foreground window and `SendInput`
//! (experimental; verified by CI builds only).

use std::{
    ffi::OsStr, io, iter, os::windows::ffi::OsStrExt, path::Path, sync::Arc, thread, time::Duration,
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, GlobalFree},
    System::{
        DataExchange::{
            CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardData,
            GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW, SetClipboardData,
        },
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT},
        Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::{
        Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
            KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_V,
        },
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};

use crate::clipboard::{
    image::{bmp_from_dib, dib_from_png},
    model::{Captured, ClipContent, RawImage, Snapshot, SourceApp},
    rules::{self, WindowsMarkers, MAX_IMAGE_BYTES, MAX_RAW_IMAGE_BYTES, MAX_TEXT_BYTES},
    ClipboardSystem,
};

/// Another app may hold the clipboard open for a moment.
const OPEN_ATTEMPTS: u32 = 10;
const OPEN_RETRY: Duration = Duration::from_millis(15);
/// The registered format browsers and Office use for PNG images.
const PNG_FORMAT: &str = "PNG";
const PATH_CHARS: usize = 1024;

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(iter::once(0))
        .collect()
}

fn registered(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: a NUL-terminated string that outlives the call.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn available(format: u32) -> bool {
    // SAFETY: a plain query.
    format != 0 && unsafe { IsClipboardFormatAvailable(format) } != 0
}

/// The clipboard, open until dropped.
struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn open() -> io::Result<Self> {
        for _ in 0..OPEN_ATTEMPTS {
            // SAFETY: no owner window; closed again on drop.
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Ok(Self);
            }
            thread::sleep(OPEN_RETRY);
        }
        Err(io::Error::last_os_error())
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: balances the successful OpenClipboard.
        unsafe { CloseClipboard() };
    }
}

/// The bytes of `format` while the clipboard is open, or `Err(size)` when
/// they are larger than `limit`.
fn data(_open: &OpenClipboardGuard, format: u32, limit: usize) -> Result<Option<Vec<u8>>, usize> {
    // SAFETY: the clipboard is open; the handle is owned by the clipboard
    // and only read between GlobalLock and GlobalUnlock.
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return Ok(None);
        }
        let size = GlobalSize(handle);
        if size > limit {
            return Err(size);
        }
        let pointer = GlobalLock(handle).cast::<u8>();
        if pointer.is_null() {
            return Ok(None);
        }
        let bytes = std::slice::from_raw_parts(pointer, size).to_vec();
        GlobalUnlock(handle);
        Ok(Some(bytes))
    }
}

fn text_from_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn markers(open: &OpenClipboardGuard) -> WindowsMarkers {
    let history_format = registered(rules::WINDOWS_HISTORY_FORMAT);
    let can_include_in_history = if available(history_format) {
        data(open, history_format, 64)
            .ok()
            .flatten()
            .and_then(|bytes| {
                bytes
                    .get(..4)
                    .map(|value| u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
            })
    } else {
        None
    };
    WindowsMarkers {
        exclude_from_monitor: available(registered(rules::WINDOWS_EXCLUDE_FORMAT)),
        can_include_in_history,
        viewer_ignore: available(registered(rules::WINDOWS_VIEWER_IGNORE_FORMAT)),
        files: available(u32::from(CF_HDROP)),
    }
}

fn read_content(open: &OpenClipboardGuard) -> Captured {
    // UTF-8 needs at least one byte per UTF-16 unit: more units than the
    // limit is too large without converting.
    let text_limit = MAX_TEXT_BYTES.saturating_mul(2).saturating_add(2);
    if available(u32::from(CF_UNICODETEXT)) {
        return match data(open, u32::from(CF_UNICODETEXT), text_limit) {
            Ok(Some(bytes)) => Captured::Text(text_from_utf16(&bytes)),
            Ok(None) => Captured::Nothing,
            Err(bytes) => Captured::TooLarge { bytes },
        };
    }
    let png_format = registered(PNG_FORMAT);
    if available(png_format) {
        return match data(open, png_format, MAX_IMAGE_BYTES) {
            Ok(Some(png)) => Captured::Image(RawImage::Png(png)),
            Ok(None) => Captured::Nothing,
            Err(bytes) => Captured::TooLarge { bytes },
        };
    }
    if available(u32::from(CF_DIB)) {
        return match data(open, u32::from(CF_DIB), MAX_RAW_IMAGE_BYTES) {
            Ok(Some(dib)) => bmp_from_dib(&dib)
                .map(|bmp| Captured::Image(RawImage::Bmp(bmp)))
                .unwrap_or(Captured::Nothing),
            Ok(None) => Captured::Nothing,
            Err(bytes) => Captured::TooLarge { bytes },
        };
    }
    Captured::Nothing
}

/// Hands `bytes` to the open clipboard in `format`.
fn set_data(_open: &OpenClipboardGuard, format: u32, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: the memory is allocated, filled and unlocked before the
    // clipboard takes it; it is freed here only if the clipboard refused it.
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let pointer = GlobalLock(handle).cast::<u8>();
        if pointer.is_null() {
            let error = io::Error::last_os_error();
            GlobalFree(handle);
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
        GlobalUnlock(handle);
        if SetClipboardData(format, handle).is_null() {
            let error = io::Error::last_os_error();
            GlobalFree(handle);
            return Err(error);
        }
    }
    Ok(())
}

pub struct WindowsClipboard;

impl ClipboardSystem for WindowsClipboard {
    fn change_count(&self) -> i64 {
        // SAFETY: a plain query.
        i64::from(unsafe { GetClipboardSequenceNumber() })
    }

    fn read(&self) -> Snapshot {
        let open = match OpenClipboardGuard::open() {
            Ok(open) => open,
            Err(error) => {
                log::warn!("The clipboard could not be opened: {error}");
                return Snapshot::flagged(Default::default());
            }
        };
        // SAFETY: a plain query; the clipboard is open.
        if unsafe { CountClipboardFormats() } == 0 {
            return Snapshot {
                flags: Default::default(),
                content: Captured::Empty,
            };
        }
        let flags = rules::windows_flags(markers(&open));
        if flags.sensitive || flags.files {
            return Snapshot::flagged(flags);
        }
        Snapshot {
            flags,
            content: read_content(&open),
        }
    }

    fn write(&self, content: &ClipContent) -> io::Result<i64> {
        {
            let open = OpenClipboardGuard::open()?;
            // SAFETY: the clipboard is open.
            if unsafe { EmptyClipboard() } == 0 {
                return Err(io::Error::last_os_error());
            }
            match content {
                ClipContent::Text(text) => {
                    let bytes: Vec<u8> = text
                        .encode_utf16()
                        .chain(iter::once(0))
                        .flat_map(u16::to_le_bytes)
                        .collect();
                    set_data(&open, u32::from(CF_UNICODETEXT), &bytes)?;
                }
                ClipContent::Image(png) => {
                    set_data(&open, registered(PNG_FORMAT), png)?;
                    // Many apps read only bitmaps.
                    if let Some(dib) = dib_from_png(png) {
                        set_data(&open, u32::from(CF_DIB), &dib)?;
                    }
                }
            }
        }
        Ok(self.change_count())
    }

    fn frontmost_app(&self) -> Option<SourceApp> {
        // SAFETY: plain Win32 queries; the process handle is closed below.
        let path = unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return None;
            }
            let mut process_id = 0u32;
            GetWindowThreadProcessId(window, &mut process_id);
            if process_id == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
            if process.is_null() {
                return None;
            }
            let mut buffer = vec![0u16; PATH_CHARS];
            let mut length = PATH_CHARS as u32;
            let found = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                buffer.as_mut_ptr(),
                &mut length,
            );
            CloseHandle(process);
            if found == 0 {
                return None;
            }
            String::from_utf16_lossy(&buffer[..length as usize])
        };
        let path = Path::new(&path);
        let id = path.file_name()?.to_string_lossy().into_owned();
        let name = path
            .file_stem()
            .map_or_else(|| id.clone(), |stem| stem.to_string_lossy().into_owned());
        Some(SourceApp { id, name })
    }
}

pub fn system() -> Arc<dyn ClipboardSystem> {
    Arc::new(WindowsClipboard)
}

/// Windows needs no permission to send keystrokes to other apps (except
/// to elevated ones, which `SendInput` cannot reach).
pub fn paste_permitted() -> bool {
    true
}

pub fn request_paste_permission() -> io::Result<()> {
    Ok(())
}

fn key(code: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Presses Ctrl+V in the foreground window.
pub fn synthesize_paste() -> io::Result<()> {
    let inputs = [
        key(VK_CONTROL, 0),
        key(VK_V, 0),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    // SAFETY: the array and its element size describe valid INPUTs.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
