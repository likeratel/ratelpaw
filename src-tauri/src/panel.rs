//! The search panel: a borderless, always-on-top window centred on the
//! monitor under the cursor. It is created hidden at launch so it opens
//! instantly, and hides when it loses focus or the user presses Esc.

use serde::Serialize;
use tauri::{
    App, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, PhysicalPosition,
    PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::{
    error::{window_error, IpcResult},
    geometry::{monitor_under, DesktopRect, DesktopSpace, MonitorFrame},
    launcher::Registry,
    platform::{self, PreviousFocus},
    state::AppState,
};

pub const PANEL_LABEL: &str = "panel";
pub const PANEL_SHOWN: &str = "panel-shown";
/// The panel is in front and should switch to a mode (or hide if it is in
/// that mode already).
pub const PANEL_MODE_REQUESTED: &str = "panel-mode-requested";
/// Late results for a query are ready; the panel searches it again.
pub const SEARCH_UPDATED: &str = "search-updated";
const PANEL_URL: &str = "index.html?view=panel";
const PANEL_TITLE: &str = "ratelpaw";
/// Logical pixels; the UI is laid out for this size.
pub const PANEL_WIDTH: f64 = 680.0;
pub const PANEL_HEIGHT: f64 = 440.0;
const DEFAULT_SCALE: f64 = 1.0;
/// Logical pixels; matches the page's `.panel` border radius (panel.css).
#[cfg(target_os = "macos")]
const PANEL_CORNER_RADIUS: f64 = 14.0;

/// What the panel shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelMode {
    Launcher,
    Clipboard,
}

/// Payload of `panel-shown` and `panel-mode-requested`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PanelModePayload {
    pub mode: PanelMode,
}

/// What to do with the app that was in front before the panel opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FocusReturn {
    /// Give it the focus back (Esc, toggling the shortcut).
    Restore,
    /// Leave focus alone: the user clicked elsewhere, or one of our own
    /// windows is about to take it.
    Keep,
}

/// Creates the hidden panel. Runs during setup, on the main thread.
pub fn create(app: &App) -> tauri::Result<()> {
    build(app.handle()).map(drop)
}

fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let builder = WebviewWindowBuilder::new(app, PANEL_LABEL, WebviewUrl::App(PANEL_URL.into()));
    // Native vibrancy behind the translucent page (macOS only; the page is
    // solid elsewhere). The transparent window already needs
    // `macOSPrivateApi`, so this adds no new trade-off.
    #[cfg(target_os = "macos")]
    let builder = builder.effects(
        tauri::window::EffectsBuilder::new()
            .effect(tauri::window::Effect::Popover)
            .state(tauri::window::EffectState::Active)
            .radius(PANEL_CORNER_RADIUS)
            .build(),
    );
    let window = builder
        .title(PANEL_TITLE)
        .inner_size(PANEL_WIDTH, PANEL_HEIGHT)
        .transparent(true)
        .decorations(false)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .visible(false)
        .focused(false)
        .build()?;
    platform::configure_panel(&window);
    Ok(window)
}

fn window(app: &AppHandle) -> IpcResult<WebviewWindow> {
    match app.get_webview_window(PANEL_LABEL) {
        Some(window) => Ok(window),
        None => build(app).map_err(|error| window_error("The panel could not be created", error)),
    }
}

pub fn is_panel(label: &str) -> bool {
    label == PANEL_LABEL
}

/// Whether the panel is shown and has the focus.
pub fn is_in_front(app: &AppHandle) -> bool {
    app.get_webview_window(PANEL_LABEL).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false)
    })
}

/// Shows the panel, or hides it when it is already in front.
pub async fn toggle(app: &AppHandle) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    let window = window(app)?;
    let in_front = window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false);
    if in_front {
        hide_window(app, &window, FocusReturn::Restore)
    } else {
        show_window(app, &window, PanelMode::Launcher)
    }
}

/// The clipboard history shortcut: shows the panel in clipboard mode. When
/// the panel is already in front, the UI decides: it switches to clipboard
/// history, or hides if it shows it already.
pub async fn toggle_clipboard(app: &AppHandle) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    let window = window(app)?;
    let in_front = window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false);
    if in_front {
        request_mode(app, PanelMode::Clipboard);
        Ok(())
    } else {
        show_window(app, &window, PanelMode::Clipboard)
    }
}

/// Asks the panel on screen to switch to `mode` (the launcher's "Clipboard
/// History" command).
pub fn request_mode(app: &AppHandle, mode: PanelMode) {
    if let Err(error) = app.emit_to(PANEL_LABEL, PANEL_MODE_REQUESTED, PanelModePayload { mode }) {
        log::error!("The panel could not be asked to switch modes: {error}");
    }
}

pub async fn show(app: &AppHandle) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    let window = window(app)?;
    show_window(app, &window, PanelMode::Launcher)
}

/// Hides the panel to act on the app that was in front before it (pasting,
/// arranging its window), and gives that app the focus back. Returns it, or
/// `None` (and leaves the panel open) when there is none.
pub async fn hide_returning_focus(app: &AppHandle) -> IpcResult<Option<PreviousFocus>> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return Ok(None);
    };
    if !state.has_previous_focus() {
        return Ok(None);
    }
    window
        .hide()
        .map_err(|error| window_error("The panel could not be hidden", error))?;
    let previous = state.take_focus();
    if let Some(previous) = previous {
        platform::restore_focus(app, previous);
    }
    Ok(previous)
}

/// An action after `hide_returning_focus` failed: shows the panel again as
/// it was (no `panel-shown`, so the UI keeps its view and shows why), with
/// `previous` again the app to return to. Only while ratelpaw or `previous`
/// is in front: if the user has moved on to another app, the panel does
/// not take the focus away, and `false` is returned.
pub async fn reshow_after_failure(app: &AppHandle, previous: PreviousFocus) -> IpcResult<bool> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    if !platform::is_self_frontmost() && !platform::is_frontmost(previous) {
        return Ok(false);
    }
    let window = window(app)?;
    if !window.is_visible().unwrap_or(false) {
        state.remember_focus(Some(previous));
        place_on_cursor_monitor(app, &window)?;
    }
    window
        .show()
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error("The panel could not be shown", error))?;
    Ok(true)
}

pub async fn hide(app: &AppHandle, focus: FocusReturn) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    match app.get_webview_window(PANEL_LABEL) {
        Some(window) => hide_window(app, &window, focus),
        None => Ok(()),
    }
}

/// Whether the panel is visible and has not been hidden since `opening`
/// (`AppState::panel_opening`) was read.
pub fn shows_opening(app: &AppHandle, opening: u64) -> bool {
    app.state::<AppState>().panel_opening() == opening
        && app
            .get_webview_window(PANEL_LABEL)
            .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Hides the panel only if it still shows the opening `opening`: work that
/// finished after the user closed or reopened the panel leaves it alone.
pub async fn hide_if_opening(app: &AppHandle, opening: u64, focus: FocusReturn) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    if !shows_opening(app, opening) {
        return Ok(());
    }
    match app.get_webview_window(PANEL_LABEL) {
        Some(window) => hide_window(app, &window, focus),
        None => Ok(()),
    }
}

/// The panel lost focus: the user is working elsewhere, so it just hides.
/// Called on the main thread from the window event handler.
pub fn hide_after_blur(app: &AppHandle, window: &tauri::Window) {
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    app.state::<AppState>().take_focus();
    if let Err(error) = window.hide() {
        log::error!("The panel could not be hidden after losing focus: {error}");
    }
}

fn show_window(app: &AppHandle, window: &WebviewWindow, mode: PanelMode) -> IpcResult<()> {
    if !window.is_visible().unwrap_or(false) {
        let state = app.state::<AppState>();
        state.count_panel_opening();
        state.remember_focus(platform::capture_focus());
        // Picks up apps installed since the index was built, and forgets
        // late search answers of the previous session.
        if let Some(registry) = app.try_state::<Registry>() {
            registry.panel_opened();
        }
        place_on_cursor_monitor(app, window)?;
    }
    // Sent first so the UI clears the previous query before it is visible.
    if let Err(error) = app.emit_to(PANEL_LABEL, PANEL_SHOWN, PanelModePayload { mode }) {
        log::error!("The panel could not be told it was shown: {error}");
    }
    window
        .show()
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error("The panel could not be shown", error))
}

fn hide_window(app: &AppHandle, window: &WebviewWindow, focus: FocusReturn) -> IpcResult<()> {
    window
        .hide()
        .map_err(|error| window_error("The panel could not be hidden", error))?;
    let previous = app.state::<AppState>().take_focus();
    if let (Some(previous), FocusReturn::Restore) = (previous, focus) {
        platform::restore_focus(app, previous);
    }
    Ok(())
}

fn frame_of(monitor: &Monitor) -> MonitorFrame {
    let position = monitor.position();
    let size = monitor.size();
    MonitorFrame {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        scale: monitor.scale_factor(),
    }
}

fn place_on_cursor_monitor(app: &AppHandle, window: &WebviewWindow) -> IpcResult<()> {
    let monitors = app
        .available_monitors()
        .map_err(|error| window_error("The displays could not be listed", error))?;
    let primary_scale = match app.primary_monitor() {
        Ok(Some(monitor)) => monitor.scale_factor(),
        Ok(None) => DEFAULT_SCALE,
        Err(error) => {
            log::warn!("The primary display could not be read: {error}");
            DEFAULT_SCALE
        }
    };
    let space = DesktopSpace::current(primary_scale);
    let rects: Vec<DesktopRect> = monitors
        .iter()
        .map(|monitor| space.rect(&frame_of(monitor)))
        .collect();
    let cursor = match app.cursor_position() {
        Ok(position) => Some(space.cursor(position.x, position.y)),
        Err(error) => {
            log::warn!("The cursor position could not be read: {error}");
            None
        }
    };
    let Some(index) = monitor_under(&rects, cursor) else {
        return Err(window_error(
            "No display is available",
            "empty monitor list",
        ));
    };
    let placed = rects[index].centered(PANEL_WIDTH, PANEL_HEIGHT);
    place(window, &placed)
}

/// macOS lays the desktop out in points; elsewhere physical pixels are exact.
fn place(window: &WebviewWindow, placed: &DesktopRect) -> IpcResult<()> {
    let result = if cfg!(target_os = "macos") {
        window
            .set_size(LogicalSize::new(placed.width, placed.height))
            .and_then(|()| window.set_position(LogicalPosition::new(placed.x, placed.y)))
    } else {
        // Whole pixels; the values were rounded by `centered`.
        let size = PhysicalSize::new(placed.width as u32, placed.height as u32);
        let position = PhysicalPosition::new(placed.x as i32, placed.y as i32);
        window
            .set_size(size)
            .and_then(|()| window.set_position(position))
    };
    result.map_err(|error| window_error("The panel could not be placed on the display", error))
}
