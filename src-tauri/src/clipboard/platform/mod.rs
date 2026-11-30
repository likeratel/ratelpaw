//! The system clipboard, the frontmost app and synthesized paste keys.
//!
//! Each backend exposes `system()` (a `ClipboardSystem`), `paste_permitted`,
//! `request_paste_permission` and `synthesize_paste`.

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
