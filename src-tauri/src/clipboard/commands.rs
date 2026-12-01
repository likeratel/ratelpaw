//! Clipboard history commands (see `CONTRACT.md`, _Clipboard history_).
//!
//! Every side effect on the clipboard or on other apps happens here: putting
//! an item back on the clipboard and pasting it into the previous app, and
//! asking for the Accessibility permission. Ids must come from a recent
//! `clipboard_list` (`ClipboardHistory` checks), and arguments arrive as raw
//! JSON so they are validated here.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, Window};

use super::{ClipboardHistory, ClipboardItem, HistoryError};
use crate::{
    commands::{parse, require_panel},
    error::{
        IpcError, IpcResult, CLIPBOARD_FAILED, CLIPBOARD_UNAVAILABLE, INVALID_ARGUMENT,
        UNKNOWN_RESULT,
    },
    launcher::MAX_QUERY_CHARS,
    panel::{self, FocusReturn},
    platform::{self, PreviousFocus},
    preferences,
    settings::Settings,
    settings_window,
};

/// How long the previous app may take to come back to the front before a
/// paste is given up (the item stays on the clipboard).
const FOCUS_WAIT: Duration = Duration::from_millis(1000);
const FOCUS_POLL: Duration = Duration::from_millis(15);
/// Lets the app that just came to the front settle its key window, so the
/// keystroke reaches the field the user was typing in.
const PASTE_SETTLE: Duration = Duration::from_millis(60);

/// `clipboard_list` argument.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClipboardQuery {
    pub query: String,
}

/// `clipboard_list` answer (`ClipboardPage` in `CONTRACT.md`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPage {
    pub items: Vec<ClipboardItem>,
    /// Whether new copies are being recorded (false while paused).
    pub recording: bool,
    /// Whether ⏎ can paste into the previous app (macOS: Accessibility).
    pub paste_allowed: bool,
}

/// Why an item was only copied.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotPasted {
    /// macOS: ratelpaw may not send keystrokes (Accessibility).
    Accessibility,
    /// No app was in front before the panel opened.
    NoTarget,
    /// Pasting failed after the panel was hidden: the previous app did not
    /// come back to the front, or the keystroke could not be sent.
    PasteFailed,
}

/// `clipboard_paste` answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PasteOutcome {
    pub pasted: bool,
    pub reason: Option<NotPasted>,
}

impl PasteOutcome {
    const PASTED: Self = Self {
        pasted: true,
        reason: None,
    };

    fn copied(reason: NotPasted) -> Self {
        Self {
            pasted: false,
            reason: Some(reason),
        }
    }
}

fn history_error(error: HistoryError) -> IpcError {
    match error {
        HistoryError::Malformed(reason) => IpcError::new(INVALID_ARGUMENT, reason),
        HistoryError::Unknown => IpcError::new(
            UNKNOWN_RESULT,
            "That clipboard item is no longer available.",
        ),
        HistoryError::Unavailable => IpcError::new(
            CLIPBOARD_UNAVAILABLE,
            "Clipboard history could not be opened.",
        ),
        HistoryError::Storage => IpcError::new(
            CLIPBOARD_FAILED,
            "Clipboard history could not be read or changed.",
        ),
        HistoryError::Write => IpcError::new(
            CLIPBOARD_FAILED,
            "The item could not be put on the clipboard.",
        ),
    }
}

fn parse_query(request: Value) -> IpcResult<ClipboardQuery> {
    let request: ClipboardQuery = parse(request, INVALID_ARGUMENT, "Invalid clipboard search")?;
    if request.query.chars().count() > MAX_QUERY_CHARS {
        return Err(IpcError::new(
            INVALID_ARGUMENT,
            format!("The query is longer than {MAX_QUERY_CHARS} characters."),
        ));
    }
    Ok(request)
}

/// The id as a string; its form is checked by `ClipboardHistory`.
fn parse_id(id: Value) -> IpcResult<String> {
    match id {
        Value::String(id) => Ok(id),
        _ => Err(IpcError::new(
            INVALID_ARGUMENT,
            "A clipboard id must be a string.",
        )),
    }
}

fn history(app: &AppHandle) -> Arc<ClipboardHistory> {
    Arc::clone(&app.state::<Arc<ClipboardHistory>>())
}

/// Runs history work (SQLite, the clipboard) off the async runtime.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, HistoryError> + Send + 'static,
) -> IpcResult<T> {
    match tauri::async_runtime::spawn_blocking(work).await {
        Ok(result) => result.map_err(history_error),
        Err(error) => {
            log::error!("Clipboard work failed: {error}");
            Err(history_error(HistoryError::Storage))
        }
    }
}

#[tauri::command]
pub async fn clipboard_list(
    app: AppHandle,
    window: Window,
    request: Value,
) -> IpcResult<ClipboardPage> {
    require_panel(&window)?;
    let request = parse_query(request)?;
    let history = history(&app);
    let recording = history.recording();
    let items = blocking(move || history.list(&request.query)).await?;
    Ok(ClipboardPage {
        items,
        recording,
        paste_allowed: super::paste_permitted(),
    })
}

/// Waits for the previous app to be in front, then presses the paste keys.
fn paste_into(previous: PreviousFocus) -> Result<(), String> {
    let deadline = Instant::now() + FOCUS_WAIT;
    while !platform::is_frontmost(previous) {
        if Instant::now() >= deadline {
            return Err("the previous app did not come back to the front".into());
        }
        std::thread::sleep(FOCUS_POLL);
    }
    std::thread::sleep(PASTE_SETTLE);
    // The user may have switched apps while waiting; the keys must not
    // land somewhere else.
    if !platform::is_frontmost(previous) {
        return Err("another app came to the front before pasting".into());
    }
    super::synthesize_paste().map_err(|error| error.to_string())
}

/// Puts the item on the clipboard, hides the panel giving the previous app
/// the focus back, and presses ⌘V / Ctrl+V. Once the item is on the
/// clipboard the panel closes whatever happens: without the permission or an
/// app to paste into, or when pasting fails, the item is only copied and the
/// answer says why. If copying fails (usually nothing was copied; rarely
/// the clipboard was written but the history could not be updated), the error is
/// logged and returned, and the panel stays open to show it.
#[tauri::command]
pub async fn clipboard_paste(app: AppHandle, window: Window, id: Value) -> IpcResult<PasteOutcome> {
    require_panel(&window)?;
    let id = parse_id(id)?;
    let history = history(&app);
    if let Err(error) = blocking(move || history.copy(&id)).await {
        log::error!(
            "A clipboard item could not be put back on the clipboard: {}",
            error.message
        );
        return Err(error);
    }
    if !super::paste_permitted() {
        log::info!("A clipboard item was only copied: Accessibility is not granted.");
        close_panel(&app).await;
        return Ok(PasteOutcome::copied(NotPasted::Accessibility));
    }
    let previous = match panel::hide_returning_focus(&app).await {
        Ok(Some(previous)) => previous,
        Ok(None) => {
            log::info!("A clipboard item was only copied: no app was in front.");
            close_panel(&app).await;
            return Ok(PasteOutcome::copied(NotPasted::NoTarget));
        }
        Err(error) => {
            log::error!(
                "The panel could not be hidden to paste; the item was only copied: {}",
                error.message
            );
            close_panel(&app).await;
            return Ok(PasteOutcome::copied(NotPasted::PasteFailed));
        }
    };
    let pasted = tauri::async_runtime::spawn_blocking(move || paste_into(previous))
        .await
        .unwrap_or_else(|error| Err(error.to_string()));
    match pasted {
        Ok(()) => Ok(PasteOutcome::PASTED),
        Err(reason) => {
            log::warn!("A clipboard item was copied but not pasted: {reason}");
            Ok(PasteOutcome::copied(NotPasted::PasteFailed))
        }
    }
}

/// Hides the panel after an item was only copied (best effort); a failure
/// is only logged, since the answer already says what happened to the item.
async fn close_panel(app: &AppHandle) {
    if let Err(error) = panel::hide(app, FocusReturn::Restore).await {
        log::error!(
            "The panel could not be hidden after copying: {}",
            error.message
        );
    }
}

#[tauri::command]
pub async fn clipboard_delete(app: AppHandle, window: Window, id: Value) -> IpcResult<()> {
    require_panel(&window)?;
    let id = parse_id(id)?;
    let history = history(&app);
    blocking(move || history.delete(&id)).await
}

/// The windows that may clear the history, each after asking the user.
fn may_clear(label: &str) -> bool {
    panel::is_panel(label) || label == settings_window::SETTINGS_LABEL
}

/// From the panel (after its own confirmation) or the settings window
/// (after its own).
#[tauri::command]
pub async fn clipboard_clear(app: AppHandle, window: Window) -> IpcResult<()> {
    if !may_clear(window.label()) {
        return Err(IpcError::new(
            INVALID_ARGUMENT,
            "Only the panel or the settings window can clear clipboard history.",
        ));
    }
    let history = history(&app);
    blocking(move || history.clear()).await
}

/// Pauses or resumes recording, changing no other setting.
#[tauri::command]
pub async fn set_clipboard_recording(app: AppHandle, enabled: Value) -> IpcResult<Settings> {
    let Value::Bool(enabled) = enabled else {
        return Err(IpcError::new(
            INVALID_ARGUMENT,
            "Recording must be on or off.",
        ));
    };
    preferences::set_clipboard_recording(&app, enabled).await
}

/// At the user's request only: hides the panel (System Settings takes the
/// focus) and asks macOS for the Accessibility permission.
#[tauri::command]
pub async fn request_paste_permission(app: AppHandle, window: Window) -> IpcResult<()> {
    require_panel(&window)?;
    panel::hide(&app, FocusReturn::Keep).await?;
    let requested = tauri::async_runtime::spawn_blocking(super::request_paste_permission).await;
    match requested {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(permission_error(error)),
        Err(error) => Err(permission_error(error)),
    }
}

fn permission_error(error: impl std::fmt::Display) -> IpcError {
    log::error!("The Accessibility settings could not be opened: {error}");
    IpcError::new(
        CLIPBOARD_FAILED,
        "The Accessibility settings could not be opened.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_panel_and_settings_may_clear_the_history() {
        assert!(may_clear(panel::PANEL_LABEL));
        assert!(may_clear(settings_window::SETTINGS_LABEL));
        for other in ["main", "", "Settings", "panel-2", "settings "] {
            assert!(!may_clear(other), "{other:?}");
        }
    }

    #[test]
    fn queries_are_validated() {
        assert_eq!(
            parse_query(serde_json::json!({ "query": "abc" }))
                .unwrap()
                .query,
            "abc"
        );
        for bad in [
            serde_json::json!({ "query": "a".repeat(MAX_QUERY_CHARS + 1) }),
            serde_json::json!({ "query": 5 }),
            serde_json::json!({ "query": "a", "limit": 1000 }),
            serde_json::json!({}),
            serde_json::json!("abc"),
        ] {
            assert_eq!(parse_query(bad).unwrap_err().code, INVALID_ARGUMENT);
        }
    }

    #[test]
    fn ids_must_be_strings_the_history_issued() {
        assert_eq!(
            parse_id(serde_json::json!(5)).unwrap_err().code,
            INVALID_ARGUMENT
        );
        assert_eq!(parse_id(serde_json::json!("5")).unwrap(), "5");
        let (_, history) = super::super::testing::history(Default::default());
        let unknown = history.copy("5").map_err(history_error).unwrap_err();
        assert_eq!(unknown.code, UNKNOWN_RESULT);
        let malformed = history
            .copy("/etc/passwd")
            .map_err(history_error)
            .unwrap_err();
        assert_eq!(malformed.code, INVALID_ARGUMENT);
    }

    #[test]
    fn outcomes_serialize_like_the_contract() {
        assert_eq!(
            serde_json::to_value(PasteOutcome::PASTED).unwrap(),
            serde_json::json!({ "pasted": true, "reason": null })
        );
        assert_eq!(
            serde_json::to_value(PasteOutcome::copied(NotPasted::NoTarget)).unwrap(),
            serde_json::json!({ "pasted": false, "reason": "noTarget" })
        );
        assert_eq!(
            serde_json::to_value(PasteOutcome::copied(NotPasted::PasteFailed)).unwrap(),
            serde_json::json!({ "pasted": false, "reason": "pasteFailed" })
        );
        let page = ClipboardPage {
            items: Vec::new(),
            recording: true,
            paste_allowed: false,
        };
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            serde_json::json!({ "items": [], "recording": true, "pasteAllowed": false })
        );
    }

    #[test]
    fn errors_never_carry_detail() {
        for error in [
            HistoryError::Unknown,
            HistoryError::Unavailable,
            HistoryError::Storage,
            HistoryError::Write,
        ] {
            let ipc = history_error(error);
            assert!(!ipc.message.contains('/'), "{}", ipc.message);
        }
    }
}
