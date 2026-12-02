//! The on-demand settings window.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::{
    error::{window_error, IpcResult},
    launcher::Locale,
    locale::Text,
    state::AppState,
};

pub const SETTINGS_LABEL: &str = "settings";
const SETTINGS_URL: &str = "index.html?view=settings";
const SETTINGS_WIDTH: f64 = 820.0;
const SETTINGS_HEIGHT: f64 = 640.0;
const SETTINGS_MIN_WIDTH: f64 = 680.0;
const SETTINGS_MIN_HEIGHT: f64 = 480.0;

/// Shows the settings window in front, creating it when needed. Must run on
/// an async task: creating a window waits for the main thread.
pub async fn open(app: &AppHandle) -> IpcResult<()> {
    let window = match app.get_webview_window(SETTINGS_LABEL) {
        Some(window) => window,
        None => create(app)?,
    };
    window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error("The settings window could not be shown", error))
}

fn create(app: &AppHandle) -> IpcResult<WebviewWindow> {
    WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App(SETTINGS_URL.into()))
        .title(Text::SettingsTitle.get(app.state::<AppState>().locale()))
        .inner_size(SETTINGS_WIDTH, SETTINGS_HEIGHT)
        .min_inner_size(SETTINGS_MIN_WIDTH, SETTINGS_MIN_HEIGHT)
        .center()
        .visible(false)
        .build()
        .map_err(|error| window_error("The settings window could not be created", error))
}

/// Titles the open settings window in `locale` (after the language changed).
pub fn set_language(app: &AppHandle, locale: Locale) {
    let Some(window) = app.get_webview_window(SETTINGS_LABEL) else {
        return;
    };
    if let Err(error) = window.set_title(Text::SettingsTitle.get(locale)) {
        log::warn!("The settings window's title could not be changed: {error}");
    }
}
