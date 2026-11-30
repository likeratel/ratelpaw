//! Finding the target window and changing its frame.
//!
//! Each backend exposes a `Target` (the app or window to arrange),
//! `target_of` (from the app in front before the panel opened),
//! `frontmost_target`, `displays`, `check` and `arrange`.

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
