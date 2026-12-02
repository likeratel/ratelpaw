//! Commands invoked by the web UI (see `CONTRACT.md`).
//!
//! Arguments that need validation arrive as raw JSON so a malformed value is
//! rejected with an `IpcError` rather than a bare deserialization string.
//! All commands are async: they run off the main thread, which window
//! creation and the main-thread waits in `panel` require.

use std::sync::Arc;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, Window};

use crate::{
    error::{IpcError, IpcResult, INVALID_ARGUMENT, INVALID_SETTINGS, OPEN_FAILED, UNKNOWN_RESULT},
    input_source::{self, InputSource},
    launcher::{
        action::{self, Action},
        bookmarks::Bookmarks,
        scripts::Scripts,
        usage::Usage,
        Registry, ResolveError, SearchRequest, SearchResponse, SearchUpdated,
    },
    panel::{self, FocusReturn},
    permission_window::{self, require_notice, Notice},
    platform, preferences,
    scripts::{LeftOut, ScriptOutput, MAX_ARGUMENT_CHARS},
    settings::{Settings, ShortcutAction},
    settings_window,
    shortcuts::ShortcutRegistry,
    state::AppState,
    window,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    settings: Settings,
    platform: &'static str,
    unavailable_shortcuts: Vec<ShortcutAction>,
    /// The settings file could not be used; `settings` are defaults until
    /// the user saves.
    settings_unreadable: bool,
    /// Known window management apps running now, whose shortcuts may
    /// overlap ratelpaw's window shortcuts.
    window_managers: Vec<&'static str>,
    /// The script folder in use (the settings' or the default).
    script_folder: String,
    /// The script folder is inside Downloads, a synced or a shared folder.
    script_folder_shared: bool,
    /// The folder used when the settings name none.
    default_script_folder: String,
    /// Entries of the script folder that were refused without being read
    /// (the first `MAX_LEFT_OUT`).
    scripts_left_out: Vec<LeftOut>,
    /// How many entries were refused in all.
    scripts_left_out_total: usize,
    /// Stored quicklinks left out at launch because they could not be
    /// used; zero once settings are saved.
    dropped_quicklinks: usize,
}

pub(crate) fn parse<T: DeserializeOwned>(
    value: Value,
    code: &'static str,
    what: &str,
) -> IpcResult<T> {
    serde_json::from_value(value).map_err(|error| IpcError::new(code, format!("{what}: {error}")))
}

/// Search and run belong to the panel; other windows have no reason to call them.
pub(crate) fn require_panel(window: &Window) -> IpcResult<()> {
    if panel::is_panel(window.label()) {
        Ok(())
    } else {
        Err(IpcError::new(
            INVALID_ARGUMENT,
            "Only the panel can search or run results.",
        ))
    }
}

fn parse_search_request(request: Value) -> IpcResult<SearchRequest> {
    let request: SearchRequest = parse(request, INVALID_ARGUMENT, "Invalid search")?;
    request
        .validate()
        .map_err(|reason| IpcError::new(INVALID_ARGUMENT, reason))?;
    Ok(request)
}

fn parse_id(id: Value) -> IpcResult<String> {
    match id {
        Value::String(id) => Ok(id),
        _ => Err(IpcError::new(
            INVALID_ARGUMENT,
            "A result id must be a string.",
        )),
    }
}

/// The panel's argument for a result: a string of at most
/// `MAX_ARGUMENT_CHARS` characters without control characters, or nothing.
fn parse_argument(argument: Option<Value>) -> IpcResult<Option<String>> {
    let text = match argument {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(text)) => text,
        Some(_) => {
            return Err(IpcError::new(
                INVALID_ARGUMENT,
                "An argument must be a string.",
            ))
        }
    };
    if text.chars().count() > MAX_ARGUMENT_CHARS || text.chars().any(char::is_control) {
        return Err(IpcError::new(
            INVALID_ARGUMENT,
            format!(
                "An argument must be at most {MAX_ARGUMENT_CHARS} characters without control characters."
            ),
        ));
    }
    Ok(Some(text))
}

fn resolve_error(error: ResolveError) -> IpcError {
    match error {
        ResolveError::Malformed(reason) => IpcError::new(INVALID_ARGUMENT, reason),
        ResolveError::Unknown => {
            IpcError::new(UNKNOWN_RESULT, "That result is no longer available.")
        }
        ResolveError::NotRevealable => {
            IpcError::new(INVALID_ARGUMENT, "That result has no folder to show.")
        }
    }
}

/// Persists the usage history off the async runtime; a failure only costs
/// ranking, so it is logged.
fn save_usage(usage: std::sync::Arc<Usage>) {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = usage.save() {
            log::warn!("The usage history could not be saved: {error}");
        }
    });
}

#[tauri::command]
pub async fn get_bootstrap(app: AppHandle) -> IpcResult<Bootstrap> {
    let state = app.state::<AppState>();
    let scripts = app.state::<Arc<Scripts>>();
    let (scripts_left_out, scripts_left_out_total) = scripts.left_out();
    Ok(Bootstrap {
        settings: state.settings(),
        platform: platform::name(),
        unavailable_shortcuts: app.state::<ShortcutRegistry>().unavailable(),
        settings_unreadable: !state.settings_trusted(),
        window_managers: window::running_window_managers(),
        script_folder: scripts.folder().to_string_lossy().into_owned(),
        script_folder_shared: scripts.folder_is_shared(),
        default_script_folder: scripts.default_folder().to_string_lossy().into_owned(),
        scripts_left_out,
        scripts_left_out_total,
        dropped_quicklinks: state.dropped_quicklinks(),
    })
}

#[tauri::command]
pub async fn search(app: AppHandle, window: Window, request: Value) -> IpcResult<SearchResponse> {
    require_panel(&window)?;
    let request = parse_search_request(request)?;
    let outcome = app
        .state::<Registry>()
        .search(
            &request.query,
            request.locale,
            request.sequence,
            request.scope,
        )
        .await;
    let complete = outcome.late.is_none();
    if let Some(late) = outcome.late {
        // Slow results (Spotlight) are fetched by searching again once they
        // are in, so every answer the UI gets is complete for what it shows.
        let app = app.clone();
        let query = request.query;
        tauri::async_runtime::spawn(async move {
            if late.arrived().await {
                if let Err(error) = app.emit_to(
                    panel::PANEL_LABEL,
                    panel::SEARCH_UPDATED,
                    SearchUpdated { query },
                ) {
                    log::error!("The panel could not be told about new results: {error}");
                }
            }
        });
    }
    Ok(SearchResponse {
        results: outcome.results,
        complete,
    })
}

#[tauri::command]
pub async fn run_result(
    app: AppHandle,
    window: Window,
    id: Value,
    argument: Option<Value>,
) -> IpcResult<Option<ScriptOutput>> {
    require_panel(&window)?;
    let id = parse_id(id)?;
    let argument = parse_argument(argument)?;
    let registry = app.state::<Registry>();
    let action = resolve_with(&registry, &id, argument)?;
    let focus = action.focus_after();
    // On failure the panel stays open so the UI can show the error.
    let output = action::execute(&app, &action).await?;
    if registry.record_use(&id) {
        save_usage(registry.usage());
    }
    if action.keeps_panel_open() || action.hides_panel_itself() {
        return Ok(output);
    }
    panel::hide(&app, focus).await?;
    Ok(output)
}

/// The action of an issued result, run with `argument`.
fn resolve_with(
    registry: &Registry,
    id: &str,
    argument: Option<String>,
) -> IpcResult<action::Action> {
    registry
        .resolve(id)
        .map_err(resolve_error)?
        .bind(argument)
        .map_err(|reason| IpcError::new(INVALID_ARGUMENT, reason))
}

#[tauri::command]
pub async fn reveal_result(app: AppHandle, window: Window, id: Value) -> IpcResult<()> {
    require_panel(&window)?;
    let id = parse_id(id)?;
    let action = app
        .state::<Registry>()
        .resolve_reveal(&id)
        .map_err(resolve_error)?;
    let focus = action.focus_after();
    action::execute(&app, &action).await?;
    panel::hide(&app, focus).await
}

#[tauri::command]
pub async fn hide_panel(app: AppHandle) -> IpcResult<()> {
    panel::hide(&app, FocusReturn::Restore).await
}

/// Only the settings window saves settings (and picks the script folder);
/// the panel and any other window have no reason to (and a compromised
/// panel must not be able to point the script folder elsewhere).
pub(crate) fn require_settings_window(window: &Window) -> IpcResult<()> {
    if window.label() == settings_window::SETTINGS_LABEL {
        Ok(())
    } else {
        Err(IpcError::new(
            INVALID_ARGUMENT,
            "Only the settings window can do this.",
        ))
    }
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, window: Window, settings: Value) -> IpcResult<Settings> {
    require_settings_window(&window)?;
    let settings: Settings = parse(settings, INVALID_SETTINGS, "Invalid settings")?;
    preferences::save(&app, settings).await
}

#[tauri::command]
pub async fn open_settings(app: AppHandle) -> IpcResult<()> {
    panel::hide(&app, FocusReturn::Keep).await?;
    settings_window::open(&app).await
}

/// The input sources the panel can switch to (`Settings.inputSource`).
#[tauri::command]
pub async fn list_input_sources(app: AppHandle, window: Window) -> IpcResult<Vec<InputSource>> {
    require_settings_window(&window)?;
    input_source::list(&app).await
}

/// The Accessibility notice: whether ratelpaw has the permission now
/// (always true where none is needed).
#[tauri::command]
pub async fn accessibility_status(window: Window) -> IpcResult<bool> {
    require_notice(&window, Notice::Accessibility)?;
    Ok(platform::accessibility_granted())
}

/// The Accessibility notice, at the user's request: macOS adds ratelpaw to
/// the list and System Settings opens at Privacy & Security › Accessibility.
/// macOS may also show its own Accessibility prompt on top (the request goes
/// through `AXIsProcessTrustedWithOptions`).
#[tauri::command]
pub async fn open_accessibility_settings(window: Window) -> IpcResult<()> {
    require_notice(&window, Notice::Accessibility)?;
    #[cfg(target_os = "macos")]
    {
        let opened = tauri::async_runtime::spawn_blocking(platform::request_accessibility).await;
        let failure = match opened {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(error)) => error.to_string(),
            Err(error) => error.to_string(),
        };
        log::error!("The Accessibility settings could not be opened: {failure}");
        Err(IpcError::new(
            OPEN_FAILED,
            "System Settings could not be opened.",
        ))
    }
    #[cfg(not(target_os = "macos"))]
    Err(IpcError::new(
        OPEN_FAILED,
        "This system needs no Accessibility permission.",
    ))
}

/// A permission notice closes itself (its Close button, or once the
/// permission is granted).
#[tauri::command]
pub async fn close_permission_window(window: Window) -> IpcResult<()> {
    permission_window::close(&window)
}

/// The bookmark access notice: reads the browsers' bookmark files again
/// now and answers whether macOS allows it (always true where nothing is
/// refused). Once it does, the bookmarks are searchable at once.
#[tauri::command]
pub async fn bookmark_access_status(app: AppHandle, window: Window) -> IpcResult<bool> {
    require_notice(&window, Notice::Bookmarks)?;
    let bookmarks = Arc::clone(app.state::<Arc<Bookmarks>>().inner());
    tauri::async_runtime::spawn_blocking(move || bookmarks.check_access())
        .await
        .map_err(|error| {
            log::error!("Bookmark access could not be checked: {error}");
            IpcError::new(OPEN_FAILED, "Bookmark access could not be checked.")
        })
}

/// The bookmark access notice, at the user's request: opens System
/// Settings at Privacy & Security › Full Disk Access.
#[tauri::command]
pub async fn open_full_disk_access_settings(window: Window) -> IpcResult<()> {
    require_notice(&window, Notice::Bookmarks)?;
    #[cfg(target_os = "macos")]
    {
        let opened =
            tauri::async_runtime::spawn_blocking(platform::open_full_disk_access_settings).await;
        let failure = match opened {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(error)) => error.to_string(),
            Err(error) => error.to_string(),
        };
        log::error!("The Full Disk Access settings could not be opened: {failure}");
        Err(IpcError::new(
            OPEN_FAILED,
            "System Settings could not be opened.",
        ))
    }
    #[cfg(not(target_os = "macos"))]
    Err(IpcError::new(
        OPEN_FAILED,
        "This system needs no Full Disk Access.",
    ))
}

/// The bookmark access notice, at the user's request: restarts RatelPaw
/// like the "Restart RatelPaw" command (macOS may apply Full Disk Access
/// only to a new process).
#[tauri::command]
pub async fn restart_app(app: AppHandle, window: Window) -> IpcResult<()> {
    require_notice(&window, Notice::Bookmarks)?;
    action::execute(&app, &Action::Restart).await.map(|_| ())
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) -> IpcResult<()> {
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::launcher::{
        action::Action, builtin::BuiltinCommands, Locale, SearchScope, MAX_QUERY_CHARS,
    };

    #[test]
    fn arguments_are_strings_of_bounded_length() {
        assert_eq!(parse_argument(None), Ok(None));
        assert_eq!(parse_argument(Some(Value::Null)), Ok(None));
        assert_eq!(
            parse_argument(Some(serde_json::json!("rust lang"))),
            Ok(Some("rust lang".into()))
        );
        assert_eq!(
            parse_argument(Some(serde_json::json!(""))),
            Ok(Some(String::new()))
        );
        let at_limit = "가".repeat(MAX_ARGUMENT_CHARS);
        assert!(parse_argument(Some(Value::String(at_limit))).is_ok());
        for bad in [
            serde_json::json!("a".repeat(MAX_ARGUMENT_CHARS + 1)),
            serde_json::json!("line\nbreak"),
            serde_json::json!("nul\u{0}"),
            serde_json::json!(5),
            serde_json::json!(["x"]),
        ] {
            assert_eq!(
                parse_argument(Some(bad.clone())).unwrap_err().code,
                INVALID_ARGUMENT,
                "{bad}"
            );
        }
    }

    #[tokio::test]
    async fn an_argument_is_refused_by_a_result_that_takes_none() {
        let registry = Registry::new(vec![Arc::new(BuiltinCommands)], Usage::in_memory()).unwrap();
        registry.search("", Locale::En, 1, SearchScope::Apps).await;
        let refused = resolve_with(&registry, "builtin:quit", Some("x".into())).unwrap_err();
        assert_eq!(refused.code, INVALID_ARGUMENT);
        assert_eq!(
            resolve_with(&registry, "builtin:quit", None),
            Ok(Action::Quit)
        );
    }

    #[test]
    fn malformed_settings_become_ipc_errors() {
        let error = parse::<Settings>(
            serde_json::json!({"version": 1}),
            INVALID_SETTINGS,
            "Invalid settings",
        )
        .unwrap_err();
        assert_eq!(error.code, INVALID_SETTINGS);
        assert!(error.message.starts_with("Invalid settings"));
    }

    #[test]
    fn search_requests_are_validated() {
        let ok = parse_search_request(
            serde_json::json!({"query": "set", "locale": "en", "sequence": 1, "scope": "apps"}),
        )
        .unwrap();
        assert_eq!(ok.query, "set");
        assert_eq!(ok.scope, SearchScope::Apps);
        let files = parse_search_request(
            serde_json::json!({"query": "set", "locale": "en", "sequence": 1, "scope": "files"}),
        );
        assert_eq!(files.unwrap().scope, SearchScope::Files);
        let too_long = parse_search_request(serde_json::json!({
            "query": "a".repeat(MAX_QUERY_CHARS + 1),
            "locale": "en",
            "sequence": 1,
            "scope": "apps"
        }));
        assert_eq!(too_long.unwrap_err().code, INVALID_ARGUMENT);
        let wrong_type = parse_search_request(
            serde_json::json!({"query": 5, "locale": "en", "sequence": 1, "scope": "apps"}),
        );
        assert_eq!(wrong_type.unwrap_err().code, INVALID_ARGUMENT);
        for sequence in [
            serde_json::json!(-1),
            serde_json::json!(1.5),
            serde_json::json!("1"),
        ] {
            let bad = parse_search_request(serde_json::json!({
                "query": "set", "locale": "en", "sequence": sequence, "scope": "apps"
            }));
            assert_eq!(bad.unwrap_err().code, INVALID_ARGUMENT);
        }
        let no_sequence = parse_search_request(
            serde_json::json!({"query": "set", "locale": "en", "scope": "apps"}),
        );
        assert_eq!(no_sequence.unwrap_err().code, INVALID_ARGUMENT);
        for scope in [serde_json::json!(null), serde_json::json!("everything")] {
            let bad = parse_search_request(serde_json::json!({
                "query": "set", "locale": "en", "sequence": 1, "scope": scope
            }));
            assert_eq!(bad.unwrap_err().code, INVALID_ARGUMENT);
        }
        let missing = parse_search_request(serde_json::json!("set"));
        assert_eq!(missing.unwrap_err().code, INVALID_ARGUMENT);
    }

    fn resolve(registry: &Registry, id: Value) -> IpcResult<Action> {
        registry.resolve(&parse_id(id)?).map_err(resolve_error)
    }

    #[tokio::test]
    async fn result_ids_are_resolved_or_rejected() {
        let registry = Registry::new(vec![Arc::new(BuiltinCommands)], Usage::in_memory()).unwrap();
        // Not shown by a search yet: unknown, even though it exists.
        let unshown = resolve(&registry, serde_json::json!("builtin:quit")).unwrap_err();
        assert_eq!(unshown.code, UNKNOWN_RESULT);
        registry.search("", Locale::En, 1, SearchScope::Apps).await;
        assert_eq!(
            resolve(&registry, serde_json::json!("builtin:quit")),
            Ok(Action::Quit)
        );
        let unknown = resolve(&registry, serde_json::json!("builtin:format-disk")).unwrap_err();
        assert_eq!(unknown.code, UNKNOWN_RESULT);
        let path = resolve(&registry, serde_json::json!("file:/bin/sh")).unwrap_err();
        assert_eq!(path.code, UNKNOWN_RESULT);
        let malformed = resolve(&registry, serde_json::json!("quit")).unwrap_err();
        assert_eq!(malformed.code, INVALID_ARGUMENT);
        let not_a_string = resolve(&registry, serde_json::json!(["builtin:quit"])).unwrap_err();
        assert_eq!(not_a_string.code, INVALID_ARGUMENT);
        let not_revealable = registry
            .resolve_reveal("builtin:quit")
            .map_err(resolve_error)
            .unwrap_err();
        assert_eq!(not_revealable.code, INVALID_ARGUMENT);
    }
}
