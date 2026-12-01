//! Windows focus hand-back and opening items (experimental; verified by CI
//! builds only).

use std::{
    ffi::OsStr,
    io, iter,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::SC_SCREENSAVE,
    Storage::FileSystem::GetDriveTypeW,
    System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    },
    System::Registry::HKEY_CURRENT_USER,
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            GetDesktopWindow, GetForegroundWindow, GetWindowThreadProcessId, SendMessageW,
            SetForegroundWindow, SW_SHOWNORMAL, WM_SYSCOMMAND,
        },
    },
};

/// Previously foreground window handle (an integer so it is `Send`), with
/// the process that owned it then, so a reused handle is recognized.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreviousFocus {
    handle: isize,
    process: u32,
}

impl PreviousFocus {
    pub fn window_handle(self) -> isize {
        self.handle
    }

    /// The process that owned the window when it was recorded.
    pub fn process_id(self) -> u32 {
        self.process
    }
}

/// Windows needs no permission to move other apps' windows or send them
/// keys (except those of apps running as administrator).
pub fn accessibility_granted() -> bool {
    true
}

/// `always_on_top` and `skip_taskbar` from the window builder cover Windows.
pub fn configure_panel(_window: &WebviewWindow) {}

/// Records the foreground window unless it belongs to this process.
pub fn capture_focus() -> Option<PreviousFocus> {
    // SAFETY: plain Win32 queries; a null HWND is handled below.
    let (handle, owner) = unsafe {
        let handle = GetForegroundWindow();
        let mut owner = 0u32;
        GetWindowThreadProcessId(handle, &mut owner);
        (handle, owner)
    };
    let foreign = !handle.is_null() && owner != 0 && owner != std::process::id();
    foreign.then_some(PreviousFocus {
        handle: handle as isize,
        process: owner,
    })
}

/// Whether the window recorded by `capture_focus` is in front again.
/// Whether a window of ratelpaw's own process is in the foreground.
pub fn is_self_frontmost() -> bool {
    // SAFETY: plain queries; a null window has no process.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return false;
        }
        let mut process = 0u32;
        GetWindowThreadProcessId(window, &mut process);
        process == std::process::id()
    }
}

pub fn is_frontmost(previous: PreviousFocus) -> bool {
    // SAFETY: a plain query.
    unsafe { GetForegroundWindow() as isize == previous.handle }
}

pub fn restore_focus(app: &AppHandle, previous: PreviousFocus) {
    let scheduled = app.run_on_main_thread(move || {
        // SAFETY: a stale HWND makes SetForegroundWindow fail, which is logged.
        let restored = unsafe { SetForegroundWindow(previous.handle as HWND) };
        if restored == 0 {
            log::warn!("The previously focused window could not be brought back.");
        }
    });
    if let Err(error) = scheduled {
        log::error!("Could not schedule focus restoration: {error}");
    }
}

/// `ShellExecuteW` reports success with a value above this.
const SHELL_EXECUTE_OK_ABOVE: isize = 32;

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(iter::once(0)).collect()
}

/// Opens a shortcut, app or file the way Explorer would (ShellExecute).
pub fn open_path(path: &Path) -> io::Result<()> {
    let path = super::existing_absolute(path)?;
    shell_open(path.as_os_str())
}

/// Where Windows keeps the screen saver chosen in Settings, and where a
/// policy can set one instead.
const SCREEN_SAVER_KEYS: [&str; 2] = [
    r"Control Panel\Desktop",
    r"Software\Policies\Microsoft\Windows\Control Panel\Desktop",
];

/// Whether a screen saver is set (`SCRNSAVE.EXE` for the user, or by
/// policy). Windows' default is none, and starting none does nothing.
pub fn screen_saver_available() -> io::Result<()> {
    let set = SCREEN_SAVER_KEYS.iter().any(|path| {
        crate::browsers::read_registry_string(HKEY_CURRENT_USER, path, Some("SCRNSAVE.EXE"))
            .is_some()
    });
    if set {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no screen saver is set in Windows' settings",
        ))
    }
}

/// Starts the screen saver set in Windows' settings now, as its timeout
/// would: `WM_SYSCOMMAND` / `SC_SCREENSAVE` to the desktop window. Windows
/// does not say whether one started; `screen_saver_available` checks first
/// that one is set.
pub fn start_screen_saver() -> io::Result<()> {
    // SAFETY: the desktop window always exists; the message carries no
    // pointers.
    unsafe {
        SendMessageW(GetDesktopWindow(), WM_SYSCOMMAND, SC_SCREENSAVE as usize, 0);
    }
    Ok(())
}

/// Opens a checked `http`, `https` or `mailto` URL in its default app.
pub fn open_url(url: &str) -> io::Result<()> {
    shell_open(OsStr::new(url))
}

/// `GetDriveTypeW`'s answer for a network drive (`DRIVE_REMOTE` in
/// `WinBase.h`; its windows-sys feature is not otherwise needed).
const DRIVE_REMOTE: u32 = 4;

/// Opens a checked web URL in one browser: its executable with the URL as
/// the one argument (no shell). A failed start is the failure; the
/// browser's exit code means nothing. An executable on a network share
/// (`\\server\…`, or a drive letter mapped to one) is refused, as
/// discovery refuses shares.
pub fn open_url_in(url: &str, browser: &crate::browsers::Browser) -> io::Result<()> {
    if browser.app.as_os_str().to_string_lossy().starts_with(r"\\")
        || on_network_drive(&browser.app)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the browser is on a network share",
        ));
    }
    let exe = super::existing_absolute(&browser.app)?;
    let is_exe = exe
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if !is_exe {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the browser is not an executable",
        ));
    }
    Command::new(exe)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Whether `path` starts with a drive letter that is mapped to a network
/// share (`X:\…`).
fn on_network_drive(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    let bytes = text.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    if !drive {
        return false;
    }
    let root = wide(OsStr::new(&text[..3]));
    // SAFETY: `root` is a NUL-terminated `X:\` that outlives the call.
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
}

/// ShellExecute "open" on a path or URL.
fn shell_open(target: &OsStr) -> io::Result<()> {
    let file = wide(target);
    let verb = wide(OsStr::new("open"));
    // SAFETY: ShellExecute may use COM; initialize it for this blocking
    // thread and balance a successful initialization below.
    let initialized = unsafe {
        CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    } >= 0;
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if initialized {
        // SAFETY: balances the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    if result > SHELL_EXECUTE_OK_ABOVE {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "ShellExecute failed with {result}"
        )))
    }
}

fn explorer() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("explorer.exe"))
        .unwrap_or_else(|| PathBuf::from("explorer.exe"))
}

/// Opens the folder in an Explorer window: `explorer.exe "<folder>"`, no
/// shell.
pub fn show_folder(path: &Path) -> io::Result<()> {
    let path = super::existing_absolute(path)?;
    let text = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path is not Unicode"))?;
    // Explorer splits its command line on commas itself, so the path goes
    // raw inside quotes. A Windows path cannot contain `"`, which keeps it
    // one argument.
    if text.contains('"') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path contains a quote",
        ));
    }
    // Explorer's exit code means nothing; a failed spawn is the failure.
    Command::new(explorer())
        .raw_arg(format!("\"{text}\""))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Opens an Explorer window with the item selected.
pub fn reveal_path(path: &Path) -> io::Result<()> {
    let path = super::existing_absolute(path)?;
    let text = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path is not Unicode"))?;
    // Explorer parses `/select,"<path>"` itself, so the argument is passed
    // raw. A Windows path cannot contain `"`, which keeps it one argument.
    if text.contains('"') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path contains a quote",
        ));
    }
    // Explorer's exit code means nothing; a failed spawn is the failure.
    Command::new(explorer())
        .raw_arg(format!("/select,\"{text}\""))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}
