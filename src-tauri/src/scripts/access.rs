//! Which files in the script folder may be run.
//!
//! - Only entries directly in the folder are scripts. A symbolic link is
//!   followed only when its target lies inside the folder (possibly in a
//!   subfolder); a link that leads out of the folder is not a script. The
//!   folder is the one place the user has said to trust, and a link out of
//!   it would let anything that can write there point ratelpaw at any file.
//! - Unix (macOS): the folder, every folder between it and a link's target,
//!   and the script itself must belong to the user (or root) and must not be
//!   writable by the group or by others. Whoever can change a script, or
//!   swap it in the folder, decides what runs as the user the next time
//!   they press Enter; ratelpaw refuses rather than run code that someone
//!   else could have written. The script must be executable (`chmod +x`): it
//!   is started directly, so the system reads its `#!` line.
//! - Unix: every folder above the script folder, up to `/`, must belong to
//!   the user or root and must not be writable by the group or by others
//!   unless it is sticky (`/tmp`), as OpenSSH's `StrictModes` checks. Whoever
//!   can rename a folder above it can put another folder in its place.
//! - Windows: the folder must be inside the user's profile folder
//!   (`%USERPROFILE%`). Windows has no permission bits, and reading each
//!   folder's access control list is left for a later version; a profile
//!   folder's list grants access only to the user, `SYSTEM` and
//!   Administrators unless the user changed it. Links follow the same rule
//!   as on Unix.
//!
//! The checks run again right before every run, on the file as it is then.
//! What remains is the moment between the last check and the system
//! opening the file to run it: someone able to swap the file then could
//! already change it, which the checks above rule out.

use std::{
    io,
    path::{Path, PathBuf},
};

/// Why a script cannot be run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// The folder or the file is gone.
    Missing,
    /// The folder is not a folder, or the entry is not a regular file.
    NotAFile,
    /// A symbolic link that leads out of the folder.
    OutsideFolder,
    /// The folder (or one on the way to a link's target) can be changed by
    /// other users, or belongs to someone else.
    UnsafeFolder,
    /// The script can be changed by other users, or belongs to someone else.
    UnsafeFile,
    /// Unix: the file is not executable.
    NotExecutable,
}

fn from_io(error: &io::Error) -> Refusal {
    match error.kind() {
        io::ErrorKind::NotFound => Refusal::Missing,
        _ => Refusal::NotAFile,
    }
}

/// `path` made absolute with links resolved. On Windows a `\\?\C:\…` path
/// becomes `C:\…` again, and `\\?\UNC\server\share\…` becomes
/// `\\server\share\…`: `cmd.exe` cannot run a batch file from, or work in,
/// a verbatim path.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    path.canonicalize().map(plain)
}

#[cfg(windows)]
fn plain(path: PathBuf) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let mut simple = match prefix.kind() {
        Prefix::VerbatimDisk(disk) => PathBuf::from(format!("{}:\\", char::from(disk))),
        Prefix::VerbatimUNC(server, share) => {
            let mut root = std::ffi::OsString::from("\\\\");
            root.push(server);
            root.push("\\");
            root.push(share);
            root.push("\\");
            PathBuf::from(root)
        }
        _ => return path,
    };
    simple.extend(components.filter(|component| !matches!(component, Component::RootDir)));
    simple
}

#[cfg(not(windows))]
fn plain(path: PathBuf) -> PathBuf {
    path
}

/// The folder's canonical path, if it may hold scripts.
pub fn check_folder(folder: &Path) -> Result<PathBuf, Refusal> {
    let canonical = canonical(folder).map_err(|error| from_io(&error))?;
    let metadata = std::fs::metadata(&canonical).map_err(|error| from_io(&error))?;
    if !metadata.is_dir() {
        return Err(Refusal::NotAFile);
    }
    if !owned_and_private(&metadata) || !trusted_location(&canonical)? {
        return Err(Refusal::UnsafeFolder);
    }
    Ok(canonical)
}

/// Unix: every folder above `folder` belongs to the user or root and is
/// not writable by others, or is sticky.
#[cfg(unix)]
fn trusted_location(folder: &Path) -> Result<bool, Refusal> {
    for ancestor in folder.ancestors().skip(1) {
        let metadata = std::fs::metadata(ancestor).map_err(|error| from_io(&error))?;
        if !owned_and_private(&metadata) && !owned_and_sticky(&metadata) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Windows: `folder` is inside the user's profile folder.
#[cfg(windows)]
fn trusted_location(folder: &Path) -> Result<bool, Refusal> {
    let Some(profile) = std::env::var_os("USERPROFILE") else {
        return Ok(false);
    };
    Ok(canonical(Path::new(&profile)).is_ok_and(|profile| inside(folder, &profile)))
}

#[cfg(not(any(unix, windows)))]
fn trusted_location(_folder: &Path) -> Result<bool, Refusal> {
    Ok(true)
}

/// Whether `path` is `root` or lies below it (whole components only).
#[cfg_attr(not(windows), allow(dead_code))]
fn inside(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

/// Whether `name` is a plain file name (no folder, not `.` or `..`).
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
        && Path::new(name).file_name().and_then(|file| file.to_str()) == Some(name)
}

/// The file to run for the entry `name` of `folder` (canonical, from
/// `check_folder`): the entry itself, or the target of a link that stays in
/// the folder. Checks ownership and permissions but not the executable bit
/// (see `ensure_executable`), so a script that only lacks `chmod +x` is
/// still listed and the user is told what to do.
pub fn resolve(folder: &Path, name: &str) -> Result<PathBuf, Refusal> {
    if !is_plain_name(name) {
        return Err(Refusal::NotAFile);
    }
    let entry = folder.join(name);
    let link = std::fs::symlink_metadata(&entry).map_err(|error| from_io(&error))?;
    let target = if link.file_type().is_symlink() {
        let target = canonical(&entry).map_err(|error| from_io(&error))?;
        if !target.starts_with(folder) || target == folder {
            return Err(Refusal::OutsideFolder);
        }
        check_folders_between(folder, &target)?;
        target
    } else {
        entry
    };
    let metadata = std::fs::metadata(&target).map_err(|error| from_io(&error))?;
    if !metadata.is_file() {
        return Err(Refusal::NotAFile);
    }
    if !owned_and_private(&metadata) {
        return Err(Refusal::UnsafeFile);
    }
    Ok(target)
}

/// Every folder from `target`'s parent up to (not including) `folder`.
fn check_folders_between(folder: &Path, target: &Path) -> Result<(), Refusal> {
    for ancestor in target.ancestors().skip(1) {
        if ancestor == folder {
            return Ok(());
        }
        let metadata = std::fs::metadata(ancestor).map_err(|error| from_io(&error))?;
        if !owned_and_private(&metadata) {
            return Err(Refusal::UnsafeFolder);
        }
    }
    Err(Refusal::OutsideFolder)
}

/// Unix: the file can be executed by this process.
pub fn ensure_executable(path: &Path) -> Result<(), Refusal> {
    if is_executable(path) {
        Ok(())
    } else {
        Err(Refusal::NotExecutable)
    }
}

#[cfg(unix)]
fn owned_and_private(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    /// Writable by the group or by others.
    const SHARED_WRITE: u32 = 0o022;
    const ROOT: u32 = 0;
    // SAFETY: geteuid has no preconditions and cannot fail.
    let me = unsafe { libc::geteuid() };
    let owner = metadata.uid();
    (owner == me || owner == ROOT) && metadata.mode() & SHARED_WRITE == 0
}

/// Writable by others but sticky (`/tmp`): only an entry's owner may
/// rename or remove it.
#[cfg(unix)]
fn owned_and_sticky(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    const STICKY: u32 = 0o1000;
    const ROOT: u32 = 0;
    // SAFETY: geteuid has no preconditions and cannot fail.
    let me = unsafe { libc::geteuid() };
    let owner = metadata.uid();
    (owner == me || owner == ROOT) && metadata.mode() & STICKY != 0
}

/// Windows has no permission bits; see `trusted_location`.
#[cfg(not(unix))]
fn owned_and_private(_metadata: &std::fs::Metadata) -> bool {
    true
}

/// Opens `path` (a file from `resolve`) to read its header: without
/// following a link in its last component, without blocking on a FIFO, and
/// checked again on the open handle, so a file swapped after `resolve` is
/// not read.
pub fn open_script(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        /// Opens a link itself rather than its target.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if metadata.is_file() && owned_and_private(&metadata) {
        Ok(file)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a private regular file",
        ))
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a valid NUL-terminated string for the call.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    true
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    fn chmod(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().unwrap();
        chmod(directory.path(), 0o700);
        let canonical = check_folder(directory.path()).unwrap();
        (directory, canonical)
    }

    fn script(folder: &Path, name: &str, mode: u32) -> PathBuf {
        let path = folder.join(name);
        fs::write(&path, "#!/bin/sh\n# @ratelpaw.title T\n").unwrap();
        chmod(&path, mode);
        path
    }

    #[test]
    fn a_private_executable_script_may_run() {
        let (_directory, folder) = folder();
        let path = script(&folder, "ok.sh", 0o700);
        assert_eq!(resolve(&folder, "ok.sh"), Ok(path.clone()));
        assert_eq!(ensure_executable(&path), Ok(()));
    }

    #[test]
    fn a_script_without_the_executable_bit_is_named_as_such() {
        let (_directory, folder) = folder();
        let path = script(&folder, "plain.sh", 0o600);
        assert_eq!(resolve(&folder, "plain.sh"), Ok(path.clone()));
        assert_eq!(ensure_executable(&path), Err(Refusal::NotExecutable));
    }

    #[test]
    fn group_or_world_writable_scripts_and_folders_are_refused() {
        let (directory, folder) = folder();
        script(&folder, "group.sh", 0o770);
        script(&folder, "world.sh", 0o706);
        assert_eq!(resolve(&folder, "group.sh"), Err(Refusal::UnsafeFile));
        assert_eq!(resolve(&folder, "world.sh"), Err(Refusal::UnsafeFile));
        chmod(directory.path(), 0o775);
        assert_eq!(check_folder(directory.path()), Err(Refusal::UnsafeFolder));
        chmod(directory.path(), 0o703);
        assert_eq!(check_folder(directory.path()), Err(Refusal::UnsafeFolder));
        chmod(directory.path(), 0o700);
    }

    #[test]
    fn links_out_of_the_folder_are_refused() {
        let outside = tempfile::tempdir().unwrap();
        let target = script(outside.path(), "elsewhere.sh", 0o700);
        let (_directory, folder) = folder();
        std::os::unix::fs::symlink(&target, folder.join("link.sh")).unwrap();
        assert_eq!(resolve(&folder, "link.sh"), Err(Refusal::OutsideFolder));
        // A relative link that climbs out is refused too.
        std::os::unix::fs::symlink("../../../../../../etc/hosts", folder.join("up.sh")).unwrap();
        assert_eq!(resolve(&folder, "up.sh"), Err(Refusal::OutsideFolder));
        // A link to the folder itself is not a script.
        std::os::unix::fs::symlink(".", folder.join("self")).unwrap();
        assert_eq!(resolve(&folder, "self"), Err(Refusal::OutsideFolder));
        // A dangling link is missing.
        std::os::unix::fs::symlink(folder.join("nowhere"), folder.join("dangling.sh")).unwrap();
        assert_eq!(resolve(&folder, "dangling.sh"), Err(Refusal::Missing));
    }

    #[test]
    fn links_inside_the_folder_are_followed_and_checked() {
        let (_directory, folder) = folder();
        let lib = folder.join("lib");
        fs::create_dir(&lib).unwrap();
        chmod(&lib, 0o700);
        let target = script(&lib, "real.sh", 0o700);
        std::os::unix::fs::symlink("lib/real.sh", folder.join("alias.sh")).unwrap();
        assert_eq!(resolve(&folder, "alias.sh"), Ok(target));
        // A shared folder on the way makes it unsafe.
        chmod(&lib, 0o777);
        assert_eq!(resolve(&folder, "alias.sh"), Err(Refusal::UnsafeFolder));
        chmod(&lib, 0o700);
    }

    #[test]
    fn folders_above_must_be_private_or_sticky() {
        let (directory, _) = folder();
        let inner = directory.path().join("inner");
        fs::create_dir(&inner).unwrap();
        chmod(&inner, 0o700);
        assert!(check_folder(&inner).is_ok());
        // A folder above that others can write lets them swap `inner`.
        chmod(directory.path(), 0o777);
        assert_eq!(check_folder(&inner), Err(Refusal::UnsafeFolder));
        // Sticky, like /tmp: others cannot rename what is ours.
        chmod(directory.path(), 0o1777);
        assert!(check_folder(&inner).is_ok());
        chmod(directory.path(), 0o700);
        // `/tmp` itself (sticky and world-writable) is fine above a folder.
        // (Skipped where /tmp cannot be written.)
        if let Ok(tmp) = tempfile::tempdir_in("/tmp") {
            chmod(tmp.path(), 0o700);
            assert!(check_folder(tmp.path()).is_ok());
        }
    }

    #[test]
    fn headers_are_read_only_from_private_regular_files() {
        let (_directory, folder) = folder();
        let ok = script(&folder, "ok.sh", 0o700);
        assert!(open_script(&ok).is_ok());
        let shared = script(&folder, "shared.sh", 0o766);
        assert!(open_script(&shared).is_err());
        std::os::unix::fs::symlink(&ok, folder.join("link.sh")).unwrap();
        assert!(
            open_script(&folder.join("link.sh")).is_err(),
            "links are not followed"
        );
        // A FIFO neither blocks nor counts as a file.
        let fifo = folder.join("fifo.sh");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: a valid path string; creates a FIFO in a private test folder.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(open_script(&fifo).is_err());
    }

    #[test]
    fn only_plain_names_and_regular_files() {
        let (_directory, folder) = folder();
        fs::create_dir(folder.join("sub")).unwrap();
        assert_eq!(resolve(&folder, "sub"), Err(Refusal::NotAFile));
        assert_eq!(resolve(&folder, "missing.sh"), Err(Refusal::Missing));
        for name in ["", ".", "..", "a/b", "../x", "a\\b"] {
            assert!(!is_plain_name(name), "{name}");
            assert_eq!(resolve(&folder, name), Err(Refusal::NotAFile), "{name}");
        }
        assert!(is_plain_name("hello world.sh"));
        assert_eq!(check_folder(&folder.join("missing")), Err(Refusal::Missing));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn verbatim_disk_paths_become_plain() {
        assert_eq!(
            plain(PathBuf::from(r"\\?\C:\Users\me\scripts")),
            PathBuf::from(r"C:\Users\me\scripts")
        );
        assert_eq!(
            plain(PathBuf::from(r"\\?\UNC\server\share\x")),
            PathBuf::from(r"\\server\share\x")
        );
        assert_eq!(
            plain(PathBuf::from(r"\\.\pipe\x")),
            PathBuf::from(r"\\.\pipe\x")
        );
    }

    #[test]
    fn folders_count_as_inside_by_whole_components() {
        let profile = Path::new(r"C:\Users\me");
        assert!(inside(Path::new(r"C:\Users\me\scripts"), profile));
        assert!(!inside(Path::new(r"C:\Users\meow\scripts"), profile));
        assert!(!inside(Path::new(r"C:\Users\Public"), profile));
    }
}
