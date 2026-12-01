//! Global shortcuts. Registration logic is generic over the action type so it
//! can be tested with any number of actions, while the app has only a few.

use std::{
    fmt::Debug,
    sync::{Mutex, MutexGuard},
};

use tauri::{plugin::TauriPlugin, AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::{
    error::{IpcError, IpcResult, INVALID_SETTINGS, SHORTCUT_UNAVAILABLE},
    panel::{self, PanelMode},
    settings::{ShortcutAction, Shortcuts},
    task, window,
};

type Bindings<A> = Vec<(A, Shortcut)>;

/// The shortcuts this app currently holds, and the action of each.
#[derive(Default)]
pub struct ShortcutRegistry {
    held: Mutex<Held<ShortcutAction>>,
}

impl ShortcutRegistry {
    fn lock(&self) -> MutexGuard<'_, Held<ShortcutAction>> {
        self.held
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn held(&self) -> Held<ShortcutAction> {
        self.lock().clone()
    }

    fn set_held(&self, held: Held<ShortcutAction>) {
        *self.lock() = held;
    }

    fn action_for(&self, shortcut: &Shortcut) -> Option<ShortcutAction> {
        self.lock()
            .registered
            .iter()
            .find(|(_, bound)| bound.id() == shortcut.id())
            .map(|(action, _)| *action)
    }

    /// Actions whose stored shortcut is not registered.
    pub fn unavailable(&self) -> Vec<ShortcutAction> {
        let held = self.lock();
        unavailable_actions(&held.wanted, &held.registered)
    }
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(handle_shortcut)
        .build()
}

fn handle_shortcut(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state != ShortcutState::Pressed {
        return;
    }
    let Some(action) = app.state::<ShortcutRegistry>().action_for(shortcut) else {
        log::warn!("A global shortcut arrived that no action is registered for.");
        return;
    };
    log::info!("Global shortcut pressed: {action:?}");
    let app = app.clone();
    match action {
        ShortcutAction::TogglePanel => task::dispatch("Toggling the panel", async move {
            panel::toggle_mode(&app, PanelMode::Launcher).await
        }),
        ShortcutAction::ClipboardHistory => {
            task::dispatch("Opening clipboard history", async move {
                panel::toggle_mode(&app, PanelMode::Clipboard).await
            })
        }
        ShortcutAction::FileSearch => task::dispatch("Opening file search", async move {
            panel::toggle_mode(&app, PanelMode::Files).await
        }),
        window_action => {
            if let Some(command) = window_action.window_command() {
                task::dispatch("Arranging a window", async move {
                    window::run_from_shortcut(&app, command).await
                })
            }
        }
    }
}

fn unavailable_actions<A: Copy + PartialEq>(
    wanted: &Bindings<A>,
    registered: &Bindings<A>,
) -> Vec<A> {
    without(wanted, registered)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

/// The bindings of `all` that are not in `excluded`.
fn without<A: Copy + PartialEq>(all: &[(A, Shortcut)], excluded: &[(A, Shortcut)]) -> Bindings<A> {
    all.iter()
        .filter(|binding| !excluded.contains(binding))
        .copied()
        .collect()
}

/// The system side of registration, replaceable in tests.
trait Registrar {
    fn register(&self, shortcut: Shortcut) -> Result<(), String>;
    fn unregister(&self, shortcut: Shortcut) -> Result<(), String>;
}

impl Registrar for AppHandle {
    fn register(&self, shortcut: Shortcut) -> Result<(), String> {
        self.global_shortcut()
            .register(shortcut)
            .map_err(|error| error.to_string())
    }

    fn unregister(&self, shortcut: Shortcut) -> Result<(), String> {
        self.global_shortcut()
            .unregister(shortcut)
            .map_err(|error| error.to_string())
    }
}

/// What the settings ask for and what the system actually holds. They differ
/// only while another app owns one of the shortcuts.
#[derive(Clone, Debug, PartialEq)]
struct Held<A> {
    wanted: Bindings<A>,
    registered: Bindings<A>,
}

impl<A> Default for Held<A> {
    fn default() -> Self {
        Self {
            wanted: Vec::new(),
            registered: Vec::new(),
        }
    }
}

/// Registers each binding on its own and returns those that succeeded.
fn register_each<A: Copy + Debug>(
    system: &impl Registrar,
    bindings: &[(A, Shortcut)],
) -> Bindings<A> {
    bindings
        .iter()
        .filter(|(action, shortcut)| match system.register(*shortcut) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("The {action:?} shortcut could not be registered: {error}");
                false
            }
        })
        .copied()
        .collect()
}

/// Registers `bindings` in order; on failure unregisters those it added.
fn register_all<A: Copy + Debug>(
    system: &impl Registrar,
    bindings: &[(A, Shortcut)],
) -> Result<(), A> {
    for (index, (action, shortcut)) in bindings.iter().enumerate() {
        if let Err(error) = system.register(*shortcut) {
            log::warn!("The {action:?} shortcut could not be registered: {error}");
            unregister_each(system, &bindings[..index]);
            return Err(*action);
        }
    }
    Ok(())
}

fn unregister_each<A: Debug>(system: &impl Registrar, bindings: &[(A, Shortcut)]) {
    for (action, shortcut) in bindings {
        if let Err(error) = system.unregister(*shortcut) {
            log::warn!("The {action:?} shortcut could not be unregistered: {error}");
        }
    }
}

/// Best effort: ends up wanting `target` and holding as much of it as the
/// system allows. Used at launch and to undo a save that failed later on.
fn adopt<A: Copy + PartialEq + Debug>(
    system: &impl Registrar,
    held: &Held<A>,
    target: Bindings<A>,
) -> Held<A> {
    unregister_each(system, &without(&held.registered, &target));
    let kept = without(&target, &without(&target, &held.registered));
    let added = register_each(system, &without(&target, &held.registered));
    let registered = without(&target, &without(&target, &[kept, added].concat()));
    Held {
        wanted: target,
        registered,
    }
}

/// Moves to `next`. Shortcuts that are new or changed are all or nothing:
/// if one cannot be registered, the previous ones are put back and the action
/// that failed is returned. Shortcuts that did not change but failed earlier
/// are only retried, so they never block saving something else.
fn switch_to<A: Copy + PartialEq + Debug>(
    system: &impl Registrar,
    held: &Held<A>,
    next: Bindings<A>,
) -> Result<Held<A>, (Held<A>, A)> {
    let dropped = without(&held.registered, &next);
    unregister_each(system, &dropped);
    let kept = without(&held.registered, &dropped);
    let pending = without(&next, &kept);
    let changed = without(&pending, &held.wanted);
    let retried = without(&pending, &changed);
    match register_all(system, &changed) {
        Ok(()) => {
            let recovered = register_each(system, &retried);
            let missing = without(&retried, &recovered);
            Ok(Held {
                registered: without(&next, &missing),
                wanted: next,
            })
        }
        Err(action) => {
            let restored = register_each(system, &dropped);
            let recovered = Held {
                wanted: held.wanted.clone(),
                registered: [kept, restored].concat(),
            };
            Err((recovered, action))
        }
    }
}

/// Registers the stored shortcuts at launch. A shortcut that cannot be
/// registered is skipped so the app still starts. Returns whether the
/// settings window should open to explain a problem: when the stored
/// shortcuts are invalid, or the panel's or clipboard history's shortcut is
/// missing. A missing window shortcut is only explained when the user opens
/// Settings: the window commands in the launcher still work.
pub fn register_at_launch(app: &AppHandle, shortcuts: &Shortcuts) -> bool {
    let parsed = match shortcuts.parsed() {
        Ok(parsed) => parsed,
        Err(reason) => {
            log::error!("Stored shortcuts are invalid: {reason}");
            return true;
        }
    };
    let registry = app.state::<ShortcutRegistry>();
    registry.set_held(adopt(app, &Held::default(), parsed));
    settings_needed_at_launch(&registry.unavailable())
}

/// Whether unavailable shortcuts at launch call for the settings window:
/// without one of these, a mode of the panel cannot be reached at all. File
/// mode stays reachable through the launcher's "Search files" command (and
/// macOS may give its default to Finder), so its shortcut is only explained
/// in Settings.
fn settings_needed_at_launch(unavailable: &[ShortcutAction]) -> bool {
    unavailable.iter().any(|action| {
        matches!(
            action,
            ShortcutAction::TogglePanel | ShortcutAction::ClipboardHistory
        )
    })
}

/// Replaces the registered shortcuts. When a changed shortcut cannot be
/// registered, the previous ones are registered again and the call fails.
pub fn replace(app: &AppHandle, shortcuts: &Shortcuts) -> IpcResult<()> {
    let next = shortcuts
        .parsed()
        .map_err(|reason| IpcError::new(INVALID_SETTINGS, reason))?;
    let registry = app.state::<ShortcutRegistry>();
    match switch_to(app, &registry.held(), next) {
        Ok(held) => {
            registry.set_held(held);
            Ok(())
        }
        Err((held, action)) => {
            registry.set_held(held);
            Err(IpcError::new(
                SHORTCUT_UNAVAILABLE,
                format!(
                    "The shortcut \"{}\" is already in use or not allowed.",
                    shortcuts.accelerator(action)
                ),
            ))
        }
    }
}

/// Goes back to `shortcuts` after a save failed part-way. Never fails: what
/// cannot be registered again is reported as unavailable.
pub fn restore(app: &AppHandle, shortcuts: &Shortcuts) {
    let registry = app.state::<ShortcutRegistry>();
    match shortcuts.parsed() {
        Ok(target) => registry.set_held(adopt(app, &registry.held(), target)),
        Err(reason) => log::error!("The previous shortcuts are invalid: {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Two actions, so swaps and partial failures can be exercised.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Action {
        Open,
        Snap,
    }

    /// A system where some shortcuts are taken by another app.
    #[derive(Default)]
    struct FakeSystem {
        taken: RefCell<Vec<Shortcut>>,
        registered: RefCell<Vec<Shortcut>>,
    }

    impl Registrar for FakeSystem {
        fn register(&self, shortcut: Shortcut) -> Result<(), String> {
            if self.taken.borrow().contains(&shortcut) {
                return Err("taken".into());
            }
            if self.registered.borrow().contains(&shortcut) {
                return Err("already registered".into());
            }
            self.registered.borrow_mut().push(shortcut);
            Ok(())
        }

        fn unregister(&self, shortcut: Shortcut) -> Result<(), String> {
            self.registered
                .borrow_mut()
                .retain(|held| *held != shortcut);
            Ok(())
        }
    }

    fn binding(action: Action, accelerator: &str) -> (Action, Shortcut) {
        (action, accelerator.parse().expect("valid accelerator"))
    }

    fn open() -> (Action, Shortcut) {
        binding(Action::Open, "Alt+Space")
    }

    fn snap() -> (Action, Shortcut) {
        binding(Action::Snap, "Alt+Shift+Left")
    }

    fn snap_alternative() -> (Action, Shortcut) {
        binding(Action::Snap, "Alt+Shift+Right")
    }

    fn system_holds(system: &FakeSystem, bindings: &Bindings<Action>) -> bool {
        let mut actual = system.registered.borrow().clone();
        let mut expected: Vec<Shortcut> = bindings.iter().map(|(_, shortcut)| *shortcut).collect();
        actual.sort_by_key(Shortcut::id);
        expected.sort_by_key(Shortcut::id);
        actual == expected
    }

    #[test]
    fn missing_panel_or_clipboard_shortcuts_open_settings_at_launch() {
        assert!(settings_needed_at_launch(&[ShortcutAction::TogglePanel]));
        assert!(settings_needed_at_launch(&[
            ShortcutAction::ClipboardHistory
        ]));
        assert!(settings_needed_at_launch(&[
            ShortcutAction::WindowLeftHalf,
            ShortcutAction::TogglePanel
        ]));
        // Window shortcuts or file search alone: the launcher's window
        // commands and its "Search files" command still work.
        assert!(!settings_needed_at_launch(&[
            ShortcutAction::WindowLeftHalf,
            ShortcutAction::WindowNextDisplay
        ]));
        assert!(!settings_needed_at_launch(&[ShortcutAction::FileSearch]));
        assert!(!settings_needed_at_launch(&[]));
    }

    #[test]
    fn reports_wanted_shortcuts_that_are_not_registered() {
        let wanted = vec![open(), snap()];
        assert_eq!(
            unavailable_actions(&wanted, &vec![open()]),
            vec![Action::Snap]
        );
        assert!(unavailable_actions(&wanted, &wanted).is_empty());
    }

    #[test]
    fn launch_skips_a_taken_shortcut_and_a_later_save_retries_it() {
        let system = FakeSystem::default();
        system.taken.borrow_mut().push(open().1);
        let wanted = vec![open(), snap()];
        let held = adopt(&system, &Held::default(), wanted.clone());
        assert_eq!(held.registered, vec![snap()]);
        assert_eq!(
            unavailable_actions(&held.wanted, &held.registered),
            vec![Action::Open]
        );

        // Saving the same shortcuts while it is still taken succeeds anyway.
        let held = switch_to(&system, &held, wanted.clone()).expect("unrelated save passes");
        assert_eq!(held.registered, vec![snap()]);

        // Once the other app (Spotlight) lets go, saving again picks it up.
        system.taken.borrow_mut().clear();
        let held = switch_to(&system, &held, wanted.clone()).expect("retry passes");
        assert_eq!(held.registered, wanted);
        assert!(system_holds(&system, &wanted));
    }

    #[test]
    fn a_taken_new_shortcut_is_refused_and_the_old_ones_stay() {
        let system = FakeSystem::default();
        let before = vec![open(), snap()];
        let held = adopt(&system, &Held::default(), before.clone());
        system.taken.borrow_mut().push(snap_alternative().1);

        let (held, action) = switch_to(&system, &held, vec![open(), snap_alternative()])
            .expect_err("the taken shortcut is refused");
        assert_eq!(action, Action::Snap);
        assert_eq!(held.wanted, before);
        assert!(system_holds(&system, &before));
        assert!(unavailable_actions(&held.wanted, &held.registered).is_empty());
    }

    #[test]
    fn undoing_a_save_reports_what_could_not_come_back() {
        let system = FakeSystem::default();
        system.taken.borrow_mut().push(snap().1);
        let stored = vec![open(), snap()];
        let held = adopt(&system, &Held::default(), stored.clone());
        let held = switch_to(&system, &held, vec![open(), snap_alternative()])
            .expect("the alternative is free");

        let held = adopt(&system, &held, stored.clone());
        assert_eq!(held.wanted, stored);
        assert_eq!(held.registered, vec![open()]);
        assert!(system_holds(&system, &vec![open()]));
        assert_eq!(
            unavailable_actions(&held.wanted, &held.registered),
            vec![Action::Snap]
        );
    }

    #[test]
    fn two_actions_can_swap_their_shortcuts() {
        let system = FakeSystem::default();
        let held = adopt(&system, &Held::default(), vec![open(), snap()]);
        let swapped = vec![(Action::Open, snap().1), (Action::Snap, open().1)];

        let held = switch_to(&system, &held, swapped.clone()).expect("the swap is free");
        assert_eq!(held.registered, swapped);
        assert!(system_holds(&system, &swapped));
    }

    #[test]
    fn disabling_a_shortcut_releases_it() {
        let system = FakeSystem::default();
        let held = adopt(&system, &Held::default(), vec![open()]);
        let held = switch_to(&system, &held, Vec::new()).expect("disabling never fails");
        assert!(held.registered.is_empty());
        assert!(system.registered.borrow().is_empty());
    }

    #[test]
    fn reports_the_real_state_when_the_old_shortcut_cannot_come_back() {
        let system = FakeSystem::default();
        let held = adopt(&system, &Held::default(), vec![open(), snap()]);
        system.taken.borrow_mut().push(snap_alternative().1);
        system.taken.borrow_mut().push(snap().1);

        let (held, _) = switch_to(&system, &held, vec![open(), snap_alternative()])
            .expect_err("the new shortcut is taken");
        assert_eq!(held.registered, vec![open()]);
        assert!(system_holds(&system, &vec![open()]));
        assert_eq!(
            unavailable_actions(&held.wanted, &held.registered),
            vec![Action::Snap]
        );
    }
}
