//! The Accessibility notice (macOS): a small window that opens when a window
//! shortcut or window command needs the Accessibility permission. It says
//! why, opens System Settings at the user's request, and closes itself once
//! the permission is granted (the page asks `accessibility_status`).
//! `CONTRACT.md`, _Accessibility notice_.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window};

use crate::{
    error::{window_error, IpcError, IpcResult, INVALID_ARGUMENT},
    launcher::Locale,
    locale::Text,
    state::AppState,
};

pub const PERMISSION_LABEL: &str = "permission";
const PERMISSION_URL: &str = "index.html?view=permission";
/// Logical pixels; the page is laid out for this size.
const PERMISSION_WIDTH: f64 = 420.0;
const PERMISSION_HEIGHT: f64 = 280.0;

/// Shows the notice in front, creating it when needed. Must run on an async
/// task: creating a window waits for the main thread. Serialized, so two
/// quick presses create one notice and the second only shows it again.
pub async fn open(app: &AppHandle) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _opening = state.permission_notice.lock().await;
    let window = match app.get_webview_window(PERMISSION_LABEL) {
        Some(window) => window,
        None => create(app)?,
    };
    window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error("The Accessibility notice could not be shown", error))
}

fn create(app: &AppHandle) -> IpcResult<WebviewWindow> {
    WebviewWindowBuilder::new(
        app,
        PERMISSION_LABEL,
        WebviewUrl::App(PERMISSION_URL.into()),
    )
    .title(Text::PermissionTitle.get(app.state::<AppState>().locale()))
    .inner_size(PERMISSION_WIDTH, PERMISSION_HEIGHT)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .center()
    .visible(false)
    .build()
    .map_err(|error| window_error("The Accessibility notice could not be created", error))
}

/// Closes the notice, if it is open.
pub fn close(app: &AppHandle) -> IpcResult<()> {
    match app.get_webview_window(PERMISSION_LABEL) {
        Some(window) => window
            .close()
            .map_err(|error| window_error("The Accessibility notice could not be closed", error)),
        None => Ok(()),
    }
}

/// Titles the open notice in `locale` (after the language changed).
pub fn set_language(app: &AppHandle, locale: Locale) {
    let Some(window) = app.get_webview_window(PERMISSION_LABEL) else {
        return;
    };
    if let Err(error) = window.set_title(Text::PermissionTitle.get(locale)) {
        log::warn!("The Accessibility notice's title could not be changed: {error}");
    }
}

/// The notice's commands belong to the notice; other windows have no reason
/// to call them.
pub fn require_permission_window(window: &Window) -> IpcResult<()> {
    if is_permission_window(window.label()) {
        Ok(())
    } else {
        Err(IpcError::new(
            INVALID_ARGUMENT,
            "Only the Accessibility notice can do this.",
        ))
    }
}

fn is_permission_window(label: &str) -> bool {
    label == PERMISSION_LABEL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_notice_may_use_its_commands() {
        assert!(is_permission_window(PERMISSION_LABEL));
        for other in ["panel", "settings", "", "Permission", "permission "] {
            assert!(!is_permission_window(other), "{other:?}");
        }
    }
}
