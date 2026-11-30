//! Script commands as a provider (`script:<file name>`).
//!
//! The index is the folder's scripts as last scanned. A scan is asked for
//! every time the panel opens, at launch, and when the folder changes in
//! the settings, so a script saved a moment ago shows up the next time the
//! panel opens. A scan first compares the folder's fingerprint (change
//! times and sizes) with the last one and reads no header when nothing
//! changed.
//!
//! Requests are counted: one scanner runs at a time, and it scans again
//! as long as requests arrived while it worked, so a request made during a
//! scan is never lost.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, RwLock,
    },
};

use super::{action::Action, Candidate, Locale, Provider, Query, ResultArgument, ResultKind};
use crate::scripts::{self, Fingerprint, LeftOut, Script, ScriptCall};

pub const PROVIDER_ID: &str = "script";

const SUBTITLE_EN: &str = "Script";
const SUBTITLE_KO: &str = "스크립트";

struct Index {
    folder: PathBuf,
    scripts: Arc<Vec<Script>>,
    /// Entries the last scan refused (`Bootstrap.scriptsLeftOut`).
    left_out: Arc<Vec<LeftOut>>,
    /// How many entries it refused, also past those named in `left_out`.
    left_out_total: usize,
    /// The folder as it was when `scripts` were read.
    fingerprint: Option<Fingerprint>,
}

struct Shared {
    index: RwLock<Index>,
    /// A scanner is running.
    scanning: AtomicBool,
    /// Scans asked for so far; the scanner works until it has caught up.
    requested: AtomicU64,
    /// What the last scan told the log, so the same notes are not logged
    /// at every panel opening.
    logged: std::sync::Mutex<Vec<String>>,
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Clears the scanning flag when a scanner stops, even by a panic.
struct ScanGuard<'a>(&'a Shared);

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.scanning.store(false, Ordering::Release);
    }
}

impl Shared {
    /// Counts a request and reports whether the caller became the scanner
    /// (and must call `drain`). Otherwise the running scanner sees it.
    fn request(&self) -> bool {
        self.requested.fetch_add(1, Ordering::AcqRel);
        !self.scanning.swap(true, Ordering::AcqRel)
    }

    /// Scans until every request is served. Called by the scanner only.
    fn drain(&self) {
        loop {
            let served = {
                let _guard = ScanGuard(self);
                loop {
                    let wanted = self.requested.load(Ordering::Acquire);
                    self.rescan();
                    if self.requested.load(Ordering::Acquire) == wanted {
                        break wanted;
                    }
                }
            };
            // A request between the last check and clearing the flag found
            // the flag still set; take the scanner's place again for it.
            if self.requested.load(Ordering::Acquire) == served
                || self.scanning.swap(true, Ordering::AcqRel)
            {
                return;
            }
        }
    }

    /// Scans until the scanned folder is still the one in use (the folder
    /// may change during a scan), then swaps in the result. Skips reading
    /// headers when the folder's fingerprint has not changed.
    fn rescan(&self) {
        loop {
            let (folder, previous) = {
                let index = read(&self.index);
                (index.folder.clone(), index.fingerprint.clone())
            };
            let fingerprint = scripts::fingerprint(&folder);
            if fingerprint.is_some() && fingerprint == previous {
                return;
            }
            let scanned = scripts::scan(&folder);
            let mut index = write(&self.index);
            if index.folder == folder {
                index.scripts = Arc::new(scanned.scripts);
                index.left_out = Arc::new(scanned.left_out);
                index.left_out_total = scanned.left_out_total;
                index.fingerprint = fingerprint;
                drop(index);
                self.log_once(scanned.notes);
                return;
            }
        }
    }

    fn log_once(&self, notes: Vec<String>) {
        let mut logged = self
            .logged
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *logged != notes {
            for note in &notes {
                log::warn!("{note}");
            }
            *logged = notes;
        }
    }
}

pub struct Scripts {
    /// Used when the settings name no folder.
    default_folder: PathBuf,
    /// Folders other people or downloads put files in (Downloads,
    /// `/Users/Shared`); a script folder inside one is warned about.
    shared_roots: Vec<PathBuf>,
    shared: Arc<Shared>,
}

impl Scripts {
    /// `folder` is the one the settings name, if any. Nothing is scanned
    /// until `refresh` or `panel_opened`.
    pub fn new(default_folder: PathBuf, folder: Option<&str>) -> Self {
        let folder = choose(&default_folder, folder);
        Self {
            default_folder,
            shared_roots: Vec::new(),
            shared: Arc::new(Shared {
                index: RwLock::new(Index {
                    folder,
                    scripts: Arc::new(Vec::new()),
                    left_out: Arc::new(Vec::new()),
                    left_out_total: 0,
                    fingerprint: None,
                }),
                scanning: AtomicBool::new(false),
                requested: AtomicU64::new(0),
                logged: std::sync::Mutex::new(Vec::new()),
            }),
        }
    }

    /// Sets the folders a script folder should not be inside, and warns
    /// in the log if the current one is.
    pub fn with_shared_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.shared_roots = roots;
        self.warn_if_shared();
        self
    }

    /// The folder in use now.
    pub fn folder(&self) -> PathBuf {
        read(&self.shared.index).folder.clone()
    }

    /// Entries of the folder the last scan refused, by name and reason.
    /// The first `MAX_LEFT_OUT` of them, and how many there were in all.
    pub fn left_out(&self) -> (Vec<LeftOut>, usize) {
        let index = read(&self.shared.index);
        (index.left_out.as_ref().clone(), index.left_out_total)
    }

    /// The folder used when the settings name none.
    pub fn default_folder(&self) -> &std::path::Path {
        &self.default_folder
    }

    /// Whether the folder in use is inside Downloads or another shared
    /// folder, where files arrive that the user did not write.
    pub fn folder_is_shared(&self) -> bool {
        let folder = self.folder();
        let folder = scripts::access::canonical(&folder).unwrap_or(folder);
        self.shared_roots.iter().any(|root| {
            let root = scripts::access::canonical(root).unwrap_or_else(|_| root.clone());
            folder.starts_with(root)
        })
    }

    fn warn_if_shared(&self) {
        if self.folder_is_shared() {
            log::warn!(
                "The script folder is inside Downloads or a shared folder; files that arrive there could become commands."
            );
        }
    }

    /// The settings changed: a new folder replaces the old one's scripts
    /// and is scanned in the background.
    pub fn set_folder(&self, folder: Option<&str>) {
        let folder = choose(&self.default_folder, folder);
        {
            let mut index = write(&self.shared.index);
            if index.folder == folder {
                return;
            }
            index.folder = folder;
            index.scripts = Arc::new(Vec::new());
            index.left_out = Arc::new(Vec::new());
            index.left_out_total = 0;
            index.fingerprint = None;
        }
        self.warn_if_shared();
        self.scan_in_background();
    }

    /// Asks for a scan; it runs on a thread of its own unless a scanner is
    /// running already, which then scans once more.
    fn scan_in_background(&self) {
        if !self.shared.request() {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name("ratelrun-scripts".into())
            .spawn(move || shared.drain());
        if let Err(error) = spawned {
            self.shared.scanning.store(false, Ordering::Release);
            log::error!("The script folder could not be scanned: {error}");
        }
    }

    fn snapshot(&self) -> (PathBuf, Arc<Vec<Script>>) {
        let index = read(&self.shared.index);
        (index.folder.clone(), Arc::clone(&index.scripts))
    }

    #[cfg(all(test, unix))]
    fn wait_for_scan(&self) {
        while self.shared.scanning.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

fn choose(default_folder: &Path, folder: Option<&str>) -> PathBuf {
    folder.map_or_else(|| default_folder.to_owned(), PathBuf::from)
}

fn subtitle(script: &Script, locale: Locale) -> String {
    script.header.description.clone().unwrap_or_else(|| {
        match locale {
            Locale::En => SUBTITLE_EN,
            Locale::Ko => SUBTITLE_KO,
        }
        .to_owned()
    })
}

impl Provider for Scripts {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    /// Found by title, keywords and file name; an empty query lists none.
    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.text.is_empty() {
            return Vec::new();
        }
        let (_, scripts) = self.snapshot();
        scripts
            .iter()
            .filter_map(|script| {
                let names = std::iter::once(script.header.title.as_str())
                    .chain(script.header.keywords.iter().map(String::as_str))
                    .chain(std::iter::once(script.file_name.as_str()));
                let score = query.pattern.best_score(names)?;
                Some(Candidate {
                    key: script.file_name.clone(),
                    title: script.header.title.clone(),
                    subtitle: Some(subtitle(script, query.locale)),
                    kind: ResultKind::Script,
                    icon: None,
                    revealable: true,
                    argument: script
                        .header
                        .argument
                        .as_ref()
                        .map(|placeholder| ResultArgument {
                            placeholder: placeholder.clone(),
                            required: false,
                            value: None,
                        }),
                    score,
                })
            })
            .collect()
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        let (folder, scripts) = self.snapshot();
        scripts
            .iter()
            .find(|script| script.file_name == key)
            .map(|script| Action::Script(ScriptCall::new(folder, script)))
    }

    /// Scans now on the calling thread, unless a scanner is running
    /// already (it then scans once more).
    fn refresh(&self) {
        if self.shared.request() {
            self.shared.drain();
        }
    }

    fn panel_opened(&self) {
        self.scan_in_background();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn folder_with(scripts: &[(&str, &str)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in scripts {
            let path = folder.path().join(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        folder
    }

    fn keys(scripts: &Scripts, query: &str) -> Vec<String> {
        scripts
            .search(&Query::new(query, Locale::En))
            .into_iter()
            .map(|candidate| candidate.key)
            .collect()
    }

    #[test]
    fn finds_scripts_by_title_keyword_and_name() {
        let folder = folder_with(&[
            (
                "greet.sh",
                "#!/bin/sh\n# @ratelrun.title Say Hello\n# @ratelrun.keywords wave\n# @ratelrun.argument Name\n",
            ),
            ("backup.sh", "#!/bin/sh\n# @ratelrun.title Backup\n# @ratelrun.mode silent\n"),
        ]);
        let scripts = Scripts::new(PathBuf::from("/nonexistent"), folder.path().to_str());
        scripts.refresh();
        assert_eq!(keys(&scripts, "say"), ["greet.sh"]);
        assert_eq!(keys(&scripts, "wave"), ["greet.sh"]);
        assert_eq!(keys(&scripts, "backup.sh"), ["backup.sh"]);
        assert!(keys(&scripts, "").is_empty());
        let found = scripts.search(&Query::new("say", Locale::Ko));
        assert_eq!(found[0].kind, ResultKind::Script);
        assert_eq!(found[0].subtitle.as_deref(), Some(SUBTITLE_KO));
        assert!(found[0].revealable);
        assert_eq!(
            found[0].argument,
            Some(ResultArgument {
                placeholder: "Name".into(),
                required: false,
                value: None
            })
        );
        let backup = scripts.search(&Query::new("backup", Locale::En));
        assert_eq!(backup[0].argument, None);
    }

    #[test]
    fn resolves_only_indexed_names() {
        let folder = folder_with(&[("a.sh", "#!/bin/sh\n# @ratelrun.title A\n")]);
        let scripts = Scripts::new(PathBuf::from("/nonexistent"), folder.path().to_str());
        scripts.refresh();
        let Some(Action::Script(call)) = scripts.resolve("a.sh") else {
            panic!("a.sh is indexed");
        };
        assert_eq!(call.file_name, "a.sh");
        assert_eq!(call.folder, folder.path());
        for unknown in ["b.sh", "../a.sh", "/bin/sh"] {
            assert_eq!(scripts.resolve(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_new_folder_replaces_the_old_scripts() {
        let first = folder_with(&[("a.sh", "# @ratelrun.title Alpha\n")]);
        let second = folder_with(&[("b.sh", "# @ratelrun.title Beta\n")]);
        let scripts = Scripts::new(first.path().to_owned(), None);
        assert_eq!(scripts.folder(), first.path());
        scripts.refresh();
        assert_eq!(keys(&scripts, "alpha"), ["a.sh"]);
        scripts.set_folder(second.path().to_str());
        scripts.wait_for_scan();
        assert!(keys(&scripts, "alpha").is_empty());
        assert_eq!(keys(&scripts, "beta"), ["b.sh"]);
        // Back to the default folder.
        scripts.set_folder(None);
        scripts.wait_for_scan();
        assert_eq!(keys(&scripts, "alpha"), ["a.sh"]);
    }

    #[test]
    fn a_folder_inside_downloads_is_called_shared() {
        let downloads = tempfile::tempdir().unwrap();
        let inside = downloads.path().join("scripts");
        std::fs::create_dir(&inside).unwrap();
        let scripts =
            Scripts::new(inside, None).with_shared_roots(vec![downloads.path().to_owned()]);
        assert!(scripts.folder_is_shared());
        let elsewhere = tempfile::tempdir().unwrap();
        scripts.set_folder(elsewhere.path().to_str());
        assert!(!scripts.folder_is_shared());
    }

    #[test]
    fn refused_entries_are_reported_by_name() {
        let folder = folder_with(&[("ok.sh", "# @ratelrun.title OK\n")]);
        let shared = folder.path().join("shared.sh");
        std::fs::write(&shared, "# @ratelrun.title Shared\n").unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o722)).unwrap();
        let scripts = Scripts::new(folder.path().to_owned(), None);
        scripts.refresh();
        assert_eq!(keys(&scripts, "shared"), Vec::<String>::new());
        let (left_out, total) = scripts.left_out();
        assert_eq!(total, 1);
        assert_eq!(left_out.len(), 1);
        assert_eq!(left_out[0].file_name, "shared.sh");
        assert_eq!(left_out[0].reason, scripts::LeftOutReason::UnsafeFile);
    }

    #[test]
    fn a_request_during_a_scan_is_served() {
        let folder = folder_with(&[]);
        let scripts = Scripts::new(folder.path().to_owned(), None);
        // Pretend a scanner is mid-scan: the request is only counted.
        scripts.shared.scanning.store(true, Ordering::Release);
        std::fs::write(folder.path().join("late.sh"), "# @ratelrun.title Late\n").unwrap();
        scripts.panel_opened();
        assert!(keys(&scripts, "late").is_empty());
        // The scanner finishes its round and sees the newer request.
        scripts.shared.drain();
        assert_eq!(keys(&scripts, "late"), ["late.sh"]);
        assert!(!scripts.shared.scanning.load(Ordering::Acquire));
    }

    #[test]
    fn an_unchanged_folder_is_not_read_again() {
        let folder = folder_with(&[("a.sh", "# @ratelrun.title Alpha\n")]);
        let scripts = Scripts::new(folder.path().to_owned(), None);
        scripts.refresh();
        let first = scripts.snapshot().1;
        scripts.refresh();
        assert!(Arc::ptr_eq(&first, &scripts.snapshot().1), "kept as it was");
        std::fs::write(folder.path().join("a.sh"), "# @ratelrun.title Renamed\n").unwrap();
        scripts.refresh();
        assert_eq!(keys(&scripts, "renamed"), ["a.sh"]);
    }

    #[test]
    fn opening_the_panel_picks_up_new_scripts() {
        let folder = folder_with(&[]);
        let scripts = Scripts::new(folder.path().to_owned(), None);
        scripts.refresh();
        assert!(keys(&scripts, "fresh").is_empty());
        std::fs::write(folder.path().join("new.sh"), "# @ratelrun.title Fresh\n").unwrap();
        scripts.panel_opened();
        scripts.wait_for_scan();
        assert_eq!(keys(&scripts, "fresh"), ["new.sh"]);
    }
}
