//! Running core work off the main thread.
//!
//! Window changes wait for the main thread, so tray and shortcut handlers
//! (which run on it) hand their work to the async runtime through `dispatch`.

use std::future::Future;

use crate::error::IpcResult;

/// Runs `task` on the async runtime and logs a failure.
pub fn dispatch<F>(context: &'static str, task: F)
where
    F: Future<Output = IpcResult<()>> + Send + 'static,
{
    tauri::async_runtime::spawn(async move {
        if let Err(error) = task.await {
            log::error!("{context} failed: {error}");
        }
    });
}
