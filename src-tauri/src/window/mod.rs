//! Window management: snapping the front window to halves, quarters and
//! thirds, maximizing, centring and moving it to the next or previous
//! display
//! (`CONTRACT.md`, _Window management_).
//!
//! `layout` computes frames and `cycle` decides when a half's shortcut
//! pressed again changes its size (both pure, tested). `platform` finds the target
//! window and reads or sets its frame through the Accessibility API (macOS)
//! or Win32 (Windows). `apply` drives the native window through the same
//! steps on both, so the handling of minimum sizes and size steps is tested
//! with a fake window.
//!
//! Two ways in:
//! - From the panel (`run_from_panel`, a launcher command): the window is
//!   the focused one of the app that was in front before the panel opened.
//!   What can be checked is checked while the panel is still open, so the
//!   error shows there; then the panel hides, that app gets the focus back
//!   and the frame is applied. A failure after that brings the panel back
//!   with the error, unless the user has moved on to another app.
//! - From a global shortcut (`run_from_shortcut`): the focused window of the
//!   frontmost app. A failure opens the panel with the error, since there is
//!   nowhere else to show it.
//!
//! Either way, a missing Accessibility permission (macOS) hides the panel
//! and opens the Accessibility notice instead (`permission_window`), which
//! explains how to grant it.
//!
//! Arrangements run one at a time (`WindowMemory::turn`), and the last one
//! is remembered for `cycle`.

pub mod cycle;
pub mod layout;
mod platform;

use std::sync::{Mutex, MutexGuard};

use tauri::{async_runtime::Mutex as AsyncMutex, AppHandle, Emitter, Manager};

use self::cycle::{LastArrangement, Repeat};
pub use self::layout::WindowCommand;
use self::layout::{Display, LayoutError, Rect, Share};
use crate::{
    error::{IpcError, IpcResult, ACCESSIBILITY_REQUIRED, WINDOW_COMMAND_FAILED, WINDOW_MISSED},
    panel::{self, FocusReturn, PANEL_LABEL},
    permission_window,
    platform::{self as system, PreviousFocus},
    state::AppState,
};

/// Event sent to the panel when a window command started by a shortcut
/// failed (`IpcError` payload).
pub const WINDOW_COMMAND_FAILED_EVENT: &str = "window-command-failed";

/// How long the previous app may take to come back to the front before the
/// frame is applied anyway (the target window is known by then).
const FOCUS_WAIT: std::time::Duration = std::time::Duration::from_millis(500);
const FOCUS_POLL: std::time::Duration = std::time::Duration::from_millis(15);
/// A frame within this distance of another counts as the same (points or
/// pixels).
const FRAME_TOLERANCE: f64 = 1.0;

/// Why a window could not be arranged. Messages are safe to show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowError {
    /// macOS: ratelpaw does not have the Accessibility permission.
    NotPermitted,
    /// No app was in front, or it has no focused window.
    NoWindow,
    FullScreen,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Minimized,
    /// A dialog, sheet or other window that is not a normal window.
    Dialog,
    /// The window's position cannot be set.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Unmovable,
    /// The preset resizes, and the window's size cannot be set.
    NotResizable,
    /// The app did not answer in time (macOS messaging timeout, or Windows
    /// reports its window as hung).
    NotResponding,
    NoDisplay,
    OnlyOneDisplay,
    /// The system refused the change (Windows: a window of an app running
    /// as administrator).
    #[cfg_attr(not(windows), allow(dead_code))]
    Refused,
    /// Setting the frame failed, or the window stayed where it was.
    Failed,
}

impl From<LayoutError> for WindowError {
    fn from(error: LayoutError) -> Self {
        match error {
            LayoutError::NoDisplay => Self::NoDisplay,
            LayoutError::OnlyOneDisplay => Self::OnlyOneDisplay,
            LayoutError::NotResizable => Self::NotResizable,
        }
    }
}

impl WindowError {
    fn message(self) -> &'static str {
        match self {
            Self::NotPermitted => {
                "RatelPaw needs the Accessibility permission to move windows."
            }
            Self::NoWindow => "There is no window to arrange.",
            Self::FullScreen => "A full-screen window can't be arranged.",
            Self::Minimized => "A minimized window can't be arranged.",
            Self::Dialog => "Dialogs and sheets can't be arranged.",
            Self::Unmovable => "This window can't be moved.",
            Self::NotResizable => "This window can't be resized.",
            Self::NotResponding => "The app didn't respond.",
            Self::NoDisplay => "No display was found.",
            Self::OnlyOneDisplay => "There is no other display.",
            Self::Refused => {
                "Windows refused to move this window. Apps running as administrator can't be arranged."
            }
            Self::Failed => "The window couldn't be moved.",
        }
    }

    pub fn to_ipc(self) -> IpcError {
        let code = match self {
            Self::NotPermitted => ACCESSIBILITY_REQUIRED,
            _ => WINDOW_COMMAND_FAILED,
        };
        IpcError::new(code, self.message())
    }
}

/// A window as the platform exposes it, in global top-left coordinates.
pub(crate) trait NativeWindow {
    /// Tells this window from others, to recognize a repeated shortcut
    /// (`cycle`).
    type Id: Copy + PartialEq;
    fn id(&self) -> Self::Id;
    /// The visible frame.
    fn frame(&self) -> Result<Rect, WindowError>;
    fn resizable(&self) -> bool;
    /// A dialog (macOS subrole `AXDialog`, Windows class `#32770`): only
    /// `WindowCommand::suits_dialogs` presets apply, Center and Next and
    /// Previous Display. The display moves keep the size relative to the
    /// visible area, so
    /// a resizable dialog may grow or shrink on a display of another size;
    /// halves and maximize are refused.
    fn is_dialog(&self) -> bool {
        false
    }
    fn set_position(&self, x: f64, y: f64) -> Result<(), WindowError>;
    fn set_size(&self, width: f64, height: f64) -> Result<(), WindowError>;
}

/// Reads the window's frame, refusing one that is not finite or has no
/// size (an app can report anything), so nothing below computes with it.
fn usable_frame(window: &impl NativeWindow) -> Result<Rect, WindowError> {
    let frame = window.frame()?;
    if frame.is_usable() {
        Ok(frame)
    } else {
        log::warn!("The window reported an unusable frame.");
        Err(WindowError::Failed)
    }
}

/// Checks that `command` can be applied to `window` without changing it.
pub(crate) fn check(
    window: &impl NativeWindow,
    command: WindowCommand,
    displays: &[Display],
) -> Result<(), WindowError> {
    allowed(window, command)?;
    let frame = usable_frame(window)?;
    layout::plan(command, frame, displays, window.resizable())?;
    Ok(())
}

fn allowed(window: &impl NativeWindow, command: WindowCommand) -> Result<(), WindowError> {
    if window.is_dialog() && !command.suits_dialogs() {
        return Err(WindowError::Dialog);
    }
    Ok(())
}

/// The window's frame now, and the size `command` gives it after `last`
/// (`cycle::share_for`). Then applies it and returns what to remember.
pub(crate) fn arrange<W: NativeWindow>(
    window: &W,
    command: WindowCommand,
    displays: &[Display],
    last: Option<&LastArrangement<W::Id>>,
    repeat: Repeat,
) -> Result<LastArrangement<W::Id>, WindowError> {
    let id = window.id();
    let frame = usable_frame(window)?;
    let share = cycle::share_for(last, &id, command, &frame, repeat);
    let placed = apply_with(window, command, share, displays)?;
    Ok(LastArrangement {
        window: id,
        command,
        share,
        frame: placed,
    })
}

/// `apply_with` at the first size.
#[cfg(test)]
pub(crate) fn apply(
    window: &impl NativeWindow,
    command: WindowCommand,
    displays: &[Display],
) -> Result<(), WindowError> {
    apply_with(window, command, Share::Half, displays).map(drop)
}

/// Applies `command`, the halves at `share`, to `window`, and returns the
/// frame the window ended up with.
///
/// Position, then size, then position again: moving first puts the window
/// on the target display, so a size that only fits there is accepted, and
/// the second move undoes any shift the app made while resizing. Apps may
/// keep a minimum size or round the size to whole steps (terminals), so the
/// real frame is read back and the window kept to the edge it was meant for
/// (`layout::settle`).
pub(crate) fn apply_with(
    window: &impl NativeWindow,
    command: WindowCommand,
    share: Share,
    displays: &[Display],
) -> Result<Rect, WindowError> {
    allowed(window, command)?;
    let original = usable_frame(window)?;
    let resizable = window.resizable();
    let placement = layout::plan_with(command, share, original, displays, resizable)?;
    let target = placement.frame;
    window.set_position(target.x, target.y)?;
    if resizable {
        window.set_size(target.width, target.height)?;
        window.set_position(target.x, target.y)?;
    }
    let actual = usable_frame(window)?;
    let settled = layout::settle(target, actual.width, actual.height, &placement.area);
    if !settled.approx_eq(&actual, FRAME_TOLERANCE) {
        window.set_position(settled.x, settled.y)?;
    }
    let result = usable_frame(window)?;
    // Where the window should be, given the size it took: the same preset
    // applied again to a window with a minimum size or size steps leaves it
    // where it was, and that is success.
    let expected = layout::settle(target, result.width, result.height, &placement.area);
    let unchanged = result.approx_eq(&original, FRAME_TOLERANCE);
    if unchanged && !result.approx_eq(&expected, FRAME_TOLERANCE) {
        log::warn!("The window stayed where it was after being arranged.");
        return Err(WindowError::Failed);
    }
    Ok(result)
}

/// The last arrangement (for `cycle`), and the turn arrangements take.
#[derive(Default)]
pub struct WindowMemory {
    /// Held only to copy or assign (see `state`).
    last: Mutex<Option<LastArrangement<platform::WindowId>>>,
    /// Taken around reading `last`, arranging and remembering, so two
    /// shortcuts pressed quickly are applied in turn and the second sees
    /// what the first left. Only taken from async tasks.
    turn: AsyncMutex<()>,
}

impl WindowMemory {
    fn lock(&self) -> MutexGuard<'_, Option<LastArrangement<platform::WindowId>>> {
        self.last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn last(&self) -> Option<LastArrangement<platform::WindowId>> {
        *self.lock()
    }

    /// Remembers a finished arrangement; a failed one forgets the last, as
    /// the window may have been left anywhere.
    fn remember(&self, outcome: &Result<LastArrangement<platform::WindowId>, WindowError>) {
        *self.lock() = outcome.as_ref().ok().copied();
    }
}

/// Arranges `target` with `platform::arrange` during the caller's turn
/// (`_turn`, from `WindowMemory::turn`), remembering the outcome. `before`
/// runs first on the blocking thread (waiting for the app to come back to
/// the front).
async fn arrange_in_turn(
    memory: &WindowMemory,
    _turn: &tokio::sync::MutexGuard<'_, ()>,
    target: platform::Target,
    command: WindowCommand,
    displays: Vec<Display>,
    repeat: Repeat,
    before: impl FnOnce() + Send + 'static,
) -> Result<(), WindowError> {
    let last = memory.last();
    let outcome = blocking(move || {
        before();
        platform::arrange(target, command, &displays, last.as_ref(), repeat)
    })
    .await;
    memory.remember(&outcome);
    if let Ok(arranged) = &outcome {
        log::info!(
            "Arranged a window: {:?} at {:?}.",
            arranged.command,
            arranged.share
        );
    }
    outcome.map(drop)
}

/// Window management apps that may hold the same shortcuts, by bundle id.
/// macOS may not report such a conflict: global shortcuts registered by
/// two apps can both fire. Only ids confirmed from the apps' Homebrew casks
/// are listed.
const KNOWN_WINDOW_MANAGERS: &[(&str, &str)] = &[
    ("com.knollsoft.Rectangle", "Rectangle"),
    ("com.knollsoft.Hookshot", "Rectangle Pro"),
    ("com.manytricks.Moom", "Moom"),
    ("com.amethyst.Amethyst", "Amethyst"),
    ("com.MrKai77.Loop", "Loop"),
];

/// Names of the known window management apps among `bundle_ids`, in the
/// order of `KNOWN_WINDOW_MANAGERS`.
fn window_managers_among(bundle_ids: &[String]) -> Vec<&'static str> {
    KNOWN_WINDOW_MANAGERS
        .iter()
        .filter(|(id, _)| {
            bundle_ids
                .iter()
                .any(|running| running.eq_ignore_ascii_case(id))
        })
        .map(|(_, name)| *name)
        .collect()
}

/// Known window management apps that are running now
/// (`Bootstrap.windowManagers`); always empty on Windows.
pub fn running_window_managers() -> Vec<&'static str> {
    window_managers_among(&platform::running_bundle_ids())
}

/// Runs blocking window work (Accessibility calls can wait on the target
/// app) off the async runtime.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, WindowError> + Send + 'static,
) -> Result<T, WindowError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            log::error!("Window work failed: {error}");
            Err(WindowError::Failed)
        })
}

fn logged(error: WindowError) -> WindowError {
    log::warn!("A window command failed: {error:?}");
    error
}

/// Waits until `previous` is in front again, so the frame changes after the
/// app has its focus back. The target is already known, so a slow app does
/// not stop the change.
fn wait_for_front(previous: PreviousFocus) {
    let deadline = std::time::Instant::now() + FOCUS_WAIT;
    while !system::is_frontmost(previous) {
        if std::time::Instant::now() >= deadline {
            log::info!("The previous app was not in front yet; arranging its window anyway.");
            return;
        }
        std::thread::sleep(FOCUS_POLL);
    }
}

/// A launcher command, run while the panel is open (see the module docs).
/// Without the Accessibility permission the answer is still
/// `accessibility_required`, after the panel hid for the notice.
pub async fn run_from_panel(app: &AppHandle, command: WindowCommand) -> IpcResult<()> {
    match run_over_panel(app, command, Repeat::FirstSize).await {
        Err(error) if needs_permission(&error) => Err(ask_for_permission(app, error).await),
        outcome => outcome,
    }
}

fn needs_permission(error: &IpcError) -> bool {
    error.code == ACCESSIBILITY_REQUIRED
}

/// macOS refused although ratelpaw is trusted: typically a stale entry in
/// the Accessibility list after a new build was installed.
const REFUSED_WHILE_TRUSTED: &str = "macOS refused although RatelPaw is allowed under Accessibility. Remove RatelPaw from System Settings › Privacy & Security › Accessibility with − and add it again with +.";

/// The Accessibility permission is missing: opens the notice that explains
/// how to grant it, and hides the panel (the notice has the focus). Returns
/// what to report: `error` once the notice is up, so the UI adds nothing;
/// if the notice could not be opened, the same reason as an ordinary
/// failure, for the panel to show.
///
/// When macOS says ratelpaw is trusted after all, the notice would only say
/// "Allowed" and close, so this reports an ordinary failure instead.
async fn ask_for_permission(app: &AppHandle, error: IpcError) -> IpcError {
    if system::accessibility_granted() {
        log::warn!("A window command was refused while Accessibility is granted.");
        return IpcError::new(WINDOW_COMMAND_FAILED, REFUSED_WHILE_TRUSTED);
    }
    if let Err(failure) =
        permission_window::open(app, permission_window::Notice::Accessibility).await
    {
        log::error!(
            "The Accessibility notice could not be opened: {}",
            failure.message
        );
        return IpcError::new(WINDOW_COMMAND_FAILED, error.message);
    }
    if let Err(failure) = panel::hide(app, FocusReturn::Keep).await {
        log::error!(
            "The panel could not be hidden for the Accessibility notice: {}",
            failure.message
        );
    }
    error
}

/// Arranges the window the panel was opened over: a launcher command, or a
/// shortcut pressed while the panel is in front.
async fn run_over_panel(app: &AppHandle, command: WindowCommand, repeat: Repeat) -> IpcResult<()> {
    if !system::accessibility_granted() {
        return Err(WindowError::NotPermitted.to_ipc());
    }
    let Some(previous) = app.state::<AppState>().previous_focus() else {
        return Err(WindowError::NoWindow.to_ipc());
    };
    let displays = platform::displays(app)
        .await
        .map_err(|error| logged(error).to_ipc())?;
    let target = blocking(move || {
        let target = platform::target_of(previous);
        let checked = target.clone();
        platform::check(checked, command, &displays).map(|()| (target, displays))
    })
    .await
    .map_err(|error| logged(error).to_ipc())?;
    let (target, displays) = target;
    let Some(hidden) = panel::hide_returning_focus(app).await? else {
        // No app to return to: the panel stayed open and shows this.
        return Err(WindowError::NoWindow.to_ipc());
    };
    // Only the app checked above is arranged. If the panel closed back to
    // another one (it was reopened over it meanwhile), nothing is changed
    // and the failure is reported like one after hiding.
    if hidden != previous {
        log::warn!("The app to arrange changed while the panel closed.");
        return Err(failed_after_hiding(app, hidden, WindowError::NoWindow).await);
    }
    let memory = app.state::<WindowMemory>();
    let turn = memory.turn.lock().await;
    let applied = arrange_in_turn(
        &memory,
        &turn,
        target,
        command,
        displays,
        repeat,
        move || wait_for_front(hidden),
    )
    .await;
    drop(turn);
    match applied {
        Ok(()) => Ok(()),
        Err(error) => Err(failed_after_hiding(app, hidden, logged(error)).await),
    }
}

/// A failure after the panel hid and gave `previous` the focus back: the
/// panel comes back with the error while ratelpaw or `previous` is in
/// front; otherwise it stays closed and the answer is
/// `window_missed`, told at the next opening.
async fn failed_after_hiding(
    app: &AppHandle,
    previous: PreviousFocus,
    error: WindowError,
) -> IpcError {
    match panel::reshow_after_failure(app, previous).await {
        Ok(true) => error.to_ipc(),
        Ok(false) => IpcError::new(WINDOW_MISSED, error.message()),
        Err(shown) => {
            log::error!(
                "The panel could not show a window command failure: {}",
                shown.message
            );
            error.to_ipc()
        }
    }
}

/// A global shortcut (see the module docs).
pub async fn run_from_shortcut(app: &AppHandle, command: WindowCommand) -> IpcResult<()> {
    if panel::is_in_front(app) {
        // The user is in the panel: arrange the window it was opened over,
        // as the launcher command would.
        let error = match run_over_panel(app, command, Repeat::Cycle).await {
            Ok(()) => return Ok(()),
            Err(error) if needs_permission(&error) => ask_for_permission(app, error).await,
            Err(error) => error,
        };
        if !needs_permission(&error) {
            notify_panel(app, &error);
        }
        return Ok(());
    }
    let outcome = arrange_frontmost(app, command).await;
    let Err(error) = outcome else {
        log::info!("Arranged the front window: {command:?}");
        return Ok(());
    };
    let mut error = logged(error).to_ipc();
    if needs_permission(&error) {
        error = ask_for_permission(app, error).await;
        if needs_permission(&error) {
            // The notice is up and says what to do.
            return Ok(());
        }
    }
    panel::show(app).await?;
    notify_panel(app, &error);
    Ok(())
}

async fn arrange_frontmost(app: &AppHandle, command: WindowCommand) -> Result<(), WindowError> {
    if !system::accessibility_granted() {
        return Err(WindowError::NotPermitted);
    }
    let target = platform::frontmost_target().ok_or(WindowError::NoWindow)?;
    // The turn is taken before anything is awaited, so shortcuts pressed
    // in quick succession are applied in the order they were pressed.
    let memory = app.state::<WindowMemory>();
    let turn = memory.turn.lock().await;
    let displays = platform::displays(app).await?;
    arrange_in_turn(
        &memory,
        &turn,
        target,
        command,
        displays,
        Repeat::Cycle,
        || {},
    )
    .await
}

/// Sends `window-command-failed` (an `IpcError`) to the panel.
fn notify_panel(app: &AppHandle, error: &IpcError) {
    if let Err(failure) = app.emit_to(PANEL_LABEL, WINDOW_COMMAND_FAILED_EVENT, error.clone()) {
        log::error!("The panel could not be told about a window command failure: {failure}");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    fn retina() -> Display {
        Display {
            frame: Rect::new(0.0, 0.0, 1512.0, 982.0),
            visible: Rect::new(0.0, 24.0, 1512.0, 888.0),
            pixels_per_unit: 2.0,
        }
    }

    /// A window that behaves like a real app's: it may keep a minimum
    /// size, round its size down to whole cells, refuse to resize, ignore
    /// moves, or fail when set.
    struct FakeWindow {
        id: u32,
        frame: Cell<Rect>,
        min_size: (f64, f64),
        /// Size step (a terminal's character cell); 1 for none.
        step: (f64, f64),
        resizable: bool,
        dialog: bool,
        frozen: bool,
        fail_set: bool,
        calls: RefCell<Vec<&'static str>>,
    }

    impl FakeWindow {
        fn at(frame: Rect) -> Self {
            Self {
                id: 1,
                frame: Cell::new(frame),
                min_size: (0.0, 0.0),
                step: (1.0, 1.0),
                resizable: true,
                dialog: false,
                frozen: false,
                fail_set: false,
                calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl NativeWindow for FakeWindow {
        type Id = u32;

        fn id(&self) -> u32 {
            self.id
        }

        fn frame(&self) -> Result<Rect, WindowError> {
            Ok(self.frame.get())
        }

        fn resizable(&self) -> bool {
            self.resizable
        }

        fn is_dialog(&self) -> bool {
            self.dialog
        }

        fn set_position(&self, x: f64, y: f64) -> Result<(), WindowError> {
            self.calls.borrow_mut().push("position");
            if self.fail_set {
                return Err(WindowError::Failed);
            }
            if !self.frozen {
                let frame = self.frame.get();
                self.frame.set(Rect::new(x, y, frame.width, frame.height));
            }
            Ok(())
        }

        fn set_size(&self, width: f64, height: f64) -> Result<(), WindowError> {
            self.calls.borrow_mut().push("size");
            if self.frozen || !self.resizable {
                return Ok(());
            }
            let fit =
                |wanted: f64, minimum: f64, step: f64| (wanted.max(minimum) / step).floor() * step;
            let frame = self.frame.get();
            self.frame.set(Rect::new(
                frame.x,
                frame.y,
                fit(width, self.min_size.0, self.step.0),
                fit(height, self.min_size.1, self.step.1),
            ));
            Ok(())
        }
    }

    /// Presses a shortcut: arranges and remembers, as `arrange_in_turn`.
    fn press(
        window: &FakeWindow,
        command: WindowCommand,
        last: &mut Option<LastArrangement<u32>>,
    ) -> Result<Rect, WindowError> {
        let outcome = arrange(window, command, &[retina()], last.as_ref(), Repeat::Cycle);
        *last = outcome.as_ref().ok().copied();
        outcome.map(|_| window.frame.get())
    }

    #[test]
    fn pressing_a_half_again_cycles_its_size() {
        let window = FakeWindow::at(Rect::new(300.0, 200.0, 500.0, 400.0));
        let mut last = None;
        let left = WindowCommand::LeftHalf;
        let widths: Vec<f64> = (0..4)
            .map(|_| press(&window, left, &mut last).unwrap().width)
            .collect();
        assert_eq!(widths, [756.0, 1008.0, 504.0, 756.0]);
        // The right half starts over at 1/2, against the right edge.
        let right = press(&window, WindowCommand::RightHalf, &mut last).unwrap();
        assert_eq!(right, Rect::new(756.0, 24.0, 756.0, 888.0));
        let right = press(&window, WindowCommand::RightHalf, &mut last).unwrap();
        assert_eq!(right, Rect::new(504.0, 24.0, 1008.0, 888.0));
    }

    #[test]
    fn a_window_moved_by_hand_or_another_window_starts_over() {
        let window = FakeWindow::at(Rect::new(300.0, 200.0, 500.0, 400.0));
        let mut last = None;
        press(&window, WindowCommand::TopHalf, &mut last).unwrap();
        window.frame.set(Rect::new(0.0, 60.0, 1512.0, 444.0));
        let again = press(&window, WindowCommand::TopHalf, &mut last).unwrap();
        assert_eq!(again.height, 444.0);
        let other = FakeWindow {
            id: 2,
            ..FakeWindow::at(again)
        };
        let other_again = press(&other, WindowCommand::TopHalf, &mut last).unwrap();
        assert_eq!(other_again.height, 444.0);
    }

    #[test]
    fn a_window_with_a_minimum_size_still_cycles_from_where_it_stayed() {
        // 1/3 of 1512 is 504; the app keeps 600.
        let window = FakeWindow {
            min_size: (600.0, 0.0),
            ..FakeWindow::at(Rect::new(300.0, 200.0, 650.0, 400.0))
        };
        let mut last = None;
        let left = WindowCommand::LeftHalf;
        let widths: Vec<f64> = (0..4)
            .map(|_| press(&window, left, &mut last).unwrap().width)
            .collect();
        assert_eq!(widths, [756.0, 1008.0, 600.0, 756.0]);
    }

    #[test]
    fn a_failed_arrangement_is_not_remembered_and_a_launcher_command_does_not_cycle() {
        let window = FakeWindow::at(Rect::new(300.0, 200.0, 500.0, 400.0));
        let mut last = None;
        press(&window, WindowCommand::LeftHalf, &mut last).unwrap();
        let from_panel = arrange(
            &window,
            WindowCommand::LeftHalf,
            &[retina()],
            last.as_ref(),
            Repeat::FirstSize,
        )
        .unwrap();
        assert_eq!(from_panel.share, Share::Half);
        assert_eq!(window.frame.get().width, 756.0);
        let broken = FakeWindow {
            fail_set: true,
            ..FakeWindow::at(window.frame.get())
        };
        assert_eq!(
            press(&broken, WindowCommand::LeftHalf, &mut last),
            Err(WindowError::Failed)
        );
        assert_eq!(last, None);
    }

    #[test]
    fn recognizes_running_window_managers() {
        let running = [
            "com.apple.finder".to_owned(),
            "com.MrKai77.Loop".to_owned(),
            "com.knollsoft.rectangle".to_owned(),
        ];
        assert_eq!(window_managers_among(&running), ["Rectangle", "Loop"]);
        assert!(window_managers_among(&[]).is_empty());
        assert!(window_managers_among(&["com.knollsoft".to_owned()]).is_empty());
    }

    #[test]
    fn sets_position_size_and_position_again() {
        let window = FakeWindow::at(Rect::new(300.0, 200.0, 500.0, 400.0));
        apply(&window, WindowCommand::LeftHalf, &[retina()]).unwrap();
        assert_eq!(window.frame.get(), Rect::new(0.0, 24.0, 756.0, 888.0));
        assert_eq!(*window.calls.borrow(), ["position", "size", "position"]);
    }

    #[test]
    fn a_minimum_width_keeps_the_right_half_against_the_edge() {
        let window = FakeWindow {
            min_size: (900.0, 0.0),
            ..FakeWindow::at(Rect::new(300.0, 200.0, 950.0, 400.0))
        };
        apply(&window, WindowCommand::RightHalf, &[retina()]).unwrap();
        assert_eq!(window.frame.get(), Rect::new(612.0, 24.0, 900.0, 888.0));
    }

    #[test]
    fn a_terminal_that_resizes_in_cells_stays_at_the_bottom() {
        let window = FakeWindow {
            step: (10.0, 17.0),
            ..FakeWindow::at(Rect::new(100.0, 100.0, 700.0, 340.0))
        };
        apply(&window, WindowCommand::BottomHalf, &[retina()]).unwrap();
        let frame = window.frame.get();
        // 444 tall asked; 26 rows of 17 = 442, bottom edge on the area's.
        assert_eq!(frame.height, 442.0);
        assert_eq!(frame.bottom(), 912.0);
        assert_eq!((frame.x, frame.width), (0.0, 1510.0));
    }

    #[test]
    fn the_same_preset_again_on_a_stepped_window_succeeds() {
        let window = FakeWindow {
            step: (10.0, 17.0),
            ..FakeWindow::at(Rect::new(100.0, 100.0, 700.0, 340.0))
        };
        apply(&window, WindowCommand::BottomHalf, &[retina()]).unwrap();
        let first = window.frame.get();
        assert_eq!(
            apply(&window, WindowCommand::BottomHalf, &[retina()]),
            Ok(())
        );
        assert_eq!(window.frame.get(), first);
    }

    #[test]
    fn the_same_preset_again_on_a_window_with_a_minimum_size_succeeds() {
        let window = FakeWindow {
            min_size: (900.0, 0.0),
            ..FakeWindow::at(Rect::new(300.0, 200.0, 950.0, 400.0))
        };
        apply(&window, WindowCommand::RightHalf, &[retina()]).unwrap();
        assert_eq!(
            apply(&window, WindowCommand::RightHalf, &[retina()]),
            Ok(())
        );
        assert_eq!(window.frame.get(), Rect::new(612.0, 24.0, 900.0, 888.0));
        let centered = FakeWindow {
            min_size: (2000.0, 0.0),
            ..FakeWindow::at(Rect::new(0.0, 24.0, 2000.0, 888.0))
        };
        assert_eq!(
            apply(&centered, WindowCommand::Maximize, &[retina()]),
            Ok(())
        );
        assert_eq!(
            apply(&centered, WindowCommand::Maximize, &[retina()]),
            Ok(())
        );
    }

    #[test]
    fn a_frame_that_is_not_finite_is_refused_without_panicking() {
        for broken in [
            Rect::new(f64::NAN, 0.0, 100.0, 100.0),
            Rect::new(0.0, 0.0, f64::INFINITY, 100.0),
            Rect::new(0.0, 0.0, 100.0, 0.0),
            Rect::new(0.0, f64::NEG_INFINITY, 100.0, 100.0),
        ] {
            let window = FakeWindow::at(broken);
            for command in WindowCommand::ALL {
                assert_eq!(
                    apply(&window, command, &[retina()]),
                    Err(WindowError::Failed),
                    "{broken:?}"
                );
                assert_eq!(
                    check(&window, command, &[retina()]),
                    Err(WindowError::Failed)
                );
            }
            assert!(window.calls.borrow().is_empty());
        }
    }

    /// The app reports a broken size after being resized.
    #[test]
    fn a_broken_size_after_resizing_is_a_failure() {
        let window = FakeWindow {
            step: (f64::NAN, 1.0),
            ..FakeWindow::at(Rect::new(100.0, 100.0, 700.0, 340.0))
        };
        assert_eq!(
            apply(&window, WindowCommand::LeftHalf, &[retina()]),
            Err(WindowError::Failed)
        );
    }

    #[test]
    fn a_window_that_does_not_move_is_a_failure() {
        let window = FakeWindow {
            frozen: true,
            ..FakeWindow::at(Rect::new(300.0, 200.0, 500.0, 400.0))
        };
        assert_eq!(
            apply(&window, WindowCommand::Maximize, &[retina()]),
            Err(WindowError::Failed)
        );
        // Already in place is not a failure.
        let placed = FakeWindow {
            frozen: true,
            ..FakeWindow::at(retina().visible)
        };
        assert_eq!(apply(&placed, WindowCommand::Maximize, &[retina()]), Ok(()));
    }

    #[test]
    fn errors_from_the_system_stop_at_once() {
        let window = FakeWindow {
            fail_set: true,
            ..FakeWindow::at(Rect::new(300.0, 200.0, 500.0, 400.0))
        };
        assert_eq!(
            apply(&window, WindowCommand::Center, &[retina()]),
            Err(WindowError::Failed)
        );
        assert_eq!(*window.calls.borrow(), ["position"]);
    }

    #[test]
    fn a_dialog_may_be_centred_but_not_snapped() {
        let window = FakeWindow {
            dialog: true,
            ..FakeWindow::at(Rect::new(0.0, 30.0, 500.0, 400.0))
        };
        for command in [
            WindowCommand::LeftHalf,
            WindowCommand::RightHalf,
            WindowCommand::TopHalf,
            WindowCommand::BottomHalf,
            WindowCommand::Maximize,
        ] {
            assert_eq!(
                check(&window, command, &[retina()]),
                Err(WindowError::Dialog)
            );
            assert_eq!(
                apply(&window, command, &[retina()]),
                Err(WindowError::Dialog)
            );
        }
        assert!(window.calls.borrow().is_empty());
        apply(&window, WindowCommand::Center, &[retina()]).unwrap();
        assert_eq!(window.frame.get(), Rect::new(506.0, 268.0, 500.0, 400.0));
    }

    #[test]
    fn a_fixed_size_window_is_only_moved() {
        let window = FakeWindow {
            resizable: false,
            ..FakeWindow::at(Rect::new(0.0, 30.0, 500.0, 400.0))
        };
        apply(&window, WindowCommand::Center, &[retina()]).unwrap();
        assert_eq!(window.frame.get(), Rect::new(506.0, 268.0, 500.0, 400.0));
        assert_eq!(*window.calls.borrow(), ["position"]);
        assert_eq!(
            check(&window, WindowCommand::LeftHalf, &[retina()]),
            Err(WindowError::NotResizable)
        );
        assert_eq!(
            check(&window, WindowCommand::NextDisplay, &[retina()]),
            Err(WindowError::OnlyOneDisplay)
        );
        assert_eq!(
            check(&window, WindowCommand::PreviousDisplay, &[retina()]),
            Err(WindowError::OnlyOneDisplay)
        );
        assert_eq!(check(&window, WindowCommand::Center, &[retina()]), Ok(()));
    }

    #[test]
    fn errors_carry_a_safe_message_and_the_permission_code() {
        assert_eq!(
            WindowError::NotPermitted.to_ipc().code,
            ACCESSIBILITY_REQUIRED
        );
        for error in [
            WindowError::NoWindow,
            WindowError::FullScreen,
            WindowError::Dialog,
            WindowError::Refused,
            WindowError::OnlyOneDisplay,
        ] {
            let ipc = error.to_ipc();
            assert_eq!(ipc.code, WINDOW_COMMAND_FAILED);
            assert!(!ipc.message.is_empty());
        }
        let payload = serde_json::to_value(WindowError::NotPermitted.to_ipc()).unwrap();
        assert_eq!(payload["code"], "accessibility_required");
    }
}
