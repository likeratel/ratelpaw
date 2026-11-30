use serde::Serialize;

/// Rejected value of every command, as described in `CONTRACT.md`.
///
/// `message` is shown to the user, so it never carries paths, OS error text or
/// other internal detail. Internal detail goes to the log at the failure site.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IpcError {
    pub code: &'static str,
    pub message: String,
}

pub const INVALID_SETTINGS: &str = "invalid_settings";
pub const INVALID_ARGUMENT: &str = "invalid_argument";
pub const UNKNOWN_RESULT: &str = "unknown_result";
pub const SHORTCUT_UNAVAILABLE: &str = "shortcut_unavailable";
pub const SETTINGS_SAVE_FAILED: &str = "settings_save_failed";
pub const AUTOSTART_FAILED: &str = "autostart_failed";
pub const WINDOW_FAILED: &str = "window_failed";
pub const OPEN_FAILED: &str = "open_failed";
pub const CLIPBOARD_UNAVAILABLE: &str = "clipboard_unavailable";
pub const CLIPBOARD_FAILED: &str = "clipboard_failed";
/// macOS: the Accessibility permission is missing (window commands).
pub const ACCESSIBILITY_REQUIRED: &str = "accessibility_required";
pub const WINDOW_COMMAND_FAILED: &str = "window_command_failed";
/// A window command failed after the panel had closed for it, and the user
/// had moved on, so the panel stayed closed.
pub const WINDOW_MISSED: &str = "window_missed";
/// A script could not run, or a silent script failed or timed out.
pub const SCRIPT_FAILED: &str = "script_failed";
/// A silent script failed after the panel had been closed or reopened.
pub const SCRIPT_MISSED: &str = "script_missed";
/// The script is still running from an earlier run.
pub const SCRIPT_RUNNING: &str = "script_running";

impl IpcError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for IpcError {}

pub type IpcResult<T> = Result<T, IpcError>;

/// Logs `detail` and returns a window error with a user-safe message.
pub fn window_error(context: &str, detail: impl std::fmt::Display) -> IpcError {
    log::error!("{context}: {detail}");
    IpcError::new(WINDOW_FAILED, format!("{context}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_and_message() {
        let error = IpcError::new(UNKNOWN_RESULT, "That result is no longer available.");
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "code": "unknown_result",
                "message": "That result is no longer available."
            })
        );
    }

    #[test]
    fn window_errors_keep_detail_out_of_the_message() {
        let error = window_error("The panel could not be shown", "/private/path: denied");
        assert_eq!(error.code, WINDOW_FAILED);
        assert_eq!(error.message, "The panel could not be shown.");
    }
}
