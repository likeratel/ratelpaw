//! Loads and atomically saves `settings.json` in the app config directory.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use crate::settings::Settings;

pub const SETTINGS_FILE: &str = "settings.json";
/// Settings are a few kilobytes (up to about 250 KB with every quicklink at
/// its longest); anything far larger is not ours.
const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;

/// Why stored settings were replaced by defaults.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded,
    /// Loaded without the quicklinks at these positions, which could not
    /// be used; the rest of the file is the user's.
    LoadedWithoutQuicklinks(Vec<usize>),
    Missing,
    Unreadable(String),
    Corrupt(String),
    Invalid(String),
}

pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SETTINGS_FILE)
}

/// Reads settings, falling back to defaults when the file is missing,
/// unreadable, malformed or out of range. The outcome says which.
pub fn load(path: &Path) -> (Settings, LoadOutcome) {
    match fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() || metadata.len() > MAX_SETTINGS_BYTES => {
            return (
                Settings::default(),
                LoadOutcome::Unreadable("not a regular file of a sensible size".into()),
            )
        }
        // A missing or unreadable file is reported by the read below.
        Ok(_) | Err(_) => {}
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return (Settings::default(), LoadOutcome::Missing)
        }
        Err(error) => {
            return (
                Settings::default(),
                LoadOutcome::Unreadable(error.to_string()),
            )
        }
    };
    parse(&text)
}

/// Quicklinks are checked one by one: a link that cannot be used is left
/// out and the rest of the file still loads. Everything else is all or
/// nothing, as before.
fn parse(text: &str) -> (Settings, LoadOutcome) {
    let corrupt =
        |error: serde_json::Error| (Settings::default(), LoadOutcome::Corrupt(error.to_string()));
    let mut value = match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) => value,
        Err(error) => return corrupt(error),
    };
    // Only a list is taken apart; anything else is left for serde to refuse.
    let stored_links = match value.get_mut("quicklinks") {
        Some(serde_json::Value::Array(links)) => std::mem::take(links),
        _ => Vec::new(),
    };
    let mut settings = match serde_json::from_value::<Settings>(value) {
        Ok(settings) => settings,
        Err(error) => return corrupt(error),
    };
    let (quicklinks, dropped) = crate::quicklink::keep_valid(stored_links);
    settings.quicklinks = quicklinks;
    match settings.validate() {
        Ok(()) if dropped.is_empty() => (settings, LoadOutcome::Loaded),
        Ok(()) => (settings, LoadOutcome::LoadedWithoutQuicklinks(dropped)),
        Err(reason) => (Settings::default(), LoadOutcome::Invalid(reason)),
    }
}

/// Writes to a temporary file in the same directory, syncs it, then renames it
/// over `path`, so a crash never leaves a half-written settings file.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "no parent directory"))?;
    fs::create_dir_all(directory)?;
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".settings-")
        .suffix(".tmp")
        .tempfile_in(directory)?;
    temporary.write_all(text.as_bytes())?;
    temporary.write_all(b"\n")?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_from_before_web_search_loads_with_google() {
        let directory = tempfile::tempdir().unwrap();
        let path = settings_path(directory.path());
        // What the first release wrote.
        let old = serde_json::json!({
            "version": 1,
            "shortcuts": crate::settings::Shortcuts::default(),
            "launchAtLogin": true,
            "clipboard": crate::settings::ClipboardSettings::default(),
            "scripts": { "folder": null },
            "quicklinks": []
        });
        fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
        let (settings, outcome) = load(&path);
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert!(settings.launch_at_login, "the user's own settings are kept");
        assert_eq!(
            settings.web_search,
            crate::web_search::WebSearchSettings::default()
        );
        save(&path, &settings).unwrap();
        let (again, outcome) = load(&path);
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert_eq!(again, settings);
    }

    #[test]
    fn missing_file_yields_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let (settings, outcome) = load(&settings_path(directory.path()));
        assert_eq!(settings, Settings::default());
        assert_eq!(outcome, LoadOutcome::Missing);
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = settings_path(&directory.path().join("nested"));
        let settings = Settings {
            launch_at_login: true,
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        save(&path, &settings).unwrap();
        let (loaded, outcome) = load(&path);
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert_eq!(loaded, settings);
        let entries = fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(entries, 1);
    }

    #[test]
    fn corrupt_file_yields_defaults() {
        let (settings, outcome) = parse("{ not json");
        assert_eq!(settings, Settings::default());
        assert!(matches!(outcome, LoadOutcome::Corrupt(_)));
    }

    #[test]
    fn a_bad_quicklink_is_left_out_and_the_rest_loads() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json["launchAtLogin"] = serde_json::json!(true);
        json["quicklinks"] = serde_json::json!([
            { "id": "ok", "name": "OK", "url": "https://example.com/?q={query}" },
            { "id": "bad", "name": "Bad", "url": "file:///etc/passwd" },
            { "id": "odd", "name": "Odd", "url": "https://example.com", "extra": 1 }
        ]);
        let (settings, outcome) = parse(&json.to_string());
        assert_eq!(outcome, LoadOutcome::LoadedWithoutQuicklinks(vec![1, 2]));
        assert!(settings.launch_at_login);
        assert_eq!(settings.quicklinks.len(), 1);
        assert_eq!(settings.quicklinks[0].id, "ok");
        // Not a list at all: the file is damaged, as before.
        json["quicklinks"] = serde_json::json!({ "id": "ok" });
        let (settings, outcome) = parse(&json.to_string());
        assert_eq!(settings, Settings::default());
        assert!(matches!(outcome, LoadOutcome::Corrupt(_)));
        // Other fields are still all or nothing.
        json["quicklinks"] = serde_json::json!([]);
        json["clipboard"]["maxItems"] = serde_json::json!(0);
        let (_, outcome) = parse(&json.to_string());
        assert!(matches!(outcome, LoadOutcome::Invalid(_)));
    }

    #[test]
    fn out_of_range_file_yields_defaults() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json["version"] = serde_json::json!(99);
        let (settings, outcome) = parse(&json.to_string());
        assert_eq!(settings, Settings::default());
        assert!(matches!(outcome, LoadOutcome::Invalid(_)));
    }
}
