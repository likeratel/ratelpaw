//! Shared application state.
//!
//! Locking rules:
//! - The `std` mutexes guard plain data and are held only for a copy or an
//!   assignment, never across a window, tray or shortcut call.
//! - `saving`, `panel` and `permission_notice` are async mutexes that
//!   serialize multi-step changes (shortcut re-registration, showing or
//!   hiding the panel, creating the Accessibility notice). They are only
//!   taken from async tasks, never on the main thread, because those steps
//!   wait for the main thread.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex, MutexGuard,
    },
    time::Instant,
};

use tauri::async_runtime::Mutex as AsyncMutex;

use crate::{
    launcher::Locale,
    panel::{PanelMode, ShownMode},
    platform::PreviousFocus,
    settings::Settings,
};

pub struct AppState {
    pub settings_path: PathBuf,
    settings: Mutex<Settings>,
    previous_focus: Mutex<Option<PreviousFocus>>,
    /// False while `settings` are defaults standing in for a settings file
    /// that could not be read, until the user saves.
    settings_trusted: AtomicBool,
    /// Counts the times the panel was shown after being hidden, so work
    /// that outlives one opening (a script) can tell whether the panel on
    /// screen is still the one it started in.
    panel_openings: AtomicU64,
    /// Stored quicklinks left out at launch because they could not be
    /// used; zero once the user saves settings.
    dropped_quicklinks: AtomicUsize,
    /// The mode the panel shows (or showed last), so a mode's shortcut can
    /// tell a switch from a second press.
    panel_mode: Mutex<ShownMode>,
    pub saving: AsyncMutex<()>,
    pub panel: AsyncMutex<()>,
    pub permission_notice: AsyncMutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| {
        log::error!("Recovering state after a panic while it was locked.");
        poisoned.into_inner()
    })
}

impl AppState {
    pub fn new(settings_path: PathBuf, settings: Settings, settings_trusted: bool) -> Self {
        Self {
            settings_path,
            settings: Mutex::new(settings),
            previous_focus: Mutex::new(None),
            settings_trusted: AtomicBool::new(settings_trusted),
            panel_openings: AtomicU64::new(0),
            dropped_quicklinks: AtomicUsize::new(0),
            panel_mode: Mutex::new(ShownMode {
                mode: PanelMode::Launcher,
                since: Instant::now(),
            }),
            saving: AsyncMutex::new(()),
            panel: AsyncMutex::new(()),
            permission_notice: AsyncMutex::new(()),
        }
    }

    pub fn shown_mode(&self) -> ShownMode {
        *lock(&self.panel_mode)
    }

    /// The panel enters `mode` now (it opened in it, or switched to it).
    pub fn enter_panel_mode(&self, mode: PanelMode) {
        *lock(&self.panel_mode) = ShownMode {
            mode,
            since: Instant::now(),
        };
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn set_settings(&self, settings: Settings) {
        *lock(&self.settings) = settings;
    }

    /// The language of the core's own text (the tray menu, the settings
    /// window's title, dialogs), from `Settings.language`.
    pub fn locale(&self) -> Locale {
        let language = lock(&self.settings).language;
        language.locale()
    }

    /// Whether the settings came from the user (loaded, first run, or
    /// saved) rather than standing in for an unreadable file.
    pub fn settings_trusted(&self) -> bool {
        self.settings_trusted.load(Ordering::Acquire)
    }

    pub fn mark_settings_trusted(&self) {
        self.settings_trusted.store(true, Ordering::Release);
    }

    pub fn dropped_quicklinks(&self) -> usize {
        self.dropped_quicklinks.load(Ordering::Acquire)
    }

    pub fn set_dropped_quicklinks(&self, count: usize) {
        self.dropped_quicklinks.store(count, Ordering::Release);
    }

    pub fn panel_opening(&self) -> u64 {
        self.panel_openings.load(Ordering::Acquire)
    }

    pub fn count_panel_opening(&self) {
        self.panel_openings.fetch_add(1, Ordering::AcqRel);
    }

    /// Remembers the app that was in front before the panel opened.
    pub fn remember_focus(&self, focus: Option<PreviousFocus>) {
        *lock(&self.previous_focus) = focus;
    }

    pub fn has_previous_focus(&self) -> bool {
        lock(&self.previous_focus).is_some()
    }

    /// The app that was in front before the panel opened, kept for the
    /// panel to give back the focus.
    pub fn previous_focus(&self) -> Option<PreviousFocus> {
        *lock(&self.previous_focus)
    }

    pub fn take_focus(&self) -> Option<PreviousFocus> {
        lock(&self.previous_focus).take()
    }
}
