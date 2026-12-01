//! Fallbacks for platforms without native integration (not supported).

use std::{io, path::Path};

use tauri::{AppHandle, WebviewWindow};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreviousFocus;

pub fn accessibility_granted() -> bool {
    false
}

pub fn configure_panel(_window: &WebviewWindow) {}

pub fn capture_focus() -> Option<PreviousFocus> {
    None
}

pub fn is_self_frontmost() -> bool {
    false
}

pub fn is_frontmost(_previous: PreviousFocus) -> bool {
    false
}

pub fn restore_focus(_app: &AppHandle, _previous: PreviousFocus) {}

pub fn open_path(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "opening items is not supported on this platform",
    ))
}

pub fn open_url(_url: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "opening links is not supported on this platform",
    ))
}

pub fn open_url_in(_url: &str, _browser: &crate::browsers::Browser) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "opening links is not supported on this platform",
    ))
}

pub fn show_folder(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "showing folders is not supported on this platform",
    ))
}

pub fn reveal_path(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "revealing items is not supported on this platform",
    ))
}

pub fn screen_saver_available() -> io::Result<()> {
    start_screen_saver()
}

pub fn start_screen_saver() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "starting the screen saver is not supported on this platform",
    ))
}
