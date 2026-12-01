//! Windows: Win32 window positioning (experimental; verified by CI builds
//! only).
//!
//! The target is a window handle: the foreground window when a shortcut is
//! pressed, or the one that was in front before the panel opened. Frames are
//! the visible frame DWM draws (`DWMWA_EXTENDED_FRAME_BOUNDS`); the
//! invisible resize borders around it are added back when setting the
//! window rectangle. ratelpaw is per-monitor DPI aware (Tauri sets it), so
//! all of these and the monitors' work areas are physical pixels.

use std::ffi::c_void;

use tauri::AppHandle;
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ACCESS_DENIED, HWND, LPARAM, RECT},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
            MONITOR_DEFAULTTONEAREST,
        },
    },
    UI::WindowsAndMessaging::{
        GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow,
        IsIconic, IsWindow, IsWindowVisible, IsZoomed, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        GWL_STYLE, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SW_RESTORE,
        WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_THICKFRAME,
    },
};

use crate::{
    platform::{self as system, PreviousFocus},
    window::{
        cycle::{LastArrangement, Repeat},
        layout::{self, Display, Rect},
        NativeWindow, WindowCommand, WindowError,
    },
};

/// The desktop, the taskbar and other shell surfaces (Start, the task
/// switcher, the tray overflow): there is nothing to arrange.
const SHELL_CLASSES: [&str; 10] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "NotifyIconOverflowWindow",
    "ForegroundStaging",
];
/// The class of standard dialog boxes.
const DIALOG_CLASS: &str = "#32770";
const CLASS_NAME_CHARS: usize = 256;
const MOVE_FLAGS: u32 = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;

/// The window to arrange (its handle, as an integer so it is `Send`), with
/// its process id to tell it from a later window that reuses the handle.
#[derive(Clone, Debug)]
pub struct Target {
    handle: isize,
    process: u32,
}

fn process_of(handle: HWND) -> u32 {
    let mut process = 0u32;
    // SAFETY: a plain query; a stale handle leaves 0.
    unsafe { GetWindowThreadProcessId(handle, &mut process) };
    process
}

/// The process recorded with the window (when the panel opened, or when
/// the shortcut was pressed) is compared again before anything changes.
pub fn target_of(previous: PreviousFocus) -> Target {
    Target {
        handle: previous.window_handle(),
        process: previous.process_id(),
    }
}

/// The foreground window, unless it is one of ratelpaw's.
pub fn frontmost_target() -> Option<Target> {
    system::capture_focus().map(target_of)
}

fn to_rect(rect: &RECT) -> Rect {
    let (left, top) = (f64::from(rect.left), f64::from(rect.top));
    Rect::new(
        left,
        top,
        f64::from(rect.right) - left,
        f64::from(rect.bottom) - top,
    )
}

const EMPTY_RECT: RECT = RECT {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
};

fn class_name(handle: HWND) -> String {
    let mut buffer = [0u16; CLASS_NAME_CHARS];
    // SAFETY: the buffer holds `CLASS_NAME_CHARS` characters.
    let length = unsafe { GetClassNameW(handle, buffer.as_mut_ptr(), CLASS_NAME_CHARS as i32) };
    let length = usize::try_from(length).unwrap_or(0).min(CLASS_NAME_CHARS);
    String::from_utf16_lossy(&buffer[..length])
}

fn monitor_rect(handle: HWND) -> Option<Rect> {
    // SAFETY: a plain query; the info struct is sized for the call.
    unsafe {
        let monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then(|| to_rect(&info.rcMonitor))
    }
}

/// Tells one window from another across arrangements (`cycle`): its
/// handle, and its process in case the handle was reused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowId {
    handle: isize,
    process: u32,
}

struct Win32Window {
    handle: HWND,
    process: u32,
    resizable: bool,
    dialog: bool,
}

impl Win32Window {
    fn open(target: &Target) -> Result<Self, WindowError> {
        let handle = target.handle as HWND;
        // SAFETY: plain queries; a stale handle makes them return 0.
        let (exists, visible, minimized, maximized) = unsafe {
            (
                IsWindow(handle),
                IsWindowVisible(handle),
                IsIconic(handle),
                IsZoomed(handle),
            )
        };
        if exists == 0 || visible == 0 || process_of(handle) != target.process {
            return Err(WindowError::NoWindow);
        }
        // SAFETY: a plain query.
        if unsafe { IsHungAppWindow(handle) } != 0 {
            return Err(WindowError::NotResponding);
        }
        let class = class_name(handle);
        if SHELL_CLASSES.contains(&class.as_str()) {
            return Err(WindowError::NoWindow);
        }
        // SAFETY: plain queries. Styles are bit flags; the sign is irrelevant.
        let (style, extended) = unsafe {
            (
                GetWindowLongW(handle, GWL_STYLE) as u32,
                GetWindowLongW(handle, GWL_EXSTYLE) as u32,
            )
        };
        // Tool windows (palettes, floating toolbars, shell popups), unless
        // they also ask to be treated as app windows.
        if extended & WS_EX_TOOLWINDOW != 0 && extended & WS_EX_APPWINDOW == 0 {
            return Err(WindowError::NoWindow);
        }
        let window = Self {
            handle,
            process: target.process,
            resizable: style & WS_THICKFRAME != 0,
            dialog: class == DIALOG_CLASS,
        };
        let (outer, _) = window.rects()?;
        let full_screen = monitor_rect(handle).is_some_and(|monitor| {
            layout::looks_full_screen(
                &outer,
                &monitor,
                style & WS_CAPTION == WS_CAPTION,
                maximized != 0,
                minimized != 0,
            )
        });
        if full_screen {
            return Err(WindowError::FullScreen);
        }
        Ok(window)
    }

    /// A maximized or minimized window is restored first: its frame cannot
    /// be set while the system holds it.
    fn restore(&self) {
        // SAFETY: plain calls on a live window.
        unsafe {
            if IsZoomed(self.handle) != 0 || IsIconic(self.handle) != 0 {
                ShowWindow(self.handle, SW_RESTORE);
            }
        }
    }

    /// The window rectangle and the visible frame inside it.
    fn rects(&self) -> Result<(Rect, Rect), WindowError> {
        let mut outer = EMPTY_RECT;
        // SAFETY: writes one RECT.
        if unsafe { GetWindowRect(self.handle, &mut outer) } == 0 {
            return Err(WindowError::NoWindow);
        }
        let mut visible = EMPTY_RECT;
        // SAFETY: writes one RECT of the size passed.
        let result = unsafe {
            DwmGetWindowAttribute(
                self.handle,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut visible as *mut RECT).cast::<c_void>(),
                std::mem::size_of::<RECT>() as u32,
            )
        };
        let outer = to_rect(&outer);
        // Without DWM's bounds (composition off) the window rectangle is
        // what the user sees.
        let visible = if result >= 0 {
            to_rect(&visible)
        } else {
            outer
        };
        Ok((outer, visible))
    }

    fn set_outer(&self, outer: Rect, flags: u32) -> Result<(), WindowError> {
        // SAFETY: a plain call; failure is reported through the result.
        let done = unsafe {
            SetWindowPos(
                self.handle,
                std::ptr::null_mut(),
                outer.x.round() as i32,
                outer.y.round() as i32,
                outer.width.round() as i32,
                outer.height.round() as i32,
                flags,
            )
        };
        if done != 0 {
            return Ok(());
        }
        // SAFETY: reads the calling thread's last error.
        let error = unsafe { GetLastError() };
        log::warn!("SetWindowPos failed with {error}.");
        // UIPI: windows of elevated apps cannot be changed.
        Err(if error == ERROR_ACCESS_DENIED {
            WindowError::Refused
        } else {
            WindowError::Failed
        })
    }
}

impl NativeWindow for Win32Window {
    type Id = WindowId;

    fn id(&self) -> WindowId {
        WindowId {
            handle: self.handle as isize,
            process: self.process,
        }
    }

    fn frame(&self) -> Result<Rect, WindowError> {
        self.rects().map(|(_, visible)| visible)
    }

    fn resizable(&self) -> bool {
        self.resizable
    }

    fn is_dialog(&self) -> bool {
        self.dialog
    }

    fn set_position(&self, x: f64, y: f64) -> Result<(), WindowError> {
        let (outer, visible) = self.rects()?;
        let target = Rect::new(x, y, visible.width, visible.height);
        self.set_outer(
            layout::outer_for(target, outer, visible),
            MOVE_FLAGS | SWP_NOSIZE,
        )
    }

    fn set_size(&self, width: f64, height: f64) -> Result<(), WindowError> {
        let (outer, visible) = self.rects()?;
        let target = Rect::new(visible.x, visible.y, width, height);
        self.set_outer(layout::outer_for(target, outer, visible), MOVE_FLAGS)
    }
}

pub fn check(
    target: Target,
    command: WindowCommand,
    displays: &[Display],
) -> Result<(), WindowError> {
    let window = Win32Window::open(&target)?;
    crate::window::check(&window, command, displays)
}

pub fn arrange(
    target: Target,
    command: WindowCommand,
    displays: &[Display],
    last: Option<&LastArrangement<WindowId>>,
    repeat: Repeat,
) -> Result<LastArrangement<WindowId>, WindowError> {
    let window = Win32Window::open(&target)?;
    // Checked before restoring, so a preset that is refused leaves a
    // maximized window as it was.
    crate::window::check(&window, command, displays)?;
    window.restore();
    crate::window::arrange(&window, command, displays, last, repeat)
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> i32 {
    // SAFETY: `data` is the `Vec` passed by `read_monitors`, alive for the
    // whole enumeration.
    let monitors = unsafe { &mut *(data as *mut Vec<HMONITOR>) };
    monitors.push(monitor);
    1
}

fn read_monitors() -> Vec<Display> {
    let mut monitors: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only pushes to `monitors`, which outlives the call.
    let listed = unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect_monitor),
            (&mut monitors as *mut Vec<HMONITOR>) as LPARAM,
        )
    };
    if listed == 0 {
        log::error!("The monitors could not be listed.");
        return Vec::new();
    }
    monitors
        .into_iter()
        .filter_map(|monitor| {
            // SAFETY: the info struct is sized for the call.
            unsafe {
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                (GetMonitorInfoW(monitor, &mut info) != 0).then(|| Display {
                    frame: to_rect(&info.rcMonitor),
                    visible: to_rect(&info.rcWork),
                    pixels_per_unit: 1.0,
                })
            }
        })
        .collect()
}

pub async fn displays(_app: &AppHandle) -> Result<Vec<Display>, WindowError> {
    let displays = tauri::async_runtime::spawn_blocking(read_monitors)
        .await
        .map_err(|error| {
            log::error!("Reading the monitors failed: {error}");
            WindowError::NoDisplay
        })?;
    if displays.is_empty() {
        Err(WindowError::NoDisplay)
    } else {
        Ok(displays)
    }
}

/// Windows has no bundle ids; no window manager is looked for.
pub fn running_bundle_ids() -> Vec<String> {
    Vec::new()
}
