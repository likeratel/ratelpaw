//! The permission notices (macOS): small windows that say why ratelpaw
//! needs a permission, open System Settings at the user's request, and close
//! themselves once it is granted (the page asks the notice's status command
//! every second).
//!
//! - The Accessibility notice opens when a window shortcut or window
//!   command needs the Accessibility permission.
//! - The bookmark access notice opens when macOS refuses the browsers'
//!   bookmark files (Full Disk Access is off): once at launch
//!   (`open_bookmarks_at_launch`), or from the panel's "Allow bookmark
//!   access" row.
//!
//! Each notice has its own window, so both can be open at once.
//! `CONTRACT.md`, _Accessibility notice_ and _Bookmark access notice_.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window};

use crate::{
    error::{window_error, IpcError, IpcResult, INVALID_ARGUMENT},
    launcher::Locale,
    locale::Text,
    panel,
    state::AppState,
};

/// Logical pixels; the page is laid out for this size.
const PERMISSION_WIDTH: f64 = 420.0;
const PERMISSION_HEIGHT: f64 = 280.0;

/// Which notice.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notice {
    /// Window management needs Accessibility.
    Accessibility,
    /// Reading browser bookmarks needs Full Disk Access.
    Bookmarks,
}

impl Notice {
    const ALL: [Self; 2] = [Self::Accessibility, Self::Bookmarks];

    pub fn label(self) -> &'static str {
        match self {
            Self::Accessibility => "permission",
            Self::Bookmarks => "bookmark-access",
        }
    }

    fn url(self) -> &'static str {
        match self {
            Self::Accessibility => "index.html?view=permission",
            Self::Bookmarks => "index.html?view=permission&kind=bookmarks",
        }
    }

    fn title(self) -> Text {
        match self {
            Self::Accessibility => Text::PermissionTitle,
            Self::Bookmarks => Text::BookmarkAccessTitle,
        }
    }

    /// For logs and errors.
    fn name(self) -> &'static str {
        match self {
            Self::Accessibility => "The Accessibility notice",
            Self::Bookmarks => "The bookmark access notice",
        }
    }

    fn of_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|notice| notice.label() == label)
    }
}

/// Shows `notice` in front, creating it when needed. Must run on an async
/// task: creating a window waits for the main thread. Serialized, so two
/// quick presses create one notice and the second only shows it again.
pub async fn open(app: &AppHandle, notice: Notice) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _opening = state.permission_notice.lock().await;
    let window = match app.get_webview_window(notice.label()) {
        Some(window) => window,
        None => create(app, notice)?,
    };
    window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error(&format!("{} could not be shown", notice.name()), error))
}

/// The first bookmark read after launch was refused: opens the bookmark
/// access notice, unless the panel is on screen (the user is typing there;
/// the notice would take the focus). Then it is not opened automatically
/// during this run: the panel's "Allow bookmark access" row opens it.
pub async fn open_bookmarks_at_launch(app: &AppHandle) -> IpcResult<()> {
    if panel::is_visible(app) {
        log::info!("Bookmark access is blocked; the notice waits for the panel's row.");
        return Ok(());
    }
    log::info!("Bookmark access is blocked; opening the notice.");
    open(app, Notice::Bookmarks).await
}

fn create(app: &AppHandle, notice: Notice) -> IpcResult<WebviewWindow> {
    WebviewWindowBuilder::new(app, notice.label(), WebviewUrl::App(notice.url().into()))
        .title(notice.title().get(app.state::<AppState>().locale()))
        .inner_size(PERMISSION_WIDTH, PERMISSION_HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .center()
        .visible(false)
        .build()
        .map_err(|error| window_error(&format!("{} could not be created", notice.name()), error))
}

/// Closes the notice that `window` is.
pub fn close(window: &Window) -> IpcResult<()> {
    let notice = require_any_notice(window)?;
    window
        .close()
        .map_err(|error| window_error(&format!("{} could not be closed", notice.name()), error))
}

/// Titles the open notices in `locale` (after the language changed).
pub fn set_language(app: &AppHandle, locale: Locale) {
    for notice in Notice::ALL {
        let Some(window) = app.get_webview_window(notice.label()) else {
            continue;
        };
        if let Err(error) = window.set_title(notice.title().get(locale)) {
            log::warn!("{}'s title could not be changed: {error}", notice.name());
        }
    }
}

/// A notice's commands belong to that notice; other windows have no reason
/// to call them.
pub fn require_notice(window: &Window, notice: Notice) -> IpcResult<()> {
    if Notice::of_label(window.label()) == Some(notice) {
        Ok(())
    } else {
        Err(IpcError::new(
            INVALID_ARGUMENT,
            format!("Only {} can do this.", lowercase_first(notice.name())),
        ))
    }
}

/// Commands both notices use (closing itself): which notice `window` is.
pub fn require_any_notice(window: &Window) -> IpcResult<Notice> {
    Notice::of_label(window.label())
        .ok_or_else(|| IpcError::new(INVALID_ARGUMENT, "Only a permission notice can do this."))
}

/// "The Accessibility notice" → "the Accessibility notice".
fn lowercase_first(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_notices_may_use_their_commands() {
        assert_eq!(Notice::of_label("permission"), Some(Notice::Accessibility));
        assert_eq!(Notice::of_label("bookmark-access"), Some(Notice::Bookmarks));
        for other in [
            "panel",
            "settings",
            "",
            "Permission",
            "permission ",
            "bookmark-access ",
        ] {
            assert_eq!(Notice::of_label(other), None, "{other:?}");
        }
    }

    #[test]
    fn each_notice_has_its_own_window() {
        assert_ne!(Notice::Accessibility.label(), Notice::Bookmarks.label());
        assert_eq!(Notice::Accessibility.url(), "index.html?view=permission");
        assert_eq!(
            Notice::Bookmarks.url(),
            "index.html?view=permission&kind=bookmarks"
        );
        assert_eq!(
            lowercase_first(Notice::Bookmarks.name()),
            "the bookmark access notice"
        );
    }
}
