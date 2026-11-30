//! Script commands: files with an `@ratelrun.*` header in the script folder.
//!
//! - `header` reads a script's header (a pure function).
//! - `access` decides which files may run (links, ownership, permissions).
//! - `launch` turns a script into a program and an argument list.
//! - `runner` runs it with a time limit and an output cap.
//!
//! The launcher's `scripts` provider lists them; `run_from_panel` is what
//! `action::execute` calls to run one. Only the script's file name and exit
//! code are logged, never its output or argument.

pub mod access;
pub mod header;
pub mod launch;
pub mod runner;

use std::{
    collections::HashSet,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use self::{access::Refusal, header::Header, launch::LaunchError, runner::Report};
use crate::{
    error::{IpcError, IpcResult, SCRIPT_FAILED, SCRIPT_MISSED, SCRIPT_RUNNING},
    panel::{self, FocusReturn},
    state::AppState,
};

/// Output kept per run (standard output and error together).
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
/// Scripts listed from one folder.
pub const MAX_SCRIPTS: usize = 200;
/// Folder entries looked at before giving up on the rest.
const MAX_ENTRIES_EXAMINED: usize = 2000;
/// Longest argument accepted over IPC, in characters.
pub const MAX_ARGUMENT_CHARS: usize = 1024;
/// The default folder, in the app data directory.
pub const DEFAULT_FOLDER_NAME: &str = "scripts";

/// A script found in the folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Script {
    /// The entry's name in the folder; the result key.
    pub file_name: String,
    pub header: Header,
}

/// At most this many left-out entries are reported by name.
pub const MAX_LEFT_OUT: usize = 50;

/// Unicode's format characters (general category Cf, Unicode 17): soft
/// hyphen, bidi marks and overrides (U+200E, U+202A–U+202E, U+2066–U+2069),
/// zero-width characters (U+200B–U+200D, U+2060, U+FEFF), tag characters
/// (U+E0020–U+E007F) and others that are invisible or change how text
/// around them reads. Keep in step with `DECEPTIVE` in
/// `src/shared/displayName.ts`.
const FORMAT_CHARACTERS: &[(char, char)] = &[
    ('\u{00ad}', '\u{00ad}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061c}', '\u{061c}'),
    ('\u{06dd}', '\u{06dd}'),
    ('\u{070f}', '\u{070f}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08e2}', '\u{08e2}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0001}', '\u{e0001}'),
    ('\u{e0020}', '\u{e007f}'),
];

/// Characters that could change how a file name reads in the log: control
/// characters (Cc: a line break could forge a log line), format characters
/// (Cf: invisible marks that hide or reorder text, with which `txt.sh` can
/// be made to look like `hs.txt`), and the line and paragraph separators
/// (Zl U+2028, Zp U+2029).
pub fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}')
        || FORMAT_CHARACTERS
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&c))
}

/// `name` as it may be written to the log: every `is_deceptive` character
/// spelled out as `\u{…}`, so a file name can neither start a new log line
/// nor reorder the text around it.
pub fn log_name(name: &str) -> String {
    let mut shown = String::with_capacity(name.len());
    for c in name.chars() {
        if is_deceptive(c) {
            shown.push_str(&format!("\\u{{{:04x}}}", u32::from(c)));
        } else {
            shown.push(c);
        }
    }
    shown
}

/// Why an entry of the folder is not a script command.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftOutReason {
    /// A link that leads out of the folder.
    OutsideFolder,
    /// Others can change the file (or it belongs to someone else).
    UnsafeFile,
    /// Others can change a folder a link passes through.
    UnsafeFolder,
}

/// An entry the scan refused, without reading it (`Bootstrap.scriptsLeftOut`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub file_name: String,
    pub reason: LeftOutReason,
}

/// What a scan found, what it refused, and what the log should hear about
/// it (once, while it stays the same: a scan is asked for every time the
/// panel opens).
#[derive(Debug, Default)]
pub struct Scanned {
    pub scripts: Vec<Script>,
    /// Entries refused without reading them, by name; at most
    /// `MAX_LEFT_OUT`.
    pub left_out: Vec<LeftOut>,
    /// How many entries were refused, also past `MAX_LEFT_OUT`.
    pub left_out_total: usize,
    pub notes: Vec<String>,
}

/// Lists the scripts directly in `folder`: entries with a header, sorted
/// by title, the first `MAX_SCRIPTS`. Hidden entries and anything that is
/// not a regular file are left out silently; links that lead out of the
/// folder and files others can change are left out and reported in
/// `left_out` (their headers are not read). A script that only lacks
/// `chmod +x` is listed, so running it explains what to do.
pub fn scan(folder: &Path) -> Scanned {
    let mut notes = Vec::new();
    let canonical = match access::canonical(folder) {
        Ok(canonical) => canonical,
        Err(error) => {
            notes.push(format!(
                "No scripts: the script folder cannot be read ({}).",
                error.kind()
            ));
            return Scanned {
                notes,
                ..Scanned::default()
            };
        }
    };
    if let Err(refusal) = access::check_folder(&canonical) {
        notes.push(format!(
            "Scripts in the script folder will be refused: {refusal:?}."
        ));
    }
    let names = match candidate_names(&canonical) {
        Ok(names) => names,
        Err(error) => {
            notes.push(format!(
                "The script folder could not be listed: {}",
                error.kind()
            ));
            return Scanned {
                notes,
                ..Scanned::default()
            };
        }
    };
    let mut left_out = Vec::new();
    let mut scripts: Vec<Script> = names
        .into_iter()
        .filter_map(|name| {
            let target = match access::resolve(&canonical, &name) {
                Ok(target) => target,
                Err(refusal) => {
                    if let Some(reason) = left_out_reason(refusal) {
                        notes.push(format!(
                            "Script {} is left out: {refusal:?}.",
                            log_name(&name)
                        ));
                        left_out.push(LeftOut {
                            file_name: name,
                            reason,
                        });
                    }
                    return None;
                }
            };
            let header = header::parse(&read_head(&target)?)?;
            Some(Script {
                file_name: name,
                header,
            })
        })
        .collect();
    let left_out_total = left_out.len();
    left_out.truncate(MAX_LEFT_OUT);
    scripts.sort_by(|left, right| {
        left.header
            .title
            .to_lowercase()
            .cmp(&right.header.title.to_lowercase())
            .then_with(|| left.file_name.cmp(&right.file_name))
    });
    if scripts.len() > MAX_SCRIPTS {
        notes.push(format!(
            "The script folder holds more than {MAX_SCRIPTS} scripts; the rest are left out."
        ));
        scripts.truncate(MAX_SCRIPTS);
    }
    Scanned {
        scripts,
        left_out,
        left_out_total,
        notes,
    }
}

/// The refusals the user is told about; a missing entry or a folder is not
/// one.
fn left_out_reason(refusal: Refusal) -> Option<LeftOutReason> {
    match refusal {
        Refusal::OutsideFolder => Some(LeftOutReason::OutsideFolder),
        Refusal::UnsafeFile => Some(LeftOutReason::UnsafeFile),
        Refusal::UnsafeFolder => Some(LeftOutReason::UnsafeFolder),
        Refusal::Missing | Refusal::NotAFile | Refusal::NotExecutable => None,
    }
}

/// The names in `folder` that could be scripts here (not hidden, a
/// supported kind), at most `MAX_ENTRIES_EXAMINED`, sorted.
fn candidate_names(folder: &Path) -> std::io::Result<Vec<String>> {
    let mut names: Vec<String> = std::fs::read_dir(folder)?
        .filter_map(Result::ok)
        .take(MAX_ENTRIES_EXAMINED)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && launch::is_supported(launch::Style::CURRENT, name))
        .collect();
    names.sort();
    Ok(names)
}

/// What the folder looked like at a moment: its own and each candidate
/// entry's change time, size and mode, and for a link its target's and
/// those of the folders between the target and the script folder. Equal
/// fingerprints mean a scan would find the same scripts, so the panel
/// opening does not read every header again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fingerprint(Vec<(String, Stamp, Vec<Stamp>)>);

#[derive(Clone, Debug, Eq, PartialEq)]
struct Stamp {
    modified: Option<std::time::SystemTime>,
    /// The change time, which `chmod` (Unix) or an attribute or security
    /// change (Windows) moves too; zero where it cannot be read.
    changed: (i64, i64),
    len: u64,
    mode: u32,
}

impl Stamp {
    /// `path` itself (`follow` false) or what it leads to.
    fn at(path: &Path, follow: bool) -> Option<Self> {
        let metadata = if follow {
            std::fs::metadata(path)
        } else {
            std::fs::symlink_metadata(path)
        }
        .ok()?;
        #[cfg(unix)]
        let (changed, mode) = {
            use std::os::unix::fs::MetadataExt;
            ((metadata.ctime(), metadata.ctime_nsec()), metadata.mode())
        };
        #[cfg(windows)]
        let (changed, mode) = {
            use std::os::windows::fs::MetadataExt;
            (
                (windows_change_time(path, follow).unwrap_or(0), 0),
                metadata.file_attributes(),
            )
        };
        #[cfg(not(any(unix, windows)))]
        let (changed, mode) = ((0, 0), u32::from(metadata.permissions().readonly()));
        Some(Self {
            modified: metadata.modified().ok(),
            changed,
            len: metadata.len(),
            mode,
        })
    }
}

/// Windows: the change time (`FILE_BASIC_INFO.ChangeTime`), read through a
/// handle opened for attributes only. `None` if it cannot be read.
#[cfg(windows)]
fn windows_change_time(path: &Path, follow: bool) -> Option<i64> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO,
    };
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const SHARE_ALL: u32 = 0x7;
    /// Needed to open a folder.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let flags = if follow {
        FILE_FLAG_BACKUP_SEMANTICS
    } else {
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT
    };
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(SHARE_ALL)
        .custom_flags(flags)
        .open(path)
        .ok()?;
    // SAFETY: FILE_BASIC_INFO holds only integers; all zero bytes are valid.
    let mut info: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open for the call, and the buffer is a
    // FILE_BASIC_INFO of the size passed.
    let read = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    (read != 0).then_some(info.ChangeTime)
}

/// The folder's fingerprint, or `None` if it cannot be read (scan then).
pub fn fingerprint(folder: &Path) -> Option<Fingerprint> {
    let canonical = access::canonical(folder).ok()?;
    let own = Stamp::at(&canonical, true)?;
    let mut stamps = vec![(String::new(), own, Vec::new())];
    for name in candidate_names(&canonical).ok()? {
        let entry = canonical.join(&name);
        let link = Stamp::at(&entry, false)?;
        let is_link = std::fs::symlink_metadata(&entry)
            .ok()?
            .file_type()
            .is_symlink();
        let through = if is_link {
            link_stamps(&canonical, &entry)
        } else {
            Vec::new()
        };
        stamps.push((name, link, through));
    }
    Some(Fingerprint(stamps))
}

/// A link's target and every folder between it and `folder` (as far as
/// they can be read): a change to any of them can change whether the link
/// is a script.
fn link_stamps(folder: &Path, link: &Path) -> Vec<Stamp> {
    let Ok(target) = access::canonical(link) else {
        return Vec::new();
    };
    target
        .ancestors()
        .take_while(|path| *path != folder && path.starts_with(folder))
        .filter_map(|path| Stamp::at(path, true))
        .collect()
}

/// The first `MAX_HEADER_BYTES` of a file, decoded lossily.
fn read_head(path: &Path) -> Option<String> {
    let file = access::open_script(path).ok()?;
    let mut head = Vec::with_capacity(header::MAX_HEADER_BYTES);
    file.take(header::MAX_HEADER_BYTES as u64)
        .read_to_end(&mut head)
        .ok()?;
    Some(String::from_utf8_lossy(&head).into_owned())
}

/// Creates the default script folder, readable and writable by the user
/// only, if it does not exist. A folder the user chose is never created.
pub fn create_default_folder(folder: &Path) {
    if folder.exists() {
        return;
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(folder) {
        Ok(()) => log::info!("Created the default script folder."),
        Err(error) => log::warn!("The default script folder could not be created: {error}"),
    }
}

/// Everything needed to run one script, captured when it was resolved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptCall {
    pub folder: PathBuf,
    pub file_name: String,
    pub title: String,
    pub mode: header::Mode,
    pub timeout: Duration,
    /// The header declares an argument.
    pub takes_argument: bool,
    pub argument: Option<String>,
}

impl ScriptCall {
    pub fn new(folder: PathBuf, script: &Script) -> Self {
        Self {
            folder,
            file_name: script.file_name.clone(),
            title: script.header.title.clone(),
            mode: script.header.mode,
            timeout: script.header.timeout,
            takes_argument: script.header.argument.is_some(),
            argument: None,
        }
    }

    /// The script file as listed (for "Show in Finder").
    pub fn path(&self) -> PathBuf {
        self.folder.join(&self.file_name)
    }
}

/// What an output-mode script returns to the panel (`ScriptOutput` in
/// `CONTRACT.md`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptOutput {
    pub title: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub timeout_seconds: u64,
    pub output: String,
    pub truncated: bool,
    /// The panel was closed (or reopened) while the script ran; the UI
    /// shows this the next time the launcher opens.
    pub deferred: bool,
}

/// Why a script did not run.
#[derive(Debug)]
pub enum RunError {
    Refused(Refusal),
    Launch(LaunchError),
    Start(std::io::ErrorKind),
}

/// Runs `call` to the end (blocking): checks it again, starts it, waits.
pub fn run(call: &ScriptCall) -> Result<Report, RunError> {
    let folder = access::check_folder(&call.folder).map_err(RunError::Refused)?;
    let target = access::resolve(&folder, &call.file_name).map_err(RunError::Refused)?;
    access::ensure_executable(&target).map_err(RunError::Refused)?;
    let launched = launch::launch(
        launch::Style::CURRENT,
        &target,
        call.argument.as_deref(),
        &programs(),
    )
    .map_err(RunError::Launch)?;
    runner::run(&launched, &folder, call.timeout, MAX_OUTPUT_BYTES)
        .map_err(|error| RunError::Start(error.kind()))
}

/// Windows: PowerShell from `System32`; the Python launcher from the
/// Windows folder or the user's install folder if it is there, else `py`
/// from `PATH`.
#[cfg(windows)]
fn programs() -> launch::Programs {
    /// Where a per-user install of the Python launcher goes, in
    /// `%LOCALAPPDATA%`.
    const USER_PYTHON_LAUNCHER: &str = "Programs\\Python\\Launcher\\py.exe";
    let system_folder = runner::system_folder();
    let all_users = system_folder.parent().map(|windows| windows.join("py.exe"));
    let per_user = std::env::var_os("LOCALAPPDATA")
        .map(|local| PathBuf::from(local).join(USER_PYTHON_LAUNCHER));
    let python = [all_users, per_user]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("py"));
    launch::Programs {
        system_folder,
        python,
    }
}

#[cfg(not(windows))]
fn programs() -> launch::Programs {
    launch::Programs::default()
}

/// A message for the user; never a path or OS error text.
pub fn refusal_message(error: &RunError, title: &str) -> String {
    match error {
        RunError::Refused(Refusal::Missing) => {
            format!("“{title}” is no longer in the script folder.")
        }
        RunError::Refused(Refusal::NotAFile) => {
            format!("“{title}” is not a file ratelrun can run.")
        }
        RunError::Refused(Refusal::OutsideFolder) => format!(
            "“{title}” links to a file outside the script folder, so ratelrun won't run it."
        ),
        RunError::Refused(Refusal::UnsafeFolder) if cfg!(windows) => "ratelrun runs scripts only from a folder inside your user folder. Choose a script folder there.".into(),
        RunError::Refused(Refusal::UnsafeFolder) => "The script folder, or a folder above it, can be changed by other users (or belongs to someone else), so ratelrun won't run scripts from it. Remove write access for group and others (chmod go-w).".into(),
        RunError::Refused(Refusal::UnsafeFile) => format!(
            "“{title}” can be changed by other users (or belongs to someone else), so ratelrun won't run it. Remove write access for group and others (chmod go-w)."
        ),
        RunError::Refused(Refusal::NotExecutable) => {
            format!("“{title}” isn't executable. Make it executable with chmod +x.")
        }
        RunError::Launch(LaunchError::Unsupported) => {
            format!("ratelrun can't run “{title}”: there is no program for this kind of file.")
        }
        RunError::Launch(LaunchError::PathRefused) => format!(
            "ratelrun won't run “{title}”: batch files can't run safely from a path with %. Rename the folder or the file."
        ),
        RunError::Launch(LaunchError::ArgumentRefused) => {
            "Batch files can't receive \" % ! ^ & | < > ( ) safely; remove them from the argument."
                .into()
        }
        RunError::Start(std::io::ErrorKind::NotFound) if cfg!(windows) => format!(
            "“{title}” couldn't be started: the program that runs it (PowerShell, py or node) wasn't found."
        ),
        RunError::Start(_) => {
            format!("“{title}” couldn't be started. Check its #! line and that its program is installed.")
        }
    }
}

/// The notice for a silent script that did not succeed.
pub fn failure_message(title: &str, report: &Report, timeout: Duration) -> String {
    if report.timed_out {
        return format!("“{title}” was stopped after {} seconds.", timeout.as_secs());
    }
    match report.exit_code {
        Some(code) => format!("“{title}” failed with exit code {code}."),
        None => format!("“{title}” was ended by a signal."),
    }
}

/// File names of the scripts running now: a script is not started again
/// until it ends.
#[derive(Default)]
pub struct RunningScripts(Mutex<HashSet<String>>);

/// Removes its script from `RunningScripts` when dropped.
pub struct RunningGuard<'a> {
    running: &'a RunningScripts,
    file_name: String,
}

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        lock(&self.running.0).remove(&self.file_name);
    }
}

impl RunningScripts {
    /// `None` while the script is running already.
    pub fn start(&self, file_name: &str) -> Option<RunningGuard<'_>> {
        lock(&self.0)
            .insert(file_name.to_owned())
            .then(|| RunningGuard {
                running: self,
                file_name: file_name.to_owned(),
            })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs a script for the panel. Output mode returns the output (the panel
/// stays open); silent mode hides the panel on success and fails with
/// `script_failed` otherwise. If the panel was closed or reopened while
/// the script ran, the panel is left alone: a silent failure is
/// `script_missed`, and output is marked `deferred`.
pub async fn run_from_panel(app: &AppHandle, call: &ScriptCall) -> IpcResult<Option<ScriptOutput>> {
    let state = app.state::<AppState>();
    let opening = state.panel_opening();
    let running = app.state::<RunningScripts>();
    let Some(_guard) = running.start(&call.file_name) else {
        return Err(IpcError::new(
            SCRIPT_RUNNING,
            format!("“{}” is still running.", call.title),
        ));
    };
    let job = call.clone();
    let report = match tauri::async_runtime::spawn_blocking(move || run(&job)).await {
        Ok(Ok(report)) => report,
        Ok(Err(error)) => {
            log::warn!(
                "Script {} did not run: {error:?}",
                log_name(&call.file_name)
            );
            return Err(IpcError::new(
                SCRIPT_FAILED,
                refusal_message(&error, &call.title),
            ));
        }
        Err(error) => {
            log::error!(
                "Script {} could not be run: {error}",
                log_name(&call.file_name)
            );
            return Err(IpcError::new(
                SCRIPT_FAILED,
                format!("“{}” couldn't be run.", call.title),
            ));
        }
    };
    let name = log_name(&call.file_name);
    match (report.exit_code, report.timed_out) {
        (_, true) => log::info!("Script {name} timed out."),
        (Some(code), false) => log::info!("Script {name} exited with {code}."),
        (None, false) => log::info!("Script {name} ended by a signal."),
    }
    if report.output_left_open {
        // A reading thread stays until those processes close the output.
        log::info!("Script {name} left processes running that still hold its output.");
    }
    let panel_there = panel::shows_opening(app, opening);
    match call.mode {
        header::Mode::Output => Ok(Some(ScriptOutput {
            title: call.title.clone(),
            exit_code: report.exit_code,
            timed_out: report.timed_out,
            timeout_seconds: call.timeout.as_secs(),
            output: report.output,
            truncated: report.truncated,
            deferred: !panel_there,
        })),
        header::Mode::Silent if report.succeeded() => {
            panel::hide_if_opening(app, opening, FocusReturn::Restore).await?;
            Ok(None)
        }
        header::Mode::Silent => Err(IpcError::new(
            if panel_there {
                SCRIPT_FAILED
            } else {
                SCRIPT_MISSED
            },
            failure_message(&call.title, &report, call.timeout),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn write(folder: &Path, name: &str, text: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    fn private_folder() -> tempfile::TempDir {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        folder
    }

    #[cfg(unix)]
    #[test]
    fn scans_the_top_level_for_scripts_with_a_header() {
        let folder = private_folder();
        let path = folder.path();
        write(path, "b.sh", "#!/bin/sh\n# @ratelrun.title Beta\n", 0o700);
        write(
            path,
            "a.py",
            "#!/usr/bin/env python3\n# @ratelrun.title alpha\n",
            0o600,
        );
        write(path, "plain.sh", "#!/bin/sh\necho no header\n", 0o700);
        write(path, ".hidden.sh", "# @ratelrun.title Hidden\n", 0o700);
        write(path, "shared.sh", "# @ratelrun.title Shared\n", 0o766);
        std::fs::create_dir(path.join("sub")).unwrap();
        write(
            &path.join("sub"),
            "deep.sh",
            "# @ratelrun.title Deep\n",
            0o700,
        );
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "x.sh", "# @ratelrun.title Outside\n", 0o700);
        std::os::unix::fs::symlink(outside.path().join("x.sh"), path.join("out.sh")).unwrap();
        std::os::unix::fs::symlink("b.sh", path.join("again.sh")).unwrap();
        let scanned = scan(path);
        assert_eq!(
            scanned.left_out,
            [
                LeftOut {
                    file_name: "out.sh".into(),
                    reason: LeftOutReason::OutsideFolder
                },
                LeftOut {
                    file_name: "shared.sh".into(),
                    reason: LeftOutReason::UnsafeFile
                },
            ]
        );
        assert_eq!(
            serde_json::to_value(&scanned.left_out[1]).unwrap(),
            serde_json::json!({ "fileName": "shared.sh", "reason": "unsafeFile" })
        );
        assert_eq!(
            scanned.notes,
            [
                "Script out.sh is left out: OutsideFolder.",
                "Script shared.sh is left out: UnsafeFile.",
            ]
        );
        let found: Vec<(String, String)> = scanned
            .scripts
            .into_iter()
            .map(|script| (script.header.title, script.file_name))
            .collect();
        assert_eq!(
            found,
            [
                ("alpha".to_owned(), "a.py".to_owned()),
                ("Beta".to_owned(), "again.sh".to_owned()),
                ("Beta".to_owned(), "b.sh".to_owned()),
            ]
        );
        let missing = scan(&path.join("missing"));
        assert!(missing.scripts.is_empty());
        assert_eq!(missing.notes.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn left_out_entries_are_counted_past_those_named() {
        let folder = private_folder();
        let path = folder.path();
        let refused = MAX_LEFT_OUT + 7;
        for number in 0..refused {
            write(
                path,
                &format!("open{number:03}.sh"),
                "# @ratelrun.title Open\n",
                0o766,
            );
        }
        write(path, "fine.sh", "# @ratelrun.title Fine\n", 0o700);
        let scanned = scan(path);
        assert_eq!(scanned.left_out.len(), MAX_LEFT_OUT);
        assert_eq!(scanned.left_out_total, refused);
        assert_eq!(scanned.scripts.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn file_names_cannot_forge_log_lines_or_reorder_text() {
        let folder = private_folder();
        let path = folder.path();
        let name = "a\nScript b.sh exited with 0.\u{202e}hs.txt";
        write(path, name, "# @ratelrun.title Bad\n", 0o766);
        let scanned = scan(path);
        assert_eq!(
            scanned.left_out[0].file_name, name,
            "the UI gets the real name"
        );
        assert_eq!(
            scanned.notes,
            ["Script a\\u{000a}Script b.sh exited with 0.\\u{202e}hs.txt is left out: UnsafeFile."]
        );
    }

    #[test]
    fn log_names_spell_out_controls_and_bidi_marks() {
        assert_eq!(log_name("plain 한글.sh"), "plain 한글.sh");
        assert_eq!(log_name("tab\there"), "tab\\u{0009}here");
        assert_eq!(log_name("\u{2066}x\u{2069}"), "\\u{2066}x\\u{2069}");
        assert_eq!(
            log_name("\u{200f}\u{061c}\u{7f}"),
            "\\u{200f}\\u{061c}\\u{007f}"
        );
        assert!(!is_deceptive('a'));
        assert!(!is_deceptive('가'));
        assert!(!is_deceptive(' '));
        assert!(is_deceptive('\u{202a}'));
        assert!(is_deceptive('\u{85}'));
        assert_eq!(log_name("a\u{2028}b\u{2029}c"), "a\\u{2028}b\\u{2029}c");
        assert_eq!(
            log_name("zero\u{200b}width\u{feff}"),
            "zero\\u{200b}width\\u{feff}"
        );
        assert_eq!(log_name("tag\u{e0041}\u{e007f}"), "tag\\u{e0041}\\u{e007f}");
        assert_eq!(log_name("soft\u{ad}hyphen"), "soft\\u{00ad}hyphen");
        // Both ends of every format range, and their neighbours outside it.
        for (first, last) in FORMAT_CHARACTERS {
            assert!(
                is_deceptive(*first) && is_deceptive(*last),
                "{first:?}..{last:?}"
            );
        }
        for outside in [
            '\u{00ac}',
            '\u{00ae}',
            '\u{2065}',
            '\u{2070}',
            '\u{e0080}',
            '\u{1d17b}',
        ] {
            assert!(!is_deceptive(outside), "{outside:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_first_scripts_by_title_are_kept() {
        let folder = private_folder();
        // Named against their titles, so directory order cannot pick them.
        for index in 0..=MAX_SCRIPTS {
            write(
                folder.path(),
                &format!("{:03}.sh", MAX_SCRIPTS - index),
                &format!("# @ratelrun.title T{index:03}\n"),
                0o700,
            );
        }
        let scanned = scan(folder.path());
        assert_eq!(scanned.scripts.len(), MAX_SCRIPTS);
        assert_eq!(scanned.scripts[0].header.title, "T000");
        assert_eq!(
            scanned.scripts[MAX_SCRIPTS - 1].header.title,
            format!("T{:03}", MAX_SCRIPTS - 1)
        );
        assert_eq!(scanned.notes.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_fingerprint_moves_with_new_files_edits_and_chmod() {
        let folder = private_folder();
        let path = folder.path();
        write(path, "a.sh", "# @ratelrun.title A\n", 0o700);
        let first = fingerprint(path).unwrap();
        assert_eq!(fingerprint(path), Some(first.clone()));
        write(path, "a.sh", "# @ratelrun.title Changed\n", 0o700);
        let edited = fingerprint(path).unwrap();
        assert_ne!(edited, first);
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path.join("a.sh"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
        let chmodded = fingerprint(path).unwrap();
        assert_ne!(chmodded, edited);
        write(path, "b.sh", "# @ratelrun.title B\n", 0o700);
        assert_ne!(fingerprint(path).unwrap(), chmodded);
        assert_eq!(fingerprint(&path.join("missing")), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_fingerprint_sees_folders_a_link_passes_through() {
        use std::os::unix::fs::PermissionsExt;
        let folder = private_folder();
        let path = folder.path();
        // Nested, so the folder's own entry `lib` does not change.
        let lib = path.join("lib").join("deep");
        std::fs::create_dir_all(&lib).unwrap();
        for folder in [path.join("lib"), lib.clone()] {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        write(&lib, "real.sh", "# @ratelrun.title Real\n", 0o700);
        std::os::unix::fs::symlink("lib/deep/real.sh", path.join("alias.sh")).unwrap();
        let before = fingerprint(path).unwrap();
        // Opening `deep` to others makes the link unsafe: the scan must run.
        std::fs::set_permissions(&lib, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_ne!(fingerprint(path).unwrap(), before);
        let scanned = scan(path);
        assert_eq!(
            scanned.left_out,
            [LeftOut {
                file_name: "alias.sh".into(),
                reason: LeftOutReason::UnsafeFolder
            }]
        );
        std::fs::set_permissions(&lib, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[cfg(unix)]
    fn call(folder: &Path, name: &str, mode: header::Mode, timeout: Duration) -> ScriptCall {
        ScriptCall {
            folder: folder.to_owned(),
            file_name: name.into(),
            title: name.into(),
            mode,
            timeout,
            takes_argument: true,
            argument: None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn runs_with_the_argument_and_refuses_what_it_must() {
        let folder = private_folder();
        let path = folder.path();
        write(
            path,
            "greet.sh",
            "#!/bin/sh\n# @ratelrun.title Greet\necho \"Hello, $1\"\n",
            0o700,
        );
        write(path, "noexec.sh", "#!/bin/sh\n# @ratelrun.title N\n", 0o600);
        write(path, "shared.sh", "#!/bin/sh\n# @ratelrun.title S\n", 0o722);
        let mut greet = call(
            path,
            "greet.sh",
            header::Mode::Output,
            Duration::from_secs(10),
        );
        greet.argument = Some("한글 & $(id)".into());
        let report = run(&greet).unwrap();
        assert_eq!(report.output, "Hello, 한글 & $(id)\n");
        assert!(report.succeeded());
        let refused = |name: &str| match run(&call(
            path,
            name,
            header::Mode::Silent,
            Duration::from_secs(5),
        )) {
            Err(RunError::Refused(refusal)) => refusal,
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(refused("noexec.sh"), Refusal::NotExecutable);
        assert_eq!(refused("shared.sh"), Refusal::UnsafeFile);
        assert_eq!(refused("gone.sh"), Refusal::Missing);
        let message = refusal_message(&RunError::Refused(Refusal::NotExecutable), "N");
        assert!(message.contains("chmod +x"), "{message}");
    }

    #[cfg(unix)]
    #[test]
    fn a_timed_out_silent_script_says_how_long_it_had() {
        let folder = private_folder();
        write(folder.path(), "slow.sh", "#!/bin/sh\nsleep 30\n", 0o700);
        let slow = call(
            folder.path(),
            "slow.sh",
            header::Mode::Silent,
            Duration::from_secs(1),
        );
        let report = run(&slow).unwrap();
        assert!(report.timed_out);
        assert_eq!(
            failure_message("Slow", &report, slow.timeout),
            "“Slow” was stopped after 1 seconds."
        );
    }

    #[test]
    fn failure_messages_name_the_exit_code() {
        let report = Report {
            exit_code: Some(2),
            timed_out: false,
            output: "secret output".into(),
            truncated: false,
            output_left_open: false,
        };
        let message = failure_message("Deploy", &report, Duration::from_secs(30));
        assert_eq!(message, "“Deploy” failed with exit code 2.");
        assert!(!message.contains("secret"));
    }

    #[test]
    fn a_script_runs_once_at_a_time() {
        let running = RunningScripts::default();
        let first = running.start("a.sh").expect("starts");
        assert!(running.start("a.sh").is_none());
        assert!(running.start("b.sh").is_some());
        drop(first);
        assert!(running.start("a.sh").is_some());
    }
}
