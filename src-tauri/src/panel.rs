//! The search panel: a borderless, always-on-top window centred on the
//! monitor under the cursor. It is created hidden at launch so it opens
//! instantly, and hides when it loses focus or the user presses Esc.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{
    App, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, PhysicalPosition,
    PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::{
    error::{window_error, IpcResult},
    geometry::{monitor_under, DesktopRect, DesktopSpace, MonitorFrame},
    input_source,
    launcher::Registry,
    platform::{self, PreviousFocus},
    state::AppState,
};

pub const PANEL_LABEL: &str = "panel";
pub const PANEL_SHOWN: &str = "panel-shown";
/// The panel is in front and switches to another mode.
pub const PANEL_MODE_REQUESTED: &str = "panel-mode-requested";
/// Late results for a query are ready; the panel searches it again.
pub const SEARCH_UPDATED: &str = "search-updated";
const PANEL_URL: &str = "index.html?view=panel";
const PANEL_TITLE: &str = "RatelPaw";
/// Logical pixels; the UI is laid out for this size.
pub const PANEL_WIDTH: f64 = 680.0;
pub const PANEL_HEIGHT: f64 = 440.0;
const DEFAULT_SCALE: f64 = 1.0;
/// Logical pixels; matches the page's `.panel` border radius (panel.css).
#[cfg(target_os = "macos")]
const PANEL_CORNER_RADIUS: f64 = 14.0;

/// What the panel shows. The panel searches with the scope of its mode
/// (`SearchScope`): the launcher everything but files, file mode files.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelMode {
    Launcher,
    Files,
    Clipboard,
}

/// The mode the panel shows, and since when.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShownMode {
    pub mode: PanelMode,
    pub since: Instant,
}

/// The clipboard shortcut pressed again this soon after clipboard history
/// opened is the same press arriving twice, not a request to close it.
const CLIPBOARD_REPEAT_GUARD: Duration = Duration::from_millis(500);

/// What a mode's shortcut does to the panel in front.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ShortcutOutcome {
    Switch,
    Hide,
    Stay,
}

fn shortcut_outcome(shown: ShownMode, wanted: PanelMode, now: Instant) -> ShortcutOutcome {
    if shown.mode != wanted {
        ShortcutOutcome::Switch
    } else if wanted == PanelMode::Clipboard
        && now.saturating_duration_since(shown.since) < CLIPBOARD_REPEAT_GUARD
    {
        ShortcutOutcome::Stay
    } else {
        ShortcutOutcome::Hide
    }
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

/// Whether the panel is on screen (with or without the focus).
pub fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window(PANEL_LABEL)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Whether the panel is shown and has the focus.
pub fn is_in_front(app: &AppHandle) -> bool {
    app.get_webview_window(PANEL_LABEL).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false)
    })
}

/// A mode's shortcut (the panel's, file search's or clipboard history's):
/// shows the panel in `mode`. When the panel is already in front, it
/// switches to `mode`, or hides if it shows `mode` already.
pub async fn toggle_mode(app: &AppHandle, mode: PanelMode) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    let window = window(app)?;
    let in_front = window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false);
    if !in_front {
        return show_window(app, &window, mode);
    }
    match shortcut_outcome(state.shown_mode(), mode, Instant::now()) {
        ShortcutOutcome::Switch => {
            switch_mode(app, mode);
            Ok(())
        }
        ShortcutOutcome::Hide => hide_window(app, &window, FocusReturn::Restore),
        ShortcutOutcome::Stay => Ok(()),
    }
}

/// Switches the panel on screen to `mode` (the launcher's "Clipboard
/// history" and "Search files" commands). Never hides it: Enter pressed
/// twice on the command asks for the mode twice. Serialized with the
/// shortcuts (`AppState::panel`), so the mode they read is current.
pub async fn request_mode(app: &AppHandle, mode: PanelMode) {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    if state.shown_mode().mode != mode {
        switch_mode(app, mode);
    }
}

/// Asks the panel to show `mode`; the core takes the panel to be in it
/// only once the request was sent. The caller holds `AppState::panel`.
fn switch_mode(app: &AppHandle, mode: PanelMode) {
    match app.emit_to(PANEL_LABEL, PANEL_MODE_REQUESTED, PanelModePayload { mode }) {
        Ok(()) => app.state::<AppState>().enter_panel_mode(mode),
        Err(error) => log::error!("The panel could not be asked to switch modes: {error}"),
    }
}

pub async fn show(app: &AppHandle) -> IpcResult<()> {
    let state = app.state::<AppState>();
    let _panel = state.panel.lock().await;
    let window = window(app)?;
    show_window(app, &window, PanelMode::Launcher)
}

/// Hides the panel to act on the app that was in front before it (arranging
/// its window), and gives that app the focus back. Returns it, or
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
    input_source::panel_hidden(app);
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
    let appearing = !window.is_visible().unwrap_or(false);
    if appearing {
        state.remember_focus(Some(previous));
        place_on_cursor_monitor(app, &window)?;
    }
    window
        .show()
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error("The panel could not be shown", error))?;
    if appearing {
        input_source::panel_shown(app);
    }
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
        return;
    }
    input_source::panel_hidden(app);
}

fn show_window(app: &AppHandle, window: &WebviewWindow, mode: PanelMode) -> IpcResult<()> {
    let appearing = !window.is_visible().unwrap_or(false);
    if appearing {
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
    app.state::<AppState>().enter_panel_mode(mode);
    // Sent first so the UI clears the previous query before it is visible.
    if let Err(error) = app.emit_to(PANEL_LABEL, PANEL_SHOWN, PanelModePayload { mode }) {
        log::error!("The panel could not be told it was shown: {error}");
    }
    window
        .show()
        .and_then(|()| window.set_focus())
        .map_err(|error| window_error("The panel could not be shown", error))?;
    if appearing {
        // After the panel has the focus, so the source applies to it.
        input_source::panel_shown(app);
    }
    Ok(())
}

fn hide_window(app: &AppHandle, window: &WebviewWindow, focus: FocusReturn) -> IpcResult<()> {
    window
        .hide()
        .map_err(|error| window_error("The panel could not be hidden", error))?;
    // Scheduled on the main thread before the focus goes back.
    input_source::panel_hidden(app);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(mode: PanelMode, now: Instant, ago_ms: u64) -> ShownMode {
        ShownMode {
            mode,
            since: now - Duration::from_millis(ago_ms),
        }
    }

    #[test]
    fn another_modes_shortcut_switches() {
        let now = Instant::now();
        for (from, to) in [
            (PanelMode::Launcher, PanelMode::Files),
            (PanelMode::Files, PanelMode::Launcher),
            (PanelMode::Files, PanelMode::Clipboard),
            (PanelMode::Clipboard, PanelMode::Files),
            (PanelMode::Clipboard, PanelMode::Launcher),
        ] {
            assert_eq!(
                shortcut_outcome(shown(from, now, 0), to, now),
                ShortcutOutcome::Switch,
                "{from:?} -> {to:?}"
            );
        }
    }

    #[test]
    fn the_same_modes_shortcut_hides() {
        let now = Instant::now();
        for mode in [PanelMode::Launcher, PanelMode::Files] {
            assert_eq!(
                shortcut_outcome(shown(mode, now, 0), mode, now),
                ShortcutOutcome::Hide,
                "{mode:?}"
            );
        }
        assert_eq!(
            shortcut_outcome(
                shown(PanelMode::Clipboard, now, 600),
                PanelMode::Clipboard,
                now
            ),
            ShortcutOutcome::Hide
        );
    }

    #[test]
    fn clipboard_history_ignores_a_press_right_after_it_opened() {
        let now = Instant::now();
        assert_eq!(
            shortcut_outcome(
                shown(PanelMode::Clipboard, now, 100),
                PanelMode::Clipboard,
                now
            ),
            ShortcutOutcome::Stay
        );
    }
}
