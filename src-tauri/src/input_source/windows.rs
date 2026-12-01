//! Windows: keyboard layouts and the Korean IME's mode (experimental;
//! verified by CI builds only, never run on Windows).
//!
//! The intent is to change them for the panel's own window: the layout of
//! the main thread, which owns it, and the IME mode of its input context,
//! put back as they were when the panel hides. Unverified: the web view's
//! input window belongs to the WebView2 browser process, so this may not
//! reach the text field; and since Windows 8 one input method is shared by
//! all apps by default, so other apps may see the change until the panel
//! hides. Ids follow `windows_id`.

use windows_sys::Win32::{
    Foundation::HWND,
    Globalization::{GetLocaleInfoW, LOCALE_SLOCALIZEDDISPLAYNAME},
    UI::Input::{
        Ime::{
            ImmGetContext, ImmGetConversionStatus, ImmReleaseContext, ImmSetConversionStatus,
            ImmSetOpenStatus, IME_CMODE_NATIVE,
        },
        KeyboardAndMouse::{ActivateKeyboardLayout, GetKeyboardLayout, GetKeyboardLayoutList, HKL},
    },
};

use super::{
    windows_id::{self, KoreanMode, WindowsSource},
    Backend, SelectError,
};
use crate::panel::PANEL_LABEL;
use tauri::{AppHandle, Manager};

/// More layouts than anyone installs; `GetKeyboardLayoutList` is asked for
/// the count first anyway.
const MAX_LAYOUTS: usize = 64;
/// Longest locale name read (`LOCALE_NAME_MAX_LENGTH` is 85).
const NAME_BUFFER: usize = 128;
/// Korean names of the IME's modes, as Windows shows them.
const HANGUL_NAME: &str = "한국어 (한글)";
const ALPHA_NAME: &str = "한국어 (영문)";

fn installed_layouts() -> Vec<HKL> {
    // SAFETY: asking with a null buffer returns the count; the second call
    // fills at most `buffer.len()` handles.
    unsafe {
        let count = GetKeyboardLayoutList(0, std::ptr::null_mut());
        let count = usize::try_from(count).unwrap_or(0).min(MAX_LAYOUTS);
        let mut buffer: Vec<HKL> = vec![std::ptr::null_mut(); count];
        let filled = GetKeyboardLayoutList(count as i32, buffer.as_mut_ptr());
        buffer.truncate(usize::try_from(filled).unwrap_or(0));
        buffer
    }
}

/// The low 32 bits of a layout handle, which name it.
fn layout_bits(layout: HKL) -> u32 {
    layout as usize as u32
}

/// The language's name in the system's language ("English (United
/// States)"), with the layout's handle when it is not the language's
/// default layout (Dvorak and others).
fn layout_name(layout: u32) -> String {
    let language = layout & 0xffff;
    let mut buffer = [0u16; NAME_BUFFER];
    // SAFETY: the buffer's length is passed; a language id is a valid LCID.
    let written = unsafe {
        GetLocaleInfoW(
            language,
            LOCALE_SLOCALIZEDDISPLAYNAME,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    let length = usize::try_from(written).unwrap_or(0).saturating_sub(1);
    let name = String::from_utf16_lossy(&buffer[..length.min(buffer.len())]);
    let name = if name.is_empty() {
        format!("{language:04x}")
    } else {
        name
    };
    if layout >> 16 == language {
        name
    } else {
        format!("{name} ({:08x})", layout)
    }
}

/// Every layout, a Korean IME as its two modes.
pub fn list() -> Vec<(String, String)> {
    installed_layouts()
        .into_iter()
        .flat_map(|layout| windows_id::ids_of(layout_bits(layout)))
        .map(|source| {
            let name = match source.mode {
                Some(KoreanMode::Hangul) => HANGUL_NAME.to_owned(),
                Some(KoreanMode::Alpha) => ALPHA_NAME.to_owned(),
                None => layout_name(source.layout),
            };
            (windows_id::format(source), name)
        })
        .collect()
}

/// The panel window's layout and IME, used on the main thread.
pub struct Native {
    window: HWND,
}

impl Native {
    pub fn for_panel(app: &AppHandle) -> Option<Self> {
        let window = app.get_webview_window(PANEL_LABEL)?;
        match window.hwnd() {
            Ok(handle) => Some(Self {
                window: handle.0 as HWND,
            }),
            Err(error) => {
                log::error!("The panel's window handle is unavailable: {error}");
                None
            }
        }
    }

    /// Runs `action` with the panel window's input context, if it has one.
    fn with_context<R>(
        &self,
        action: impl FnOnce(windows_sys::Win32::UI::Input::Ime::HIMC) -> R,
    ) -> Option<R> {
        // SAFETY: the context is released right after use; a window
        // without one answers null.
        unsafe {
            let context = ImmGetContext(self.window);
            if context.is_null() {
                return None;
            }
            let result = action(context);
            ImmReleaseContext(self.window, context);
            Some(result)
        }
    }
}

impl Backend for Native {
    fn current(&self) -> Option<String> {
        // SAFETY: 0 asks for the calling (main) thread's layout.
        let layout = layout_bits(unsafe { GetKeyboardLayout(0) });
        let mode = if windows_id::is_korean(layout) {
            let conversion = self.with_context(|context| {
                let (mut conversion, mut sentence) = (0u32, 0u32);
                // SAFETY: a live context and two out-parameters.
                let read =
                    unsafe { ImmGetConversionStatus(context, &mut conversion, &mut sentence) };
                (read != 0).then_some(conversion)
            })??;
            Some(if conversion & IME_CMODE_NATIVE != 0 {
                KoreanMode::Hangul
            } else {
                KoreanMode::Alpha
            })
        } else {
            None
        };
        Some(windows_id::format(WindowsSource { layout, mode }))
    }

    fn select(&self, id: &str) -> Result<(), SelectError> {
        let source = windows_id::parse(id).ok_or(SelectError::Unavailable)?;
        let layout = installed_layouts()
            .into_iter()
            .find(|layout| layout_bits(*layout) == source.layout)
            .ok_or(SelectError::Unavailable)?;
        // SAFETY: an installed layout; this thread owns the panel window.
        if unsafe { ActivateKeyboardLayout(layout, 0) }.is_null() {
            return Err(SelectError::Failed("ActivateKeyboardLayout failed".into()));
        }
        let Some(mode) = source.mode else {
            return Ok(());
        };
        let set = self.with_context(|context| {
            let (mut conversion, mut sentence) = (0u32, 0u32);
            // SAFETY: a live context; the IME is opened, then only the
            // native (Hangul) bit of its conversion mode changes.
            unsafe {
                ImmSetOpenStatus(context, 1);
                if ImmGetConversionStatus(context, &mut conversion, &mut sentence) == 0 {
                    return false;
                }
                let conversion = match mode {
                    KoreanMode::Hangul => conversion | IME_CMODE_NATIVE,
                    KoreanMode::Alpha => conversion & !IME_CMODE_NATIVE,
                };
                ImmSetConversionStatus(context, conversion, sentence) != 0
            }
        });
        match set {
            Some(true) => Ok(()),
            Some(false) => Err(SelectError::Failed("the IME mode could not be set".into())),
            None => Err(SelectError::Failed("the panel has no input context".into())),
        }
    }
}
