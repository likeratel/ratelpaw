//! Installed apps as a provider (`app:<path>`).
//!
//! The index is built on a background thread (`Provider::refresh`) and
//! swapped in whole, so searches never wait for the file system. macOS reads
//! `.app` bundles with their localized names; Windows reads Start Menu
//! shortcuts.

#[cfg(target_os = "macos")]
pub mod macos;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use super::{
    action::Action, icons, scan, Candidate, Provider, Query, ResultKind, MAX_RESULT_ID_BYTES,
};

pub const PROVIDER_ID: &str = "app";

/// Folder levels below each root that are searched for apps or shortcuts:
/// `/Applications/Folder/Sub/Some.app`.
const APP_SCAN_DEPTH: usize = 3;
const MAX_APPS: usize = 5000;

/// One launchable app.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppEntry {
    /// The bundle or shortcut, also the result key.
    pub path: PathBuf,
    /// The name Finder or Explorer shows, in the user's language.
    pub title: String,
    /// Other names that find it (bundle name, English and Korean names).
    pub aliases: Vec<String>,
    /// Id of the cached icon (`icons::icon_id`), if the platform has icons.
    pub icon: Option<String>,
}

impl AppEntry {
    fn key(&self) -> Option<&str> {
        self.path.to_str()
    }

    fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.title.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
}

/// The current list of apps, replaced whole by each refresh.
#[derive(Default)]
pub struct AppIndex {
    entries: RwLock<Arc<Vec<AppEntry>>>,
}

impl AppIndex {
    pub fn snapshot(&self) -> Arc<Vec<AppEntry>> {
        let entries = self
            .entries
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Arc::clone(&entries)
    }

    pub fn replace(&self, entries: Vec<AppEntry>) {
        let mut current = self
            .entries
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *current = Arc::new(entries);
    }

    /// The app whose icon has this id; icons are served for indexed apps only.
    pub fn path_for_icon(&self, icon: &str) -> Option<PathBuf> {
        self.snapshot()
            .iter()
            .find(|entry| entry.icon.as_deref() == Some(icon))
            .map(|entry| entry.path.clone())
    }
}

type Scanner = Box<dyn Fn() -> Vec<AppEntry> + Send + Sync>;

pub struct Apps {
    index: Arc<AppIndex>,
    scan: Scanner,
}

impl Apps {
    pub fn new(index: Arc<AppIndex>, scan: Scanner) -> Self {
        Self { index, scan }
    }

    /// The platform's app locations; `home` adds per-user ones.
    pub fn for_platform(index: Arc<AppIndex>, home: Option<PathBuf>) -> Self {
        #[cfg(target_os = "macos")]
        let scan: Scanner = Box::new(move || macos::scan(home.as_deref()));
        #[cfg(windows)]
        let scan: Scanner = {
            let roots = start_menu_roots(home.as_deref());
            Box::new(move || start_menu_entries(&roots))
        };
        #[cfg(not(any(target_os = "macos", windows)))]
        let scan: Scanner = {
            drop(home);
            Box::new(Vec::new)
        };
        Self::new(index, scan)
    }
}

impl Provider for Apps {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.pattern.is_empty() {
            return Vec::new();
        }
        self.index
            .snapshot()
            .iter()
            .filter_map(|entry| {
                let score = query.pattern.best_score(entry.names())?;
                Some(Candidate {
                    key: entry.key()?.to_owned(),
                    title: entry.title.clone(),
                    subtitle: None,
                    kind: ResultKind::App,
                    icon: entry.icon.as_deref().map(icons::url),
                    revealable: true,
                    argument: None,
                    score,
                })
            })
            .collect()
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        self.index
            .snapshot()
            .iter()
            .find(|entry| entry.key() == Some(key))
            .map(|entry| Action::Open(entry.path.clone()))
    }

    fn refresh(&self) {
        let entries = (self.scan)();
        log::info!("Indexed {} apps.", entries.len());
        self.index.replace(entries);
    }
}

/// Drops apps whose id would be too long, and repeated paths.
fn usable(entries: Vec<AppEntry>) -> Vec<AppEntry> {
    let mut seen = std::collections::HashSet::new();
    entries
        .into_iter()
        .filter(|entry| {
            entry.key().is_some_and(|key| {
                PROVIDER_ID.len() + 1 + key.len() <= MAX_RESULT_ID_BYTES
                    && seen.insert(key.to_owned())
            })
        })
        .collect()
}

/// `…\Microsoft\Windows\Start Menu\Programs` for all users and this user.
#[cfg_attr(not(windows), allow(dead_code))]
fn start_menu_roots(_home: Option<&Path>) -> Vec<PathBuf> {
    const PROGRAMS: [&str; 4] = ["Microsoft", "Windows", "Start Menu", "Programs"];
    ["ProgramData", "APPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|base| {
            PROGRAMS
                .iter()
                .fold(PathBuf::from(base), |path, part| path.join(part))
        })
        .collect()
}

/// Start Menu shortcuts, named like the Start Menu shows them. The shared
/// and the user's menu often hold the same shortcut at the same place
/// (`Accessories/Notepad.lnk` under `Programs`); it is listed once, from the first
/// root. Shortcuts that only share a name, in different folders, are kept.
#[cfg_attr(not(windows), allow(dead_code))]
fn start_menu_entries(roots: &[PathBuf]) -> Vec<AppEntry> {
    let limits = scan::Limits {
        max_depth: APP_SCAN_DEPTH,
        max_entries: MAX_APPS,
    };
    let mut places = std::collections::HashSet::new();
    let mut entries = Vec::new();
    for root in roots {
        let shortcuts = scan::walk(std::slice::from_ref(root), limits, |entry| {
            if entry.is_dir {
                scan::Visit::Descend
            } else if has_extension(entry.path, "lnk") {
                scan::Visit::Collect
            } else {
                scan::Visit::Skip
            }
        });
        for path in shortcuts {
            let Some(place) = path
                .strip_prefix(root)
                .ok()
                .and_then(|relative| relative.to_str())
                .map(str::to_lowercase)
            else {
                continue;
            };
            let Some(title) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if places.insert(place) {
                entries.push(AppEntry {
                    title: title.to_owned(),
                    path,
                    aliases: Vec::new(),
                    icon: None,
                });
            }
        }
    }
    usable(entries)
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|found| found.to_str())
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::Locale;

    fn entry(path: &str, title: &str, aliases: &[&str]) -> AppEntry {
        AppEntry {
            path: PathBuf::from(path),
            title: title.into(),
            aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
            icon: Some("00000000000000aa".into()),
        }
    }

    fn sample() -> Apps {
        let index = Arc::new(AppIndex::default());
        index.replace(vec![
            entry(
                "/System/Applications/Calculator.app",
                "계산기",
                &["Calculator"],
            ),
            entry("/Applications/Google Chrome.app", "Google Chrome", &[]),
            entry("/Applications/Safari.app", "Safari", &[]),
        ]);
        Apps::new(index, Box::new(Vec::new))
    }

    fn titles(apps: &Apps, query: &str) -> Vec<String> {
        let mut found = apps.search(&Query::new(query, Locale::Ko));
        found.sort_by_key(|candidate| std::cmp::Reverse(candidate.score));
        found.into_iter().map(|candidate| candidate.title).collect()
    }

    #[test]
    fn finds_apps_by_any_name_and_reading() {
        let apps = sample();
        assert_eq!(titles(&apps, "계산"), ["계산기"]);
        assert_eq!(titles(&apps, "calc"), ["계산기"]);
        assert_eq!(titles(&apps, "ㄱㅅㄱ"), ["계산기"]);
        assert_eq!(titles(&apps, "rPtksrl"), ["계산기"]);
        assert_eq!(titles(&apps, "초개ㅡㄷ"), ["Google Chrome"]);
        assert_eq!(titles(&apps, "ㅊㅗㄱㅐㅡㄷ"), ["Google Chrome"]);
        assert!(titles(&apps, "").is_empty());
    }

    #[test]
    fn results_carry_icon_urls_and_can_be_revealed() {
        let found = sample().search(&Query::new("safari", Locale::En));
        assert_eq!(found[0].key, "/Applications/Safari.app");
        assert_eq!(found[0].kind, ResultKind::App);
        assert!(found[0].revealable);
        assert_eq!(found[0].icon, Some(icons::url("00000000000000aa")));
    }

    #[test]
    fn resolves_only_indexed_apps() {
        let apps = sample();
        assert_eq!(
            apps.resolve("/Applications/Safari.app"),
            Some(Action::Open(PathBuf::from("/Applications/Safari.app")))
        );
        assert_eq!(apps.resolve("/bin/sh"), None);
    }

    #[test]
    fn refresh_swaps_in_a_new_index() {
        let index = Arc::new(AppIndex::default());
        let apps = Apps::new(
            Arc::clone(&index),
            Box::new(|| vec![entry("/Applications/New.app", "New", &[])]),
        );
        assert!(index.snapshot().is_empty());
        apps.refresh();
        assert_eq!(index.snapshot().len(), 1);
        assert_eq!(
            index.path_for_icon("00000000000000aa"),
            Some(PathBuf::from("/Applications/New.app"))
        );
        assert_eq!(index.path_for_icon("ffffffffffffffff"), None);
    }

    #[test]
    fn reads_start_menu_shortcuts() {
        let root = tempfile::tempdir().unwrap();
        let programs = root.path().join("Programs");
        for path in [
            "Programs/Visual Studio Code.lnk",
            "Programs/Accessories/Notepad.LNK",
            "Programs/Accessories/readme.txt",
        ] {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        // The same shortcut at the same place in the user's menu is listed
        // once; one that only shares a name, elsewhere, is kept.
        let user = root.path().join("User");
        std::fs::create_dir_all(user.join("Tools")).unwrap();
        std::fs::write(user.join("visual studio code.lnk"), b"").unwrap();
        std::fs::write(user.join("Tools/Notepad.lnk"), b"").unwrap();
        let mut found: Vec<String> = start_menu_entries(&[programs.clone(), user.clone()])
            .into_iter()
            .map(|entry| entry.path.to_string_lossy().into_owned())
            .collect();
        found.sort();
        let mut expected: Vec<String> = [
            programs.join("Accessories").join("Notepad.LNK"),
            programs.join("Visual Studio Code.lnk"),
            user.join("Tools").join("Notepad.lnk"),
        ]
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
        expected.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn drops_duplicate_and_overlong_paths() {
        let long = format!("/{}", "x".repeat(MAX_RESULT_ID_BYTES));
        let entries = usable(vec![
            entry("/Applications/A.app", "A", &[]),
            entry("/Applications/A.app", "A", &[]),
            entry(&long, "Long", &[]),
        ]);
        assert_eq!(entries.len(), 1);
    }
}
