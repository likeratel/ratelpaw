//! Switching the input source while the panel is open (`Settings.inputSource`).
//!
//! When the panel appears and the setting names a source other than the
//! current one, the current one is remembered and the chosen one selected.
//! When the panel hides by any path, the remembered one is selected again,
//! also if the user changed it by hand meanwhile, and forgotten. The state
//! is a single `Option` (`Switcher`), so a source is restored at most once
//! per switch and a reopening never remembers the panel's own source.
//!
//! Every system call runs on the main thread: macOS's Text Input Sources
//! API requires it, and on Windows the input language belongs to the
//! thread of the panel's window, which is the main thread. `panel_shown`
//! and `panel_hidden` are scheduled there in the order the panel is shown
//! and hidden (the event loop runs tasks in order), before the previous app
//! gets the focus back.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    error::{IpcError, IpcResult, OPEN_FAILED},
    panel::PANEL_LABEL,
    state::AppState,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as system;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

#[cfg(not(any(target_os = "macos", windows)))]
mod other;
#[cfg(not(any(target_os = "macos", windows)))]
use other as system;

#[cfg_attr(not(windows), allow(dead_code))]
pub mod windows_id;

/// Longest input source id accepted, in characters.
pub const MAX_ID_CHARS: usize = 256;
/// Longest name sent to the settings window, in characters; longer names
/// are cut.
pub const MAX_NAME_CHARS: usize = 100;
/// Most input sources listed.
pub const MAX_SOURCES: usize = 200;

/// An input source the user can choose (`list_input_sources`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct InputSource {
    pub id: String,
    pub name: String,
}

/// Whether `id` can be stored in `Settings.inputSource`: 1 to
/// `MAX_ID_CHARS` printable ASCII characters (space included) without
/// surrounding spaces. macOS ids are reverse-DNS names (custom keyboard
/// layouts may hold spaces); Windows ids follow `windows_id`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id.bytes().all(|byte| (b' '..=b'~').contains(&byte))
        && id.trim() == id
}

/// A name the system gave, made safe to show: control, format and line
/// separator characters (`scripts::is_deceptive`) dropped, surrounding spaces trimmed, at most
/// `MAX_NAME_CHARS`. `None` when nothing is left.
pub fn clean_name(name: &str) -> Option<String> {
    let kept: String = name
        .chars()
        .filter(|&c| !crate::scripts::is_deceptive(c))
        .collect();
    let trimmed = kept.trim();
    (!trimmed.is_empty()).then(|| trimmed.chars().take(MAX_NAME_CHARS).collect())
}

/// The sources as the settings window gets them: valid ids only, each
/// once, with a usable name, at most `MAX_SOURCES`.
pub fn cleaned(sources: impl IntoIterator<Item = (String, String)>) -> Vec<InputSource> {
    let mut listed: Vec<InputSource> = Vec::new();
    for (id, name) in sources {
        if listed.len() == MAX_SOURCES {
            break;
        }
        if !is_valid_id(&id) || listed.iter().any(|source| source.id == id) {
            continue;
        }
        let name = clean_name(&name).unwrap_or_else(|| id.clone());
        listed.push(InputSource { id, name });
    }
    listed
}

/// Why a source could not be selected.
#[derive(Debug, Eq, PartialEq)]
pub enum SelectError {
    /// It is not installed or enabled any more.
    Unavailable,
    /// The system refused; the text says why (for the log).
    Failed(String),
}

/// The system side, replaceable in tests.
pub trait Backend {
    /// The id of the input source in use, if it can be read.
    fn current(&self) -> Option<String>;
    fn select(&self, id: &str) -> Result<(), SelectError>;
}

/// What the panel changed: the source in use before it switched, while it
/// is switched.
#[derive(Debug, Default)]
pub struct Switcher {
    saved: Option<String>,
}

impl Switcher {
    /// The panel appeared. With `target` set, remembers the source in use
    /// (unless one is remembered already: the panel was not hidden in
    /// between, so that one is still the user's) and selects `target` if it
    /// is not in use. The source is remembered also when it already is the
    /// target, so a change the user makes while the panel is open is undone
    /// on hide.
    pub fn panel_shown(&mut self, target: Option<&str>, backend: &impl Backend) {
        let Some(target) = target else {
            return;
        };
        let Some(current) = backend.current() else {
            log::warn!("The input source in use could not be read; it is left alone.");
            return;
        };
        if current == target {
            if self.saved.is_none() {
                self.saved = Some(current);
            }
            return;
        }
        match backend.select(target) {
            Ok(()) => {
                if self.saved.is_none() {
                    self.saved = Some(current);
                }
            }
            Err(SelectError::Unavailable) => {
                log::warn!(
                    "The input source chosen for the panel is not available; it is left alone."
                );
            }
            Err(SelectError::Failed(reason)) => {
                log::warn!("The input source chosen for the panel could not be selected: {reason}");
            }
        }
    }

    /// The panel hid. Selects the source remembered when it appeared, if
    /// one is and it is not in use, and forgets it either way.
    pub fn panel_hidden(&mut self, backend: &impl Backend) {
        let Some(saved) = self.saved.take() else {
            return;
        };
        if backend.current().as_deref() == Some(saved.as_str()) {
            return;
        }
        if let Err(error) = backend.select(&saved) {
            log::warn!("The input source in use before the panel opened could not be selected again: {error:?}");
        }
    }

    #[cfg(test)]
    fn saved(&self) -> Option<&str> {
        self.saved.as_deref()
    }
}

/// The switch state, touched only on the main thread.
#[derive(Default)]
pub struct InputSourceState(Mutex<Switcher>);

impl InputSourceState {
    fn with<R>(&self, action: impl FnOnce(&mut Switcher) -> R) -> R {
        let mut switcher = self.0.lock().unwrap_or_else(|poisoned| {
            log::error!("Recovering the input source state after a panic.");
            poisoned.into_inner()
        });
        action(&mut switcher)
    }
}

/// Runs `action` on the main thread (at once when called there), after
/// everything scheduled before it.
fn on_main_thread(app: &AppHandle, action: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || action(&handle)) {
        log::error!("Could not schedule an input source change: {error}");
    }
}

/// The panel became visible: switches to `Settings.inputSource`.
pub fn panel_shown(app: &AppHandle) {
    let target = app.state::<AppState>().settings().input_source;
    if target.is_none() {
        // Nothing to switch; a switch still in effect is undone on hide.
        return;
    }
    on_main_thread(app, move |app| {
        // The panel may have hidden again (it lost the focus at once)
        // before this ran; switching now would leave the source changed.
        let visible = app
            .get_webview_window(PANEL_LABEL)
            .is_some_and(|window| window.is_visible().unwrap_or(false));
        if !visible {
            return;
        }
        let Some(backend) = system::Native::for_panel(app) else {
            return;
        };
        if let Some(state) = app.try_state::<InputSourceState>() {
            state.with(|switcher| switcher.panel_shown(target.as_deref(), &backend));
        }
    });
}

/// The panel was hidden: puts back the source it switched from. Schedule
/// it before giving the previous app the focus back.
pub fn panel_hidden(app: &AppHandle) {
    on_main_thread(app, |app| {
        let Some(state) = app.try_state::<InputSourceState>() else {
            return;
        };
        let Some(backend) = system::Native::for_panel(app) else {
            return;
        };
        state.with(|switcher| switcher.panel_hidden(&backend));
    });
}

/// The app is exiting (quit, restart, the tray's Quit): puts back the source
/// the panel switched from, at once. Runs on the main thread, from the
/// event loop's exit event; a source is restored once, whichever of this
/// and a hide comes first.
pub fn restore_before_exit(app: &AppHandle) {
    let Some(state) = app.try_state::<InputSourceState>() else {
        return;
    };
    let Some(backend) = system::Native::for_panel(app) else {
        return;
    };
    state.with(|switcher| switcher.panel_hidden(&backend));
}

/// The input sources the user can choose now, for the settings window.
pub async fn list(app: &AppHandle) -> IpcResult<Vec<InputSource>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    on_main_thread(app, move |_| {
        // The receiver is gone only if the command was dropped.
        let _ = sender.send(system::list());
    });
    let listed = receiver.await.map_err(|error| {
        log::error!("Listing the input sources ended without an answer: {error}");
        IpcError::new(OPEN_FAILED, "The input sources could not be listed.")
    })?;
    Ok(cleaned(listed))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// The system's input source, with the ids it can select.
    struct FakeSystem {
        current: RefCell<Option<String>>,
        installed: Vec<&'static str>,
        fail: bool,
        selections: Cell<usize>,
    }

    impl FakeSystem {
        fn using(current: &str) -> Self {
            Self {
                current: RefCell::new(Some(current.into())),
                installed: vec!["abc", "korean", "japanese"],
                fail: false,
                selections: Cell::new(0),
            }
        }

        fn current(&self) -> String {
            self.current.borrow().clone().unwrap_or_default()
        }

        /// The user picks another source by hand.
        fn user_selects(&self, id: &str) {
            *self.current.borrow_mut() = Some(id.into());
        }
    }

    impl Backend for FakeSystem {
        fn current(&self) -> Option<String> {
            self.current.borrow().clone()
        }

        fn select(&self, id: &str) -> Result<(), SelectError> {
            if !self.installed.contains(&id) {
                return Err(SelectError::Unavailable);
            }
            if self.fail {
                return Err(SelectError::Failed("refused".into()));
            }
            self.selections.set(self.selections.get() + 1);
            *self.current.borrow_mut() = Some(id.into());
            Ok(())
        }
    }

    #[test]
    fn switches_while_open_and_restores_once_on_hide() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        assert_eq!(system.current(), "korean");
        assert_eq!(switcher.saved(), Some("abc"));
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "abc");
        assert_eq!(switcher.saved(), None);
        // A second hide (Esc, then the focus loss it causes) does nothing.
        system.user_selects("japanese");
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "japanese");
        assert_eq!(system.selections.get(), 2);
    }

    #[test]
    fn restores_the_original_even_after_the_user_changed_it_while_open() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        system.user_selects("japanese");
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "abc");
    }

    #[test]
    fn a_target_already_in_use_is_not_selected_again_but_remembered() {
        let system = FakeSystem::using("korean");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        assert_eq!(switcher.saved(), Some("korean"));
        assert_eq!(system.selections.get(), 0);
        // Closing without a change selects nothing.
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "korean");
        assert_eq!(system.selections.get(), 0);
        assert_eq!(switcher.saved(), None);
    }

    #[test]
    fn a_change_made_while_open_is_undone_even_when_nothing_was_switched() {
        let system = FakeSystem::using("korean");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        // The user switches by hand while the panel is open; closing puts
        // back the source in use before it opened.
        system.user_selects("abc");
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "korean");
        assert_eq!(system.selections.get(), 1);
    }

    #[test]
    fn without_a_target_nothing_is_remembered_or_restored() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(None, &system);
        assert_eq!(switcher.saved(), None);
        system.user_selects("korean");
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "korean");
        assert_eq!(system.selections.get(), 0);
    }

    #[test]
    fn an_exit_after_a_hide_restores_nothing_more() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        // Quit while open: the exit restores (`restore_before_exit` runs
        // `panel_hidden`), and the hide that may follow does nothing.
        switcher.panel_hidden(&system);
        system.user_selects("japanese");
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "japanese");
        assert_eq!(system.selections.get(), 2);
    }

    #[test]
    fn a_reopening_without_a_hide_keeps_the_users_source() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        // Shown again without a hide in between (it never reached us): the
        // remembered source stays the user's, not the panel's own.
        system.user_selects("japanese");
        switcher.panel_shown(Some("korean"), &system);
        assert_eq!(system.current(), "korean");
        assert_eq!(switcher.saved(), Some("abc"));
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "abc");
    }

    #[test]
    fn each_opening_remembers_the_source_in_use_then() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        switcher.panel_hidden(&system);
        system.user_selects("japanese");
        switcher.panel_shown(Some("korean"), &system);
        assert_eq!(switcher.saved(), Some("japanese"));
        switcher.panel_hidden(&system);
        assert_eq!(system.current(), "japanese");
    }

    #[test]
    fn a_missing_or_refused_source_changes_nothing() {
        let system = FakeSystem::using("abc");
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("gone"), &system);
        assert_eq!(switcher.saved(), None);
        assert_eq!(system.current(), "abc");
        switcher.panel_hidden(&system);
        assert_eq!(system.selections.get(), 0);

        let refusing = FakeSystem {
            fail: true,
            ..FakeSystem::using("abc")
        };
        switcher.panel_shown(Some("korean"), &refusing);
        assert_eq!(switcher.saved(), None);
        assert_eq!(refusing.current(), "abc");
    }

    #[test]
    fn an_unreadable_current_source_is_not_switched() {
        let system = FakeSystem::using("abc");
        *system.current.borrow_mut() = None;
        let mut switcher = Switcher::default();
        switcher.panel_shown(Some("korean"), &system);
        assert_eq!(switcher.saved(), None);
        assert_eq!(system.selections.get(), 0);
    }

    #[test]
    fn ids_are_printable_ascii_of_bounded_length() {
        for id in [
            "com.apple.keylayout.ABC",
            "com.apple.inputmethod.Korean.2SetKorean",
            "hkl:04120412:alpha",
            "org.unknown.keylayout.My Layout",
        ] {
            assert!(is_valid_id(id), "{id}");
        }
        let long = "a".repeat(MAX_ID_CHARS + 1);
        for id in [
            "", " abc", "abc ", "a\tb", "a\nb", "한글", "a\u{7f}b", &long,
        ] {
            assert!(!is_valid_id(id), "{id:?}");
        }
        assert!(is_valid_id(&"a".repeat(MAX_ID_CHARS)));
    }

    #[test]
    fn listed_sources_are_cleaned() {
        let sources = cleaned([
            ("com.apple.keylayout.ABC".to_owned(), "ABC".to_owned()),
            ("com.apple.keylayout.ABC".to_owned(), "Twice".to_owned()),
            ("bad\nid".to_owned(), "Bad".to_owned()),
            ("korean".to_owned(), " 2-Set\u{202e} Korean\n".to_owned()),
            ("nameless".to_owned(), "\u{200b}".to_owned()),
            ("long".to_owned(), "x".repeat(MAX_NAME_CHARS + 5)),
        ]);
        let ids: Vec<&str> = sources.iter().map(|source| source.id.as_str()).collect();
        assert_eq!(
            ids,
            ["com.apple.keylayout.ABC", "korean", "nameless", "long"]
        );
        assert_eq!(sources[0].name, "ABC");
        assert_eq!(sources[1].name, "2-Set Korean");
        assert_eq!(sources[2].name, "nameless");
        assert_eq!(sources[3].name.chars().count(), MAX_NAME_CHARS);
        let many = cleaned((0..MAX_SOURCES + 10).map(|index| (format!("s{index}"), "S".into())));
        assert_eq!(many.len(), MAX_SOURCES);
    }
}
