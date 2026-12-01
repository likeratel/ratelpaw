//! Platforms without window management (not supported).

use tauri::AppHandle;

use crate::{
    platform::PreviousFocus,
    window::{
        cycle::{LastArrangement, Repeat},
        layout::Display,
        WindowCommand, WindowError,
    },
};

/// No window is ever arranged here.
pub type WindowId = ();

#[derive(Clone, Copy, Debug)]
pub struct Target;

pub fn target_of(_previous: PreviousFocus) -> Target {
    Target
}

pub fn frontmost_target() -> Option<Target> {
    None
}

pub async fn displays(_app: &AppHandle) -> Result<Vec<Display>, WindowError> {
    Err(WindowError::NoDisplay)
}

pub fn check(
    _target: Target,
    _command: WindowCommand,
    _displays: &[Display],
) -> Result<(), WindowError> {
    Err(WindowError::NoWindow)
}

pub fn arrange(
    _target: Target,
    _command: WindowCommand,
    _displays: &[Display],
    _last: Option<&LastArrangement<WindowId>>,
    _repeat: Repeat,
) -> Result<LastArrangement<WindowId>, WindowError> {
    Err(WindowError::NoWindow)
}

pub fn running_bundle_ids() -> Vec<String> {
    Vec::new()
}
