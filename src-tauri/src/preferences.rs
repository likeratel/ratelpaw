//! Applying a new `Settings` value: shortcuts, launch at login, persistence.
//!
//! Each step can be undone, so a failure at any point leaves the previous
//! settings fully in force.

use std::{path::Path, sync::Arc};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    clipboard::ClipboardHistory,
    error::{IpcError, IpcResult, AUTOSTART_FAILED, INVALID_SETTINGS, SETTINGS_SAVE_FAILED},
    launcher::{quicklinks::Quicklinks, scripts::Scripts, translate::Translate, web::WebSearch},
    permission_window,
    settings::{Settings, Shortcuts},
    settings_window, shortcuts,
    state::AppState,
    store, tray,
};

pub const SETTINGS_CHANGED: &str = "settings-changed";

pub async fn save(app: &AppHandle, settings: Settings) -> IpcResult<Settings> {
    settings
        .validate()
        .map_err(|reason| IpcError::new(INVALID_SETTINGS, reason))?;
    let state = app.state::<AppState>();
    let _saving = state.saving.lock().await;
    save_locked(app, &state, settings).await
}

/// Pauses or resumes clipboard recording, changing nothing else: no
/// shortcut or launch-at-login step runs, so neither can make it fail.
///
/// While the settings are defaults standing in for an unreadable file, the
/// change is kept in memory only: writing would replace the user's file
/// with defaults, which only a deliberate save in Settings may do. The same
/// holds while quicklinks were left out at launch: writing would drop them
/// from the file, which the settings window tells the user only a save
/// does. (Patching just this field in the file on disk was the other
/// choice; it would mean reading, editing and validating a file ratelpaw
/// has already judged partly unusable, for a change the next save writes
/// anyway.)
pub async fn set_clipboard_recording(app: &AppHandle, enabled: bool) -> IpcResult<Settings> {
    let state = app.state::<AppState>();
    let _saving = state.saving.lock().await;
    let settings = with_recording(
        &state.settings(),
        enabled,
        may_write(state.settings_trusted(), state.dropped_quicklinks()),
        |settings| store::save(&state.settings_path, settings),
    )?;
    state.set_settings(settings.clone());
    if let Some(history) = app.try_state::<Arc<ClipboardHistory>>() {
        history.set_recording(enabled);
    }
    if let Err(error) = app.emit(SETTINGS_CHANGED, &settings) {
        log::error!("The settings change could not be broadcast: {error}");
    }
    Ok(settings)
}

/// Whether a change outside the settings window may write the settings
/// file: only when it holds the user's settings (`trusted`) and nothing of
/// it was left out at launch.
fn may_write(trusted: bool, dropped_quicklinks: usize) -> bool {
    trusted && dropped_quicklinks == 0
}

/// `current` with recording set to `enabled`, written with `persist` when
/// the file may be written (`may_write`).
fn with_recording(
    current: &Settings,
    enabled: bool,
    trusted: bool,
    persist: impl FnOnce(&Settings) -> std::io::Result<()>,
) -> IpcResult<Settings> {
    let mut settings = current.clone();
    settings.clipboard.enabled = enabled;
    if !trusted {
        log::warn!("Clipboard recording changed for this session only; settings are not saved.");
        return Ok(settings);
    }
    persist(&settings).map_err(|error| {
        log::error!("Settings could not be written: {error}");
        IpcError::new(SETTINGS_SAVE_FAILED, "Settings could not be saved.")
    })?;
    Ok(settings)
}

async fn save_locked(app: &AppHandle, state: &AppState, settings: Settings) -> IpcResult<Settings> {
    let previous = state.settings();
    let live = LiveEffects {
        app,
        path: &state.settings_path,
    };
    apply(&live, &previous, &settings)?;
    state.set_settings(settings.clone());
    state.mark_settings_trusted();
    // The saved file holds only the links the user kept.
    state.set_dropped_quicklinks(0);
    apply_clipboard(app, &settings).await;
    apply_launcher(app, &settings);
    apply_language(app, &settings);
    if let Err(error) = app.emit(SETTINGS_CHANGED, &settings) {
        log::error!("The settings change could not be broadcast: {error}");
    }
    Ok(settings)
}

/// Quicklinks, the web search engine, the translation site and the script
/// folder take effect at
/// once (a new folder is scanned in the background).
fn apply_launcher(app: &AppHandle, settings: &Settings) {
    if let Some(quicklinks) = app.try_state::<Arc<Quicklinks>>() {
        quicklinks.replace(settings.quicklinks.clone());
    }
    if let Some(web) = app.try_state::<Arc<WebSearch>>() {
        web.set_settings(settings.web_search.clone());
    }
    if let Some(translate) = app.try_state::<Arc<Translate>>() {
        translate.set_translator(settings.translator);
    }
    if let Some(scripts) = app.try_state::<Arc<Scripts>>() {
        scripts.set_folder(settings.scripts.folder.as_deref());
    }
}

/// The tray menu and the titles of the settings window and the
/// Accessibility notice follow the language at once; the web pages follow
/// `settings-changed` themselves.
fn apply_language(app: &AppHandle, settings: &Settings) {
    let locale = settings.language.locale();
    tray::set_language(app, locale);
    settings_window::set_language(app, locale);
    permission_window::set_language(app, locale);
}

/// Recording, retention and exclusions take effect at once; a shorter
/// retention removes items now. Off the async runtime: it touches SQLite.
async fn apply_clipboard(app: &AppHandle, settings: &Settings) {
    let Some(history) = app.try_state::<Arc<ClipboardHistory>>() else {
        return;
    };
    let history = Arc::clone(&history);
    let clipboard = settings.clipboard.clone();
    let applied =
        tauri::async_runtime::spawn_blocking(move || history.apply_settings(&clipboard)).await;
    if let Err(error) = applied {
        log::error!("The clipboard settings could not be applied: {error}");
    }
}

/// The system side of saving, replaceable in tests.
trait Effects {
    fn replace_shortcuts(&self, shortcuts: &Shortcuts) -> IpcResult<()>;
    fn restore_shortcuts(&self, shortcuts: &Shortcuts);
    fn set_launch_at_login(&self, enabled: bool) -> IpcResult<()>;
    fn persist(&self, settings: &Settings) -> std::io::Result<()>;
}

struct LiveEffects<'a> {
    app: &'a AppHandle,
    path: &'a Path,
}

impl Effects for LiveEffects<'_> {
    fn replace_shortcuts(&self, shortcuts: &Shortcuts) -> IpcResult<()> {
        shortcuts::replace(self.app, shortcuts)
    }

    fn restore_shortcuts(&self, shortcuts: &Shortcuts) {
        shortcuts::restore(self.app, shortcuts);
    }

    fn set_launch_at_login(&self, enabled: bool) -> IpcResult<()> {
        set_launch_at_login(self.app, enabled)
    }

    fn persist(&self, settings: &Settings) -> std::io::Result<()> {
        store::save(self.path, settings)
    }
}

/// Applies `next` step by step; a failing step undoes the earlier ones so
/// `previous` stays fully in force.
fn apply(effects: &impl Effects, previous: &Settings, next: &Settings) -> IpcResult<()> {
    effects.replace_shortcuts(&next.shortcuts)?;
    if let Err(error) = effects.set_launch_at_login(next.launch_at_login) {
        effects.restore_shortcuts(&previous.shortcuts);
        return Err(error);
    }
    if let Err(error) = effects.persist(next) {
        log::error!("Settings could not be written: {error}");
        if let Err(rollback) = effects.set_launch_at_login(previous.launch_at_login) {
            log::error!("Launch at login could not be restored: {rollback}");
        }
        effects.restore_shortcuts(&previous.shortcuts);
        return Err(IpcError::new(
            SETTINGS_SAVE_FAILED,
            "Settings could not be saved.",
        ));
    }
    Ok(())
}

fn set_launch_at_login(app: &AppHandle, enabled: bool) -> IpcResult<()> {
    let launcher = app.autolaunch();
    let current = launcher.is_enabled().map_err(autostart_error)?;
    if current == enabled {
        return Ok(());
    }
    let changed = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    changed.map_err(autostart_error)
}

fn autostart_error(error: impl std::fmt::Display) -> IpcError {
    log::error!("Launch at login could not be changed: {error}");
    IpcError::new(AUTOSTART_FAILED, "Launch at login could not be changed.")
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// Records what the system holds; any step can be told to fail.
    struct FakeEffects {
        shortcuts: RefCell<Shortcuts>,
        launch_at_login: Cell<bool>,
        stored: RefCell<Option<Settings>>,
        fail_autostart: bool,
        fail_store: bool,
    }

    impl FakeEffects {
        fn holding(settings: &Settings) -> Self {
            Self {
                shortcuts: RefCell::new(settings.shortcuts.clone()),
                launch_at_login: Cell::new(settings.launch_at_login),
                stored: RefCell::new(None),
                fail_autostart: false,
                fail_store: false,
            }
        }
    }

    impl Effects for FakeEffects {
        fn replace_shortcuts(&self, shortcuts: &Shortcuts) -> IpcResult<()> {
            *self.shortcuts.borrow_mut() = shortcuts.clone();
            Ok(())
        }

        fn restore_shortcuts(&self, shortcuts: &Shortcuts) {
            *self.shortcuts.borrow_mut() = shortcuts.clone();
        }

        fn set_launch_at_login(&self, enabled: bool) -> IpcResult<()> {
            // Turning it on fails; turning it back off (a rollback) works.
            if self.fail_autostart && enabled {
                return Err(IpcError::new(AUTOSTART_FAILED, "refused"));
            }
            self.launch_at_login.set(enabled);
            Ok(())
        }

        fn persist(&self, settings: &Settings) -> std::io::Result<()> {
            if self.fail_store {
                return Err(std::io::Error::other("disk full"));
            }
            *self.stored.borrow_mut() = Some(settings.clone());
            Ok(())
        }
    }

    fn previous() -> Settings {
        Settings::default()
    }

    fn next() -> Settings {
        Settings {
            shortcuts: Shortcuts {
                toggle_panel: "Alt+Shift+K".into(),
                clipboard_history: "Alt+Shift+J".into(),
                ..Shortcuts::default()
            },
            launch_at_login: true,
            ..Settings::default()
        }
    }

    fn assert_holds(effects: &FakeEffects, settings: &Settings) {
        assert_eq!(*effects.shortcuts.borrow(), settings.shortcuts);
        assert_eq!(effects.launch_at_login.get(), settings.launch_at_login);
    }

    #[test]
    fn recording_changes_only_that_field_and_is_saved() {
        let current = next();
        let mut written = None;
        let changed = with_recording(&current, false, true, |settings| {
            written = Some(settings.clone());
            Ok(())
        })
        .unwrap();
        let mut expected = current.clone();
        expected.clipboard.enabled = false;
        assert_eq!(changed, expected);
        assert_eq!(written, Some(expected));
    }

    #[test]
    fn recording_is_not_written_over_a_file_that_could_not_be_used() {
        let changed = with_recording(&previous(), false, false, |_| {
            panic!("the user's settings file must not be replaced")
        })
        .unwrap();
        assert!(!changed.clipboard.enabled);
    }

    #[test]
    fn recording_is_not_written_while_quicklinks_were_left_out() {
        assert!(may_write(true, 0));
        assert!(!may_write(true, 2), "the left-out links would be lost");
        assert!(!may_write(false, 0));
        let changed = with_recording(&previous(), false, may_write(true, 2), |_| {
            panic!("the left-out quicklinks must stay in the file")
        })
        .unwrap();
        assert!(!changed.clipboard.enabled);
    }

    #[test]
    fn a_failed_recording_write_is_reported() {
        let error = with_recording(&previous(), false, true, |_| {
            Err(std::io::Error::other("disk full"))
        })
        .unwrap_err();
        assert_eq!(error.code, SETTINGS_SAVE_FAILED);
    }

    #[test]
    fn a_successful_save_applies_every_step() {
        let effects = FakeEffects::holding(&previous());
        apply(&effects, &previous(), &next()).unwrap();
        assert_holds(&effects, &next());
        assert_eq!(*effects.stored.borrow(), Some(next()));
    }

    #[test]
    fn an_autostart_failure_puts_the_shortcuts_back() {
        let effects = FakeEffects {
            fail_autostart: true,
            ..FakeEffects::holding(&previous())
        };
        let error = apply(&effects, &previous(), &next()).unwrap_err();
        assert_eq!(error.code, AUTOSTART_FAILED);
        assert_holds(&effects, &previous());
        assert_eq!(*effects.stored.borrow(), None);
    }

    #[test]
    fn a_store_failure_undoes_autostart_and_shortcuts() {
        let effects = FakeEffects {
            fail_store: true,
            ..FakeEffects::holding(&previous())
        };
        let error = apply(&effects, &previous(), &next()).unwrap_err();
        assert_eq!(error.code, SETTINGS_SAVE_FAILED);
        assert_eq!(error.message, "Settings could not be saved.");
        assert_holds(&effects, &previous());
    }
}
