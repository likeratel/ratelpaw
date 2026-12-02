//! Platform-specific window and focus integration.
//!
//! Each backend exposes the same functions: `configure_panel`,
//! `capture_focus`, `restore_focus` and `is_frontmost`, plus a
//! `PreviousFocus` handle, `open_path` / `reveal_path` for results that
//! point at an app or a file, `open_url` for quicklinks and web searches
//! with the default browser, `open_url_in` for a web search in a chosen
//! browser, `start_screen_saver`, and `accessibility_granted` (the macOS
//! Accessibility permission that window management needs; always
//! true on Windows). macOS also has `request_accessibility` and
//! `open_full_disk_access_settings`.

use std::{io, path::Path};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(target_os = "macos", windows)))]
mod other;
#[cfg(not(any(target_os = "macos", windows)))]
pub use other::*;

/// Value of `Bootstrap.platform`.
pub fn name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

/// Only absolute paths that still exist are handed to the OS, so a relative
/// path or one that vanished since the search is never resolved against the
/// current directory or a search path.
pub(crate) fn existing_absolute(path: &Path) -> io::Result<&Path> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path is not absolute",
        ));
    }
    std::fs::symlink_metadata(path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_existing_absolute_paths_are_opened() {
        let directory = tempfile::tempdir().unwrap();
        assert!(existing_absolute(directory.path()).is_ok());
        assert!(existing_absolute(&directory.path().join("missing")).is_err());
        assert!(existing_absolute(Path::new("relative.txt")).is_err());
    }
}
