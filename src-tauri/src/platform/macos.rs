//! macOS panel behaviour and focus hand-back.
//!
//! Every AppKit window call runs on the main thread through
//! `run_on_main_thread`, and the `NSWindow` pointer is read inside that
//! closure so it cannot outlive the window.

use std::{
    ffi::{c_void, OsStr},
    io,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSWindow, NSWindowCollectionBehavior,
    NSWorkspace,
};
use tauri::{AppHandle, WebviewWindow};

/// `kCGStatusWindowLevel`: above normal and floating windows, the Dock and
/// the menu bar, like Spotlight.
const PANEL_WINDOW_LEVEL: isize = 25;

/// Which app a process id belonged to when it was recorded: a hash of its
/// bundle id and its launch time (ms since 1970). A later process that
/// reuses the id differs in at least the launch time; an app without a
/// bundle id is told apart by that alone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppIdentity {
    bundle: Option<u64>,
    launched_ms: Option<i64>,
}

impl AppIdentity {
    fn new(bundle_id: Option<&str>, launched_seconds: Option<f64>) -> Self {
        use std::hash::{Hash, Hasher};
        let bundle = bundle_id.map(|id| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut hasher);
            hasher.finish()
        });
        let launched_ms = launched_seconds
            .filter(|seconds| seconds.is_finite())
            .map(|seconds| (seconds * 1000.0).round() as i64);
        Self {
            bundle,
            launched_ms,
        }
    }

    fn of(application: &NSRunningApplication) -> Self {
        let bundle_id = application.bundleIdentifier().map(|id| id.to_string());
        let launched = application
            .launchDate()
            .map(|date| date.timeIntervalSince1970());
        Self::new(bundle_id.as_deref(), launched)
    }
}

/// Previously frontmost application, by process id, with the identity it
/// had then.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreviousFocus {
    pid: i32,
    identity: AppIdentity,
}

impl PreviousFocus {
    pub fn process_id(self) -> i32 {
        self.pid
    }

    /// A process id with no app recorded (tests).
    #[cfg(test)]
    pub fn unknown(pid: i32) -> Self {
        Self {
            pid,
            identity: AppIdentity::new(None, None),
        }
    }

    /// Whether the process id still belongs to the app recorded.
    pub fn is_same_app_running(self) -> bool {
        objc2::rc::autoreleasepool(|_| {
            NSRunningApplication::runningApplicationWithProcessIdentifier(self.pid)
                .is_some_and(|application| AppIdentity::of(&application) == self.identity)
        })
    }
}

fn with_ns_window(window: &WebviewWindow, action: impl FnOnce(&NSWindow) + Send + 'static) {
    let target = window.clone();
    let scheduled = window.run_on_main_thread(move || match target.ns_window() {
        Ok(pointer) if !pointer.is_null() => {
            // SAFETY: tauri returns the live NSWindow of `target`, and this
            // closure runs on the main thread while `target` keeps it alive.
            let ns_window = unsafe { &*pointer.cast::<NSWindow>() };
            action(ns_window);
        }
        Ok(_) => log::error!("The panel has no native window."),
        Err(error) => log::error!("The panel's native window is unavailable: {error}"),
    });
    if let Err(error) = scheduled {
        log::error!("Could not schedule a native panel update: {error}");
    }
}

/// Lets the panel open on the current Space, above full-screen apps, and
/// keeps it out of the window cycle.
pub fn configure_panel(window: &WebviewWindow) {
    with_ns_window(window, |ns_window| {
        ns_window.setLevel(PANEL_WINDOW_LEVEL);
        ns_window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::Transient,
        );
    });
}

/// Records the frontmost application unless it is this app.
pub fn capture_focus() -> Option<PreviousFocus> {
    objc2::rc::autoreleasepool(|_| {
        let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = application.processIdentifier();
        let own_pid = i32::try_from(std::process::id()).ok()?;
        (pid > 0 && pid != own_pid).then(|| PreviousFocus {
            pid,
            identity: AppIdentity::of(&application),
        })
    })
}

/// Whether ratelpaw itself is the frontmost application.
pub fn is_self_frontmost() -> bool {
    objc2::rc::autoreleasepool(|_| {
        let own_pid = i32::try_from(std::process::id()).ok();
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|application| Some(application.processIdentifier()) == own_pid)
    })
}

/// Whether the app recorded by `capture_focus` is in front again.
pub fn is_frontmost(previous: PreviousFocus) -> bool {
    objc2::rc::autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|application| application.processIdentifier() == previous.pid)
    })
}

pub fn restore_focus(app: &AppHandle, previous: PreviousFocus) {
    let scheduled = app.run_on_main_thread(move || {
        let Some(application) =
            NSRunningApplication::runningApplicationWithProcessIdentifier(previous.pid)
        else {
            log::info!("The previously focused app is no longer running.");
            return;
        };
        if !application.activateWithOptions(NSApplicationActivationOptions::empty()) {
            log::warn!("The previously focused app could not be activated.");
        }
    });
    if let Err(error) = scheduled {
        log::error!("Could not schedule focus restoration: {error}");
    }
}

/// `open(1)`: Launch Services' command-line front end.
const OPEN_COMMAND: &str = "/usr/bin/open";
/// `open` returns once Launch Services has the request; this only guards
/// against it hanging.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
const OPEN_POLL: Duration = Duration::from_millis(20);

/// Opens an app or a file with its default app.
pub fn open_path(path: &Path) -> io::Result<()> {
    let path = super::existing_absolute(path)?;
    run_open(Command::new(OPEN_COMMAND).arg(path))
}

/// Shows the item selected in a Finder window.
pub fn reveal_path(path: &Path) -> io::Result<()> {
    let path = super::existing_absolute(path)?;
    run_open(Command::new(OPEN_COMMAND).arg("-R").arg(path))
}

/// Shows a folder selected in its parent's Finder window (`open -R`),
/// never opening it: a folder named `….app` is an app to `open`.
pub fn show_folder(path: &Path) -> io::Result<()> {
    reveal_path(path)
}

/// Opens a checked `http`, `https` or `mailto` URL in its default app.
/// `-u` makes `open` treat it as a URL even if a file has the same name.
pub fn open_url(url: &str) -> io::Result<()> {
    run_open(Command::new(OPEN_COMMAND).arg("-u").arg(url))
}

/// Opens a checked web URL in one browser: `open -a <app> <url>` with an
/// argument list, naming the exact bundle that was found (not its bundle
/// id, which another copy of the app could answer to). `open` takes an
/// argument in the form of a URL as a URL; it runs from `/`, so no relative
/// file of that name can exist.
pub fn open_url_in(url: &str, browser: &crate::browsers::Browser) -> io::Result<()> {
    let arguments = open_in_app_arguments(url, &browser.app)?;
    run_open(Command::new(OPEN_COMMAND).args(arguments).current_dir("/"))
}

/// The arguments of `open` for `open_url_in`. The app must be an existing
/// `.app` folder at an absolute path (starting with `/`, so it can never
/// be read as an option).
fn open_in_app_arguments<'a>(url: &'a str, app: &'a Path) -> io::Result<[&'a OsStr; 3]> {
    let refused = |reason: &str| io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned());
    if !app.as_os_str().as_encoded_bytes().starts_with(b"/") {
        return Err(refused("the browser's path is not absolute"));
    }
    let bundle = app
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
    if !bundle || !super::existing_absolute(app)?.is_dir() {
        return Err(refused("the browser is not an app bundle"));
    }
    Ok([OsStr::new("-a"), app.as_os_str(), OsStr::new(url)])
}
/// The app that runs the screen saver chosen in System Settings.
const SCREEN_SAVER_ENGINE: &str = "/System/Library/CoreServices/ScreenSaverEngine.app";

/// Starts the screen saver chosen in System Settings now:
/// `open -a ScreenSaverEngine.app` with an argument list.
pub fn start_screen_saver() -> io::Result<()> {
    run_open(
        Command::new(OPEN_COMMAND)
            .args(screen_saver_arguments())
            .current_dir("/"),
    )
}

/// Whether the screen saver app is there, checked before the panel hides so
/// a missing one can be reported.
pub fn screen_saver_available() -> io::Result<()> {
    if Path::new(SCREEN_SAVER_ENGINE).is_dir() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{SCREEN_SAVER_ENGINE} is missing"),
        ))
    }
}

/// The arguments of `open` for `start_screen_saver`.
fn screen_saver_arguments() -> [&'static OsStr; 2] {
    [OsStr::new("-a"), OsStr::new(SCREEN_SAVER_ENGINE)]
}

/// Runs `open` with an argument list (no shell) and waits for its verdict.
fn run_open(command: &mut Command) -> io::Result<()> {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    wait_with_timeout(child, OPEN_TIMEOUT)
}

fn wait_with_timeout(mut child: Child, timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("open exited with {status}")))
            };
        }
        if Instant::now() >= deadline {
            // Best effort; the error below is what matters.
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "open timed out"));
        }
        thread::sleep(OPEN_POLL);
    }
}

type CFTypeRef = *const c_void;

#[repr(C)]
struct CFDictionaryCallBacks {
    _opaque: [u8; 0],
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFTypeRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: CFDictionaryCallBacks;
    static kCFTypeDictionaryValueCallBacks: CFDictionaryCallBacks;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: isize,
        key_callbacks: *const CFDictionaryCallBacks,
        value_callbacks: *const CFDictionaryCallBacks,
    ) -> CFTypeRef;
    fn CFRelease(object: CFTypeRef);
}

/// System Settings › Privacy & Security › Accessibility.
const ACCESSIBILITY_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// System Settings › Privacy & Security › Full Disk Access.
const FULL_DISK_ACCESS_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Opens System Settings at Full Disk Access, which reading other apps'
/// data folders (browser bookmarks) needs. macOS has no prompt for it: the
/// user turns RatelPaw on there.
pub fn open_full_disk_access_settings() -> io::Result<()> {
    open_url(FULL_DISK_ACCESS_SETTINGS_URL)
}

/// Whether ratelpaw has the Accessibility permission, which moving other
/// apps' windows needs. Only checks; never prompts.
pub fn accessibility_granted() -> bool {
    // SAFETY: a plain query without arguments.
    unsafe { AXIsProcessTrusted() }
}

/// Asks for Accessibility at the user's request: macOS adds ratelpaw to the
/// list and shows its prompt, and the settings pane opens.
pub fn request_accessibility() -> io::Result<()> {
    // SAFETY: the keys and values are valid CF objects that outlive the
    // call; the dictionary is released after use.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let options = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        if !options.is_null() {
            AXIsProcessTrustedWithOptions(options);
            CFRelease(options);
        }
    }
    let status = Command::new(OPEN_COMMAND)
        .arg(ACCESSIBILITY_SETTINGS_URL)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("open exited with {status}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_search_opens_in_the_exact_app_bundle_found() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Browser.app");
        std::fs::create_dir(&app).unwrap();
        let url = "https://www.google.com/search?q=a%20b";
        let arguments = open_in_app_arguments(url, &app).unwrap();
        assert_eq!(
            arguments,
            [OsStr::new("-a"), app.as_os_str(), OsStr::new(url)]
        );
        // Not absolute, missing, not a bundle folder, or a file.
        let file = folder.path().join("File.app");
        std::fs::write(&file, b"").unwrap();
        for refused in [
            Path::new("Browser.app"),
            Path::new("-a.app"),
            &folder.path().join("Missing.app"),
            folder.path(),
            &file,
        ] {
            assert!(open_in_app_arguments(url, refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn the_screen_saver_opens_the_system_engine_by_path() {
        let [option, app] = screen_saver_arguments();
        assert_eq!(option, OsStr::new("-a"));
        let app = Path::new(app);
        assert!(app.is_absolute());
        assert_eq!(
            app,
            Path::new("/System/Library/CoreServices/ScreenSaverEngine.app")
        );
    }

    #[test]
    fn an_app_is_told_apart_by_bundle_id_and_launch_time() {
        let safari = AppIdentity::new(Some("com.apple.Safari"), Some(1_700_000_000.25));
        assert_eq!(
            safari,
            AppIdentity::new(Some("com.apple.Safari"), Some(1_700_000_000.25))
        );
        // The same app launched again under a reused process id.
        assert_ne!(
            safari,
            AppIdentity::new(Some("com.apple.Safari"), Some(1_700_000_100.0))
        );
        assert_ne!(
            safari,
            AppIdentity::new(Some("com.apple.Terminal"), Some(1_700_000_000.25))
        );
        // Without a bundle id, the launch time decides.
        let tool = AppIdentity::new(None, Some(1_700_000_000.0));
        assert_eq!(tool, AppIdentity::new(None, Some(1_700_000_000.0)));
        assert_ne!(tool, AppIdentity::new(None, Some(1_700_000_001.0)));
        assert_ne!(tool, AppIdentity::new(None, None));
        assert_eq!(
            AppIdentity::new(None, Some(f64::NAN)),
            AppIdentity::new(None, None)
        );
    }
}
