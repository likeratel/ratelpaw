//! Persisted settings model and validation (`Settings` in `CONTRACT.md`).
//!
//! Fields added after 0.1.0 must carry a `#[serde(default)]` so an older
//! settings file keeps loading; unknown fields are still rejected.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::{Modifiers, Shortcut};

use crate::{quicklink::Quicklink, web_search::WebSearchSettings, window::WindowCommand};

pub const SETTINGS_VERSION: u32 = 1;

/// Spotlight owns Cmd+Space on macOS until the user turns it off; the panel
/// asks for it anyway and explains how to free it when registration fails.
#[cfg(target_os = "macos")]
pub const DEFAULT_TOGGLE_PANEL: &str = "CmdOrCtrl+Space";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_TOGGLE_PANEL: &str = "Alt+Space";

/// A global shortcut must hold at least one of these; Shift alone is not enough.
const PRIMARY_MODIFIERS: Modifiers = Modifiers::SUPER
    .union(Modifiers::CONTROL)
    .union(Modifiers::ALT);

/// Opens clipboard history. ⌘⇧C on macOS ("C" for clipboard; a few apps use
/// it, such as Chrome DevTools' element picker, and the global shortcut wins
/// there; users can change it in settings). Alt+Shift+V on Windows (Win+V is
/// the system's own history, Ctrl+Shift+V pastes plain text in browsers,
/// Ctrl+Shift+C opens browser DevTools, and Ctrl+Alt is AltGr on many
/// keyboard layouts).
#[cfg(target_os = "macos")]
pub const DEFAULT_CLIPBOARD_HISTORY: &str = "CmdOrCtrl+Shift+C";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_CLIPBOARD_HISTORY: &str = "Alt+Shift+V";

/// Window management shortcuts, in `ShortcutAction::WINDOW` order.
///
/// macOS: ⌃⌥ with the arrows, Return and C, and ⌃⌥⌘→. Windows: Ctrl+Alt+Shift with the arrows,
/// Enter, Home and PageDown. Win+arrows are the system's own Snap keys, and
/// Ctrl+Alt is AltGr on many layouts; with only non-character keys AltGr
/// cannot type anything with these, and Shift keeps them clear of the
/// Ctrl+Alt+arrow keys that some graphics drivers use to rotate the screen.
#[cfg(target_os = "macos")]
pub const DEFAULT_WINDOW_SHORTCUTS: [&str; 7] = [
    "Ctrl+Alt+Left",
    "Ctrl+Alt+Right",
    "Ctrl+Alt+Up",
    "Ctrl+Alt+Down",
    "Ctrl+Alt+Enter",
    "Ctrl+Alt+C",
    "CmdOrCtrl+Ctrl+Alt+Right",
];
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_WINDOW_SHORTCUTS: [&str; 7] = [
    "Ctrl+Alt+Shift+Left",
    "Ctrl+Alt+Shift+Right",
    "Ctrl+Alt+Shift+Up",
    "Ctrl+Alt+Shift+Down",
    "Ctrl+Alt+Shift+Enter",
    "Ctrl+Alt+Shift+Home",
    "Ctrl+Alt+Shift+PageDown",
];

/// Whitespace as JavaScript's `\s` and `String.prototype.trim` see it:
/// Unicode White_Space plus U+FEFF. The settings form validates with those,
/// so the core uses the same set and both accept the same text.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Whether `text` starts or ends with a space (`is_space`).
pub fn has_surrounding_space(text: &str) -> bool {
    text.trim_matches(is_space) != text
}

/// Retention defaults and the ranges `validate` accepts.
pub const DEFAULT_MAX_ITEMS: u32 = 500;
pub const DEFAULT_MAX_DAYS: u32 = 30;
pub const MAX_ITEMS_RANGE: std::ops::RangeInclusive<u32> = 1..=5000;
pub const MAX_DAYS_RANGE: std::ops::RangeInclusive<u32> = 1..=365;
pub const MAX_EXCLUDED_APPS: usize = 100;
pub const MAX_EXCLUDED_APP_CHARS: usize = 255;

/// Password managers whose copies are never recorded: bundle ids on macOS,
/// executable names on Windows (compared case-insensitively). Keep in step
/// with `defaultExcludedApps` in `src/bridge/types.ts`.
///
/// The macOS ids added in unit 3's review come from the preference files
/// that the apps' Homebrew casks remove on uninstall (KeePassXC, Enpass,
/// MacPass, Proton Pass, NordPass, Keeper, RoboForm, LastPass desktop),
/// from the App Store's public lookup API (Strongbox's four editions,
/// Secrets, Dashlane) or, for Passwords, from the installed app. Windows
/// executable names other than the original six could not be checked and
/// are left out; users can add them in Settings.
#[cfg(target_os = "macos")]
pub const DEFAULT_EXCLUDED_APPS: &[&str] = &[
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "com.agilebits.onepassword-osx",
    "com.bitwarden.desktop",
    "com.apple.keychainaccess",
    "com.apple.Passwords",
    "org.keepassx.keepassxc",
    "org.keepassxc.keepassxc",
    "com.dashlane.dashlanephonefinal",
    "com.lastpass.LastPass",
    "com.lastpass.lastpassmacdesktop",
    "in.sinew.Enpass-Desktop",
    "com.hicknhacksoftware.MacPass",
    "me.proton.pass.electron",
    "com.nordsec.nordpass",
    "com.keepersecurity.passwordmanager",
    "com.sibersystems.RoboFormMac",
    "com.markmcguill.strongbox",
    "com.markmcguill.strongbox.pro",
    "com.markmcguill.strongbox.mac",
    "com.markmcguill.strongbox.graphene",
    "com.outercorner.Secrets",
];
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_EXCLUDED_APPS: &[&str] = &[
    "1Password.exe",
    "Bitwarden.exe",
    "KeePassXC.exe",
    "KeePass.exe",
    "Dashlane.exe",
    "LastPass.exe",
];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", from = "StoredShortcuts")]
pub struct Shortcuts {
    /// Tauri accelerator string; "" disables the shortcut.
    pub toggle_panel: String,
    /// Added in unit 3; files written before it get the default.
    pub clipboard_history: String,
    /// Window management, added in unit 4; files written before them get
    /// the defaults.
    pub window_left_half: String,
    pub window_right_half: String,
    pub window_top_half: String,
    pub window_bottom_half: String,
    pub window_maximize: String,
    pub window_center: String,
    pub window_next_display: String,
}

/// `Shortcuts` as a settings file may hold them: before unit 3 only
/// `togglePanel` existed, before unit 4 no window shortcut.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredShortcuts {
    toggle_panel: String,
    clipboard_history: Option<String>,
    window_left_half: Option<String>,
    window_right_half: Option<String>,
    window_top_half: Option<String>,
    window_bottom_half: Option<String>,
    window_maximize: Option<String>,
    window_center: Option<String>,
    window_next_display: Option<String>,
}

impl From<StoredShortcuts> for Shortcuts {
    /// A missing shortcut gets its default, unless that key combination is
    /// already used by a shortcut the file has (or one filled in before it):
    /// then it starts unset, so the file still loads and the user's own
    /// shortcuts keep working.
    fn from(stored: StoredShortcuts) -> Self {
        let mut slots = [
            (ShortcutAction::ClipboardHistory, stored.clipboard_history),
            (ShortcutAction::WindowLeftHalf, stored.window_left_half),
            (ShortcutAction::WindowRightHalf, stored.window_right_half),
            (ShortcutAction::WindowTopHalf, stored.window_top_half),
            (ShortcutAction::WindowBottomHalf, stored.window_bottom_half),
            (ShortcutAction::WindowMaximize, stored.window_maximize),
            (ShortcutAction::WindowCenter, stored.window_center),
            (
                ShortcutAction::WindowNextDisplay,
                stored.window_next_display,
            ),
        ];
        let mut taken: Vec<u32> = std::iter::once(stored.toggle_panel.as_str())
            .chain(slots.iter().filter_map(|(_, stored)| stored.as_deref()))
            .filter_map(shortcut_id)
            .collect();
        let mut shortcuts = Self {
            toggle_panel: stored.toggle_panel,
            ..Self::empty()
        };
        for (action, stored) in &mut slots {
            let accelerator = stored.take().unwrap_or_else(|| {
                let default = default_accelerator(*action);
                match shortcut_id(default) {
                    Some(id) if !taken.contains(&id) => {
                        taken.push(id);
                        default.to_owned()
                    }
                    _ => String::new(),
                }
            });
            *shortcuts.slot(*action) = accelerator;
        }
        shortcuts
    }
}

fn shortcut_id(accelerator: &str) -> Option<u32> {
    Shortcut::from_str(accelerator)
        .ok()
        .map(|shortcut| shortcut.id())
}

/// The default accelerator of `action` on this platform.
pub fn default_accelerator(action: ShortcutAction) -> &'static str {
    match action {
        ShortcutAction::TogglePanel => DEFAULT_TOGGLE_PANEL,
        ShortcutAction::ClipboardHistory => DEFAULT_CLIPBOARD_HISTORY,
        ShortcutAction::WindowLeftHalf => DEFAULT_WINDOW_SHORTCUTS[0],
        ShortcutAction::WindowRightHalf => DEFAULT_WINDOW_SHORTCUTS[1],
        ShortcutAction::WindowTopHalf => DEFAULT_WINDOW_SHORTCUTS[2],
        ShortcutAction::WindowBottomHalf => DEFAULT_WINDOW_SHORTCUTS[3],
        ShortcutAction::WindowMaximize => DEFAULT_WINDOW_SHORTCUTS[4],
        ShortcutAction::WindowCenter => DEFAULT_WINDOW_SHORTCUTS[5],
        ShortcutAction::WindowNextDisplay => DEFAULT_WINDOW_SHORTCUTS[6],
    }
}

/// Clipboard history (`Settings.clipboard` in `CONTRACT.md`). Every field
/// has a default, so an older settings file without it keeps loading.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ClipboardSettings {
    /// Whether new copies are recorded; false pauses recording.
    pub enabled: bool,
    pub max_items: u32,
    pub max_days: u32,
    /// Bundle ids (macOS) or executable names (Windows).
    pub excluded_apps: Vec<String>,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_items: DEFAULT_MAX_ITEMS,
            max_days: DEFAULT_MAX_DAYS,
            excluded_apps: DEFAULT_EXCLUDED_APPS
                .iter()
                .map(|app| (*app).to_owned())
                .collect(),
        }
    }
}

/// Whether `app` can be an entry of `excludedApps`: 1 to
/// `MAX_EXCLUDED_APP_CHARS` characters without surrounding spaces or
/// control characters.
pub fn excluded_app_well_formed(app: &str) -> bool {
    !app.is_empty()
        && !has_surrounding_space(app)
        && app.chars().count() <= MAX_EXCLUDED_APP_CHARS
        && !app.chars().any(char::is_control)
}

/// Whether `id` is made of the characters of a reverse-DNS bundle
/// identifier (`A-Z a-z 0-9 . -`), as an app picked in the settings window
/// must be on macOS. Typed entries are not held to this.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_bundle_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Whether `name` is an executable's file name (`….exe`, any case), as an
/// app picked in the settings window must be on Windows.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn is_executable_name(name: &str) -> bool {
    name.len() > ".exe".len() && name.to_ascii_lowercase().ends_with(".exe")
}

impl ClipboardSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !MAX_ITEMS_RANGE.contains(&self.max_items) {
            return Err(format!(
                "clipboard.maxItems must be between {} and {}.",
                MAX_ITEMS_RANGE.start(),
                MAX_ITEMS_RANGE.end()
            ));
        }
        if !MAX_DAYS_RANGE.contains(&self.max_days) {
            return Err(format!(
                "clipboard.maxDays must be between {} and {}.",
                MAX_DAYS_RANGE.start(),
                MAX_DAYS_RANGE.end()
            ));
        }
        if self.excluded_apps.len() > MAX_EXCLUDED_APPS {
            return Err(format!(
                "clipboard.excludedApps can hold at most {MAX_EXCLUDED_APPS} apps."
            ));
        }
        for app in &self.excluded_apps {
            if !excluded_app_well_formed(app) {
                return Err(format!(
                    "clipboard.excludedApps entries must be 1 to {MAX_EXCLUDED_APP_CHARS} characters without surrounding spaces."
                ));
            }
        }
        Ok(())
    }
}

/// Longest script folder path accepted, in characters.
pub const MAX_SCRIPT_FOLDER_CHARS: usize = 1024;

/// Script commands (`Settings.scripts` in `CONTRACT.md`). Added in unit 5;
/// files written before it get the defaults.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ScriptSettings {
    /// An absolute folder, or `None` for the default `<app data>/scripts`.
    pub folder: Option<String>,
}

impl ScriptSettings {
    pub fn validate(&self) -> Result<(), String> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let well_formed = !folder.is_empty()
            && folder.chars().count() <= MAX_SCRIPT_FOLDER_CHARS
            && !folder.chars().any(char::is_control)
            && std::path::Path::new(folder).is_absolute();
        if well_formed {
            Ok(())
        } else {
            Err(format!(
                "scripts.folder must be an absolute path of at most {MAX_SCRIPT_FOLDER_CHARS} characters, or null."
            ))
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub version: u32,
    pub shortcuts: Shortcuts,
    pub launch_at_login: bool,
    /// Added in unit 3; files written before it get the defaults.
    #[serde(default)]
    pub clipboard: ClipboardSettings,
    /// Added in unit 5; files written before it get the defaults.
    #[serde(default)]
    pub scripts: ScriptSettings,
    /// Added in unit 5; files written before it have none. There is no
    /// default link: a web search shipped by default would send what the
    /// user typed to a third party with one stray Enter, and ratelpaw uses
    /// no network unless the user set that up.
    #[serde(default)]
    pub quicklinks: Vec<Quicklink>,
    /// The engine of the panel's web search items. Added after 0.1.0;
    /// files written before it get the default (Google). Nothing is sent
    /// until the user runs one of those items.
    #[serde(default)]
    pub web_search: WebSearchSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            shortcuts: Shortcuts::default(),
            launch_at_login: false,
            clipboard: ClipboardSettings::default(),
            scripts: ScriptSettings::default(),
            quicklinks: Vec::new(),
            web_search: WebSearchSettings::default(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != SETTINGS_VERSION {
            return Err(format!("version must be {SETTINGS_VERSION}."));
        }
        self.clipboard.validate()?;
        self.scripts.validate()?;
        crate::quicklink::validate_all(&self.quicklinks)?;
        self.web_search.validate()?;
        self.shortcuts.parsed().map(drop)
    }
}

/// The global shortcut actions, in a fixed order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutAction {
    TogglePanel,
    ClipboardHistory,
    WindowLeftHalf,
    WindowRightHalf,
    WindowTopHalf,
    WindowBottomHalf,
    WindowMaximize,
    WindowCenter,
    WindowNextDisplay,
}

impl ShortcutAction {
    pub const ALL: [Self; 9] = [
        Self::TogglePanel,
        Self::ClipboardHistory,
        Self::WindowLeftHalf,
        Self::WindowRightHalf,
        Self::WindowTopHalf,
        Self::WindowBottomHalf,
        Self::WindowMaximize,
        Self::WindowCenter,
        Self::WindowNextDisplay,
    ];

    /// The window preset this shortcut applies, if it is a window shortcut.
    pub fn window_command(self) -> Option<WindowCommand> {
        match self {
            Self::TogglePanel | Self::ClipboardHistory => None,
            Self::WindowLeftHalf => Some(WindowCommand::LeftHalf),
            Self::WindowRightHalf => Some(WindowCommand::RightHalf),
            Self::WindowTopHalf => Some(WindowCommand::TopHalf),
            Self::WindowBottomHalf => Some(WindowCommand::BottomHalf),
            Self::WindowMaximize => Some(WindowCommand::Maximize),
            Self::WindowCenter => Some(WindowCommand::Center),
            Self::WindowNextDisplay => Some(WindowCommand::NextDisplay),
        }
    }
}

impl Default for Shortcuts {
    fn default() -> Self {
        let mut shortcuts = Self::empty();
        for action in ShortcutAction::ALL {
            *shortcuts.slot(action) = default_accelerator(action).to_owned();
        }
        shortcuts
    }
}

impl Shortcuts {
    /// Every shortcut disabled.
    fn empty() -> Self {
        Self {
            toggle_panel: String::new(),
            clipboard_history: String::new(),
            window_left_half: String::new(),
            window_right_half: String::new(),
            window_top_half: String::new(),
            window_bottom_half: String::new(),
            window_maximize: String::new(),
            window_center: String::new(),
            window_next_display: String::new(),
        }
    }

    fn slot(&mut self, action: ShortcutAction) -> &mut String {
        match action {
            ShortcutAction::TogglePanel => &mut self.toggle_panel,
            ShortcutAction::ClipboardHistory => &mut self.clipboard_history,
            ShortcutAction::WindowLeftHalf => &mut self.window_left_half,
            ShortcutAction::WindowRightHalf => &mut self.window_right_half,
            ShortcutAction::WindowTopHalf => &mut self.window_top_half,
            ShortcutAction::WindowBottomHalf => &mut self.window_bottom_half,
            ShortcutAction::WindowMaximize => &mut self.window_maximize,
            ShortcutAction::WindowCenter => &mut self.window_center,
            ShortcutAction::WindowNextDisplay => &mut self.window_next_display,
        }
    }

    pub fn accelerator(&self, action: ShortcutAction) -> &str {
        match action {
            ShortcutAction::TogglePanel => &self.toggle_panel,
            ShortcutAction::ClipboardHistory => &self.clipboard_history,
            ShortcutAction::WindowLeftHalf => &self.window_left_half,
            ShortcutAction::WindowRightHalf => &self.window_right_half,
            ShortcutAction::WindowTopHalf => &self.window_top_half,
            ShortcutAction::WindowBottomHalf => &self.window_bottom_half,
            ShortcutAction::WindowMaximize => &self.window_maximize,
            ShortcutAction::WindowCenter => &self.window_center,
            ShortcutAction::WindowNextDisplay => &self.window_next_display,
        }
    }

    /// Non-empty accelerators paired with their action.
    pub fn bindings(&self) -> Vec<(ShortcutAction, &str)> {
        ShortcutAction::ALL
            .into_iter()
            .map(|action| (action, self.accelerator(action)))
            .filter(|(_, accelerator)| !accelerator.is_empty())
            .collect()
    }

    /// Parses every non-empty accelerator. Each needs Super/Cmd, Ctrl or Alt
    /// (a bare key or Shift+key would swallow normal typing everywhere), and
    /// two actions may not share a shortcut.
    pub fn parsed(&self) -> Result<Vec<(ShortcutAction, Shortcut)>, String> {
        let mut parsed: Vec<(ShortcutAction, Shortcut)> = Vec::new();
        for (action, accelerator) in self.bindings() {
            let shortcut = Shortcut::from_str(accelerator)
                .map_err(|_| format!("\"{accelerator}\" is not a valid shortcut."))?;
            if !shortcut.mods.intersects(PRIMARY_MODIFIERS) {
                return Err(format!(
                    "\"{accelerator}\" needs Command, Control or Option/Alt."
                ));
            }
            if parsed
                .iter()
                .any(|(_, existing)| existing.id() == shortcut.id())
            {
                return Err(format!(
                    "\"{accelerator}\" is assigned to more than one action."
                ));
            }
            parsed.push((action, shortcut));
        }
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(update: impl FnOnce(&mut Settings)) -> Settings {
        let mut settings = Settings::default();
        update(&mut settings);
        settings
    }

    #[test]
    fn defaults_match_the_contract_and_are_valid() {
        let settings = Settings::default();
        assert!(settings.validate().is_ok());
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "version": 1,
                "shortcuts": {
                    "togglePanel": DEFAULT_TOGGLE_PANEL,
                    "clipboardHistory": DEFAULT_CLIPBOARD_HISTORY,
                    "windowLeftHalf": DEFAULT_WINDOW_SHORTCUTS[0],
                    "windowRightHalf": DEFAULT_WINDOW_SHORTCUTS[1],
                    "windowTopHalf": DEFAULT_WINDOW_SHORTCUTS[2],
                    "windowBottomHalf": DEFAULT_WINDOW_SHORTCUTS[3],
                    "windowMaximize": DEFAULT_WINDOW_SHORTCUTS[4],
                    "windowCenter": DEFAULT_WINDOW_SHORTCUTS[5],
                    "windowNextDisplay": DEFAULT_WINDOW_SHORTCUTS[6]
                },
                "launchAtLogin": false,
                "clipboard": {
                    "enabled": true,
                    "maxItems": 500,
                    "maxDays": 30,
                    "excludedApps": DEFAULT_EXCLUDED_APPS
                },
                "scripts": { "folder": null },
                "quicklinks": [],
                "webSearch": { "engine": "google", "customUrl": "" }
            })
        );
    }

    #[test]
    fn a_settings_file_from_before_scripts_and_quicklinks_still_loads() {
        // What unit 4 wrote.
        let old = serde_json::json!({
            "version": 1,
            "shortcuts": Shortcuts::default(),
            "launchAtLogin": true,
            "clipboard": ClipboardSettings::default()
        });
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.scripts, ScriptSettings::default());
        assert!(settings.quicklinks.is_empty());
        // `scripts` without its field is the default too.
        let partial = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Space" },
            "launchAtLogin": false,
            "scripts": {}
        });
        let settings: Settings = serde_json::from_value(partial).unwrap();
        assert_eq!(settings.scripts.folder, None);
        let unknown = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Space" },
            "launchAtLogin": false,
            "scripts": { "folder": null, "watch": true }
        });
        assert!(serde_json::from_value::<Settings>(unknown).is_err());
    }

    #[test]
    fn a_settings_file_from_before_web_search_still_loads() {
        // What the first release wrote: everything but `webSearch`.
        let old = serde_json::json!({
            "version": 1,
            "shortcuts": Shortcuts::default(),
            "launchAtLogin": false,
            "clipboard": ClipboardSettings::default(),
            "scripts": { "folder": null },
            "quicklinks": []
        });
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.web_search, WebSearchSettings::default());
        assert_eq!(
            settings.web_search.engine,
            crate::web_search::SearchEngine::Google
        );
        // Saved again, it gains the field.
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            saved["webSearch"],
            serde_json::json!({ "engine": "google", "customUrl": "" })
        );
        let custom = with(|s| {
            s.web_search = WebSearchSettings {
                engine: crate::web_search::SearchEngine::Custom,
                custom_url: "https://example.com/?q={query}".into(),
            }
        });
        assert!(custom.validate().is_ok());
        let text = serde_json::to_string(&custom).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), custom);
        let broken = with(|s| {
            s.web_search = WebSearchSettings {
                engine: crate::web_search::SearchEngine::Custom,
                custom_url: "https://{query}.example.com/".into(),
            }
        });
        assert!(broken.validate().is_err());
        let unknown = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Space" },
            "launchAtLogin": false,
            "webSearch": { "engine": "google", "safeSearch": true }
        });
        assert!(serde_json::from_value::<Settings>(unknown).is_err());
    }

    #[test]
    fn validates_the_script_folder_and_quicklinks() {
        let absolute = if cfg!(windows) {
            "C:\\Users\\me\\scripts"
        } else {
            "/Users/me/scripts"
        };
        assert!(with(|s| s.scripts.folder = Some(absolute.into()))
            .validate()
            .is_ok());
        for bad in ["", "relative/scripts", "/tmp/a\nb"] {
            let settings = with(|s| s.scripts.folder = Some(bad.into()));
            assert!(settings.validate().is_err(), "{bad:?}");
        }
        let long =
            with(|s| s.scripts.folder = Some(format!("/{}", "a".repeat(MAX_SCRIPT_FOLDER_CHARS))));
        assert!(long.validate().is_err());
        let link = |url: &str| Quicklink {
            id: "web".into(),
            name: "Web".into(),
            url: url.into(),
            keyword: Some("w".into()),
        };
        let good = with(|s| s.quicklinks = vec![link("https://example.com/?q={query}")]);
        assert!(good.validate().is_ok());
        let text = serde_json::to_string(&good).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), good);
        let scheme = with(|s| s.quicklinks = vec![link("javascript:alert(1)")]);
        assert!(scheme.validate().is_err());
    }

    #[test]
    fn a_settings_file_from_before_the_clipboard_still_loads() {
        // What 0.1.0 (units 0-2) wrote.
        let old = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Shift+K" },
            "launchAtLogin": true
        });
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.shortcuts.toggle_panel, "Alt+Shift+K");
        assert_eq!(
            settings.shortcuts.clipboard_history,
            DEFAULT_CLIPBOARD_HISTORY
        );
        assert!(settings.launch_at_login);
        assert_eq!(settings.clipboard, ClipboardSettings::default());
        assert_eq!(
            settings.shortcuts.window_left_half,
            DEFAULT_WINDOW_SHORTCUTS[0]
        );
    }

    #[test]
    fn a_settings_file_from_before_window_management_still_loads() {
        // What unit 3 wrote: the user moved clipboard history onto the key
        // that is now the default for "Center".
        let old = serde_json::json!({
            "version": 1,
            "shortcuts": {
                "togglePanel": "Alt+Shift+K",
                "clipboardHistory": DEFAULT_WINDOW_SHORTCUTS[5]
            },
            "launchAtLogin": false,
            "clipboard": { "maxItems": 50 }
        });
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(settings.validate().is_ok());
        let shortcuts = &settings.shortcuts;
        assert_eq!(shortcuts.clipboard_history, DEFAULT_WINDOW_SHORTCUTS[5]);
        assert_eq!(shortcuts.window_center, "");
        assert_eq!(shortcuts.window_left_half, DEFAULT_WINDOW_SHORTCUTS[0]);
        assert_eq!(shortcuts.window_next_display, DEFAULT_WINDOW_SHORTCUTS[6]);
        assert_eq!(settings.clipboard.max_items, 50);
    }

    #[test]
    fn a_default_taken_by_a_later_field_of_the_file_is_left_unset() {
        // The file sets a window shortcut but not clipboard history, and the
        // window shortcut uses the clipboard default (spelled differently).
        let file = serde_json::json!({
            "version": 1,
            "shortcuts": {
                "togglePanel": "Alt+Shift+K",
                "windowMaximize": DEFAULT_CLIPBOARD_HISTORY.replace("CmdOrCtrl", "Super")
            },
            "launchAtLogin": false
        });
        let settings: Settings = serde_json::from_value(file).unwrap();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.shortcuts.clipboard_history, "");
        assert_eq!(
            settings.shortcuts.window_top_half,
            DEFAULT_WINDOW_SHORTCUTS[2]
        );
    }

    #[test]
    fn default_window_shortcuts_are_valid_and_distinct() {
        let parsed = Settings::default().shortcuts.parsed().unwrap();
        assert_eq!(parsed.len(), ShortcutAction::ALL.len());
        for accelerator in DEFAULT_WINDOW_SHORTCUTS {
            let shortcut: Shortcut = accelerator.parse().unwrap();
            assert!(shortcut.mods.intersects(PRIMARY_MODIFIERS), "{accelerator}");
            if cfg!(not(target_os = "macos")) {
                // Never Win+…, which Windows keeps for Snap and its own keys.
                assert!(!shortcut.mods.contains(Modifiers::SUPER), "{accelerator}");
                assert!(shortcut.mods.contains(Modifiers::SHIFT), "{accelerator}");
            }
        }
        let windows: Vec<WindowCommand> = ShortcutAction::ALL
            .into_iter()
            .filter_map(ShortcutAction::window_command)
            .collect();
        assert_eq!(windows, WindowCommand::ALL);
    }

    #[test]
    fn an_old_file_using_the_new_default_for_the_panel_still_loads() {
        let old = serde_json::json!({
            "version": 1,
            // The same keys as the default, spelled differently.
            "shortcuts": { "togglePanel": DEFAULT_CLIPBOARD_HISTORY.replace("CmdOrCtrl", "Super") },
            "launchAtLogin": false
        });
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.shortcuts.clipboard_history, "");
        // A file that has the field keeps it, conflicts included.
        let explicit = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Shift+K", "clipboardHistory": "Alt+Shift+K" },
            "launchAtLogin": false
        });
        let settings: Settings = serde_json::from_value(explicit).unwrap();
        assert_eq!(settings.shortcuts.clipboard_history, "Alt+Shift+K");
        assert!(settings.validate().is_err());
    }

    #[test]
    fn missing_clipboard_fields_get_their_defaults() {
        let partial = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Space", "clipboardHistory": "" },
            "launchAtLogin": false,
            "clipboard": { "maxItems": 50 }
        });
        let settings: Settings = serde_json::from_value(partial).unwrap();
        assert_eq!(settings.shortcuts.clipboard_history, "");
        assert_eq!(settings.clipboard.max_items, 50);
        assert_eq!(settings.clipboard.max_days, DEFAULT_MAX_DAYS);
        assert!(settings.clipboard.enabled);
        assert!(!settings.clipboard.excluded_apps.is_empty());
        let unknown = serde_json::json!({
            "version": 1,
            "shortcuts": { "togglePanel": "Alt+Space" },
            "launchAtLogin": false,
            "clipboard": { "encrypt": true }
        });
        assert!(serde_json::from_value::<Settings>(unknown).is_err());
    }

    #[test]
    fn picked_apps_are_bundle_ids_or_executables() {
        for id in [
            "com.example.Vault",
            "org.keepassxc.keepassxc",
            "com.1password.1password",
            "a-b.c",
        ] {
            assert!(is_bundle_id(id), "{id}");
        }
        for id in [
            "",
            "com.example App",
            "com.example/app",
            "com.example_app",
            "com.예제",
            "a\u{202e}b",
        ] {
            assert!(!is_bundle_id(id), "{id}");
        }
        assert!(is_executable_name("Vault.exe"));
        assert!(is_executable_name("KEEPASS.EXE"));
        assert!(!is_executable_name(".exe"));
        assert!(!is_executable_name("Vault.app"));
        assert!(!is_executable_name("Vault"));
    }

    #[test]
    fn validates_clipboard_ranges() {
        for (items, days, ok) in [
            (1, 1, true),
            (5000, 365, true),
            (0, 30, false),
            (5001, 30, false),
            (500, 0, false),
            (500, 366, false),
        ] {
            let settings = with(|s| {
                s.clipboard.max_items = items;
                s.clipboard.max_days = days;
            });
            assert_eq!(
                settings.validate().is_ok(),
                ok,
                "{items} items, {days} days"
            );
        }
        for bad in ["", " com.app", "com.app ", "a\nb"] {
            let settings = with(|s| s.clipboard.excluded_apps = vec![bad.into()]);
            assert!(settings.validate().is_err(), "{bad:?}");
        }
        let long =
            with(|s| s.clipboard.excluded_apps = vec!["a".repeat(MAX_EXCLUDED_APP_CHARS + 1)]);
        assert!(long.validate().is_err());
        let many = with(|s| {
            s.clipboard.excluded_apps = (0..=MAX_EXCLUDED_APPS)
                .map(|index| format!("app{index}"))
                .collect()
        });
        assert!(many.validate().is_err());
        assert!(with(|s| s.clipboard.excluded_apps.clear())
            .validate()
            .is_ok());
    }

    #[test]
    fn the_clipboard_shortcut_needs_a_primary_modifier_and_its_own_keys() {
        assert!(DEFAULT_CLIPBOARD_HISTORY
            .parse::<Shortcut>()
            .is_ok_and(|shortcut| shortcut.mods.intersects(PRIMARY_MODIFIERS)));
        let same = with(|s| s.shortcuts.clipboard_history = s.shortcuts.toggle_panel.clone());
        assert!(same.validate().is_err());
        let bare = with(|s| s.shortcuts.clipboard_history = "Shift+V".into());
        assert!(bare.validate().is_err());
    }

    #[test]
    fn the_default_shortcut_is_platform_specific() {
        if cfg!(target_os = "macos") {
            assert_eq!(DEFAULT_TOGGLE_PANEL, "CmdOrCtrl+Space");
            assert_eq!(DEFAULT_CLIPBOARD_HISTORY, "CmdOrCtrl+Shift+C");
        } else {
            assert_eq!(DEFAULT_TOGGLE_PANEL, "Alt+Space");
            assert_eq!(DEFAULT_CLIPBOARD_HISTORY, "Alt+Shift+V");
        }
    }

    #[test]
    fn round_trips_through_camel_case_json() {
        let settings = with(|s| s.launch_at_login = true);
        let text = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn rejects_another_version() {
        assert!(with(|s| s.version = 2).validate().is_err());
        assert!(with(|s| s.version = 0).validate().is_err());
    }

    #[test]
    fn an_empty_shortcut_disables_it() {
        let settings = with(|s| s.shortcuts.toggle_panel = String::new());
        assert!(settings.validate().is_ok());
        let actions: Vec<ShortcutAction> = settings
            .shortcuts
            .parsed()
            .unwrap()
            .into_iter()
            .map(|(action, _)| action)
            .collect();
        assert_eq!(actions.len(), ShortcutAction::ALL.len() - 1);
        assert!(!actions.contains(&ShortcutAction::TogglePanel));
        let none = with(|s| s.shortcuts = Shortcuts::empty());
        assert!(none.shortcuts.parsed().unwrap().is_empty());
    }

    #[test]
    fn rejects_malformed_shortcuts() {
        for accelerator in [
            "Alt+Nope",
            "Space+",
            "+",
            "Ctrl+Alt",
            "Space",
            "A",
            "F5",
            "Shift+A",
            "Shift+Space",
        ] {
            let settings = with(|s| s.shortcuts.toggle_panel = accelerator.into());
            assert!(settings.validate().is_err(), "{accelerator}");
        }
    }

    #[test]
    fn accepts_any_primary_modifier() {
        for accelerator in [
            "CmdOrCtrl+Space",
            "Super+Space",
            "Ctrl+Space",
            "Alt+Space",
            "Alt+Shift+K",
            "Ctrl+F5",
        ] {
            let settings = with(|s| s.shortcuts.toggle_panel = accelerator.into());
            assert!(settings.validate().is_ok(), "{accelerator}");
        }
    }

    #[test]
    fn rejects_unknown_or_missing_fields() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Settings>(json).is_err());

        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json["shortcuts"]["toggleDraw"] = serde_json::json!("Alt+D");
        assert!(serde_json::from_value::<Settings>(json).is_err());

        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json.as_object_mut().unwrap().remove("launchAtLogin");
        assert!(serde_json::from_value::<Settings>(json).is_err());
    }
}
