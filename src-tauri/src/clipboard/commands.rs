//! Clipboard history commands (see `CONTRACT.md`, _Clipboard history_).
//!
//! Every side effect on the clipboard happens here: putting an item back on
//! the clipboard so the user can paste it wherever they want (ratelpaw never
//! pastes by itself). Ids must come from a recent
//! `clipboard_list` (`ClipboardHistory` checks), and arguments arrive as raw
//! JSON so they are validated here.

use std::sync::Arc;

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
    preferences,
    settings::Settings,
    settings_window,
};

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
    Ok(ClipboardPage { items, recording })
}

/// Puts the item on the clipboard and closes the panel, giving the previous
/// app the focus back; nothing is pasted, so the user pastes it wherever they
/// want. If copying fails (usually nothing was copied; rarely the clipboard
/// was written but the history could not be updated), the error is logged and
/// returned, and the panel stays open to show it.
#[tauri::command]
pub async fn clipboard_copy(app: AppHandle, window: Window, id: Value) -> IpcResult<()> {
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
    close_panel(&app).await;
    Ok(())
}

/// Hides the panel after an item was copied (best effort); a failure is only
/// logged, since the item is already on the clipboard.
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
    fn pages_serialize_like_the_contract() {
        let page = ClipboardPage {
            items: Vec::new(),
            recording: true,
        };
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            serde_json::json!({ "items": [], "recording": true })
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
