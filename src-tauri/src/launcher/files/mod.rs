//! Files as a provider (`file:<path>`), asked only by the panel's file
//! mode (`SearchScope::Files`).
//!
//! Files are looked up only once the query has `MIN_QUERY_CHARS`
//! characters, and score half of what the same match of an app or command
//! scores, so they rank below them. Where the paths come from is a
//! `FileSource`: Spotlight on macOS, a bounded index of the user's folders on
//! Windows.

#[cfg_attr(not(windows), allow(dead_code))]
pub mod scanned;
#[cfg(target_os = "macos")]
pub mod spotlight;

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use unicode_normalization::UnicodeNormalization;

use super::{
    action::Action, matcher::Score, Candidate, Provider, Query, ResultKind, SearchScope,
    MAX_RESULT_ID_BYTES,
};

pub const PROVIDER_ID: &str = "file";
/// Shorter queries match too much to be useful and would cost a lookup on
/// every first keystroke.
pub const MIN_QUERY_CHARS: usize = 2;
/// File scores are divided by this, so files rank below apps and commands
/// that match as well.
const FILE_SCORE_DIVISOR: Score = 2;
/// Paths asked of the source per query, before filtering and scoring.
/// Generous, because dependency folders can fill much of it.
const SOURCE_LIMIT: usize = 1000;
/// Files returned per query.
const MAX_FILES: usize = 30;

/// Where file paths come from.
pub trait FileSource: Send + Sync {
    /// Absolute paths whose names may match `query`, at most `limit`.
    fn find(&self, query: &Query, limit: usize) -> Vec<PathBuf>;
    fn time_budget(&self) -> Duration;
    /// See `Provider::late_budget`.
    fn late_budget(&self) -> Option<Duration> {
        None
    }
    /// Rebuilds the source's index, if it keeps one.
    fn refresh(&self) {}
}

pub struct Files {
    source: Box<dyn FileSource>,
    home: Option<PathBuf>,
}

impl Files {
    pub fn new(source: Box<dyn FileSource>, home: Option<PathBuf>) -> Self {
        Self { source, home }
    }

    /// Spotlight on macOS; Desktop, Documents and Downloads on Windows.
    /// `None` where file search is not supported.
    pub fn for_platform(home: Option<PathBuf>, user_folders: Vec<PathBuf>) -> Option<Self> {
        #[cfg(target_os = "macos")]
        {
            drop(user_folders);
            let home_dir = home.clone()?;
            Some(Self::new(
                Box::new(spotlight::Spotlight::new(home_dir)),
                home,
            ))
        }
        #[cfg(windows)]
        {
            Some(Self::new(
                Box::new(scanned::ScannedFolders::new(user_folders)),
                home,
            ))
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            drop((home, user_folders));
            None
        }
    }

    /// The folder a file is in, with the home folder shown as `~`.
    fn location(&self, path: &Path) -> Option<String> {
        let parent = path.parent()?;
        let shown = match self
            .home
            .as_deref()
            .and_then(|home| parent.strip_prefix(home).ok())
        {
            Some(relative) if relative.as_os_str().is_empty() => "~".to_owned(),
            Some(relative) => format!("~{}{}", std::path::MAIN_SEPARATOR, relative.display()),
            None => parent.display().to_string(),
        };
        Some(shown.nfc().collect())
    }

    fn candidate(&self, query: &Query, path: PathBuf) -> Option<Candidate> {
        let key = path.to_str()?.to_owned();
        if PROVIDER_ID.len() + 1 + key.len() > MAX_RESULT_ID_BYTES {
            return None;
        }
        let title: String = path.file_name()?.to_str()?.nfc().collect();
        let score = query.pattern.score(&title)? / FILE_SCORE_DIVISOR;
        Some(Candidate {
            subtitle: self.location(&path),
            key,
            title,
            kind: ResultKind::File,
            icon: None,
            revealable: true,
            argument: None,
            score,
        })
    }
}

impl Provider for Files {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    /// Files have a mode of their own: the default panel lists none.
    fn scope(&self) -> SearchScope {
        SearchScope::Files
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.text.chars().count() < MIN_QUERY_CHARS || query.cancel.is_cancelled() {
            return Vec::new();
        }
        let mut found: Vec<Candidate> = self
            .source
            .find(query, SOURCE_LIMIT)
            .into_iter()
            .filter_map(|path| self.candidate(query, path))
            .collect();
        // Among equal matches, files nearer the top of a folder tree are
        // more likely the ones meant than build output deep inside it.
        found.sort_by_key(|candidate| {
            (
                std::cmp::Reverse(candidate.score),
                Path::new(&candidate.key).components().count(),
            )
        });
        found.truncate(MAX_FILES);
        // Only the rows kept are checked, so a search costs at most
        // `MAX_FILES` metadata reads.
        found
            .into_iter()
            .map(|candidate| {
                if is_folder(Path::new(&candidate.key)) {
                    Candidate {
                        kind: ResultKind::Folder,
                        ..candidate
                    }
                } else {
                    candidate
                }
            })
            .collect()
    }

    /// Any existing absolute path; the registry only lets issued ids get
    /// here, so this cannot open a path the UI made up.
    fn resolve(&self, key: &str) -> Option<Action> {
        let path = PathBuf::from(key);
        (path.is_absolute() && path.symlink_metadata().is_ok()).then_some(Action::Open(path))
    }

    fn time_budget(&self) -> Duration {
        self.source.time_budget()
    }

    fn late_budget(&self) -> Option<Duration> {
        self.source.late_budget()
    }

    fn refresh(&self) {
        self.source.refresh();
    }
}

/// Whether `path` is shown as a folder: a directory, following symbolic
/// links, that is not a package. A package (`.app`, `.pages`, `.rtfd`) opens
/// as one document, so it stays a file. A path that cannot be read stays a
/// file too.
fn is_folder(path: &Path) -> bool {
    if !std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        return false;
    }
    // The package check does not follow a link, so it is asked of the
    // directory the link leads to.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    !is_package(&target)
}

/// Whether Finder shows the directory at `path` as a single file.
#[cfg(target_os = "macos")]
fn is_package(path: &Path) -> bool {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    let Some(path) = path.to_str() else {
        return false;
    };
    // Searches run off the main thread. objc2 does not mark `NSWorkspace`
    // main-thread-only and exposes this method as safe to call from any
    // thread, and the icon renderer and browser discovery already use the
    // shared workspace off the main thread the same way.
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace().isFilePackageAtPath(&NSString::from_str(path))
    })
}

/// Packages are a macOS notion; elsewhere every directory is a folder.
#[cfg(not(target_os = "macos"))]
fn is_package(_path: &Path) -> bool {
    false
}

/// Dependency and cache folders whose files nobody searches for by name.
pub const SKIPPED_FOLDERS: [&str; 2] = ["node_modules", "__pycache__"];

/// Paths a file search should not show: hidden items, the insides of app
/// bundles, and dependency folders. `path` is relative to the searched
/// folder, so a hidden folder above it does not count.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_noise(path: &Path) -> bool {
    path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();
        name.starts_with('.') || SKIPPED_FOLDERS.contains(&name.as_ref()) || name.ends_with(".app")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::{matcher, Locale};

    struct Fixed(Vec<&'static str>);

    impl FileSource for Fixed {
        fn find(&self, _query: &Query, limit: usize) -> Vec<PathBuf> {
            self.0.iter().take(limit).map(PathBuf::from).collect()
        }

        fn time_budget(&self) -> Duration {
            Duration::from_millis(10)
        }
    }

    fn files(paths: Vec<&'static str>) -> Files {
        Files::new(Box::new(Fixed(paths)), Some(PathBuf::from("/Users/me")))
    }

    #[test]
    fn files_belong_to_the_file_mode() {
        assert_eq!(files(Vec::new()).scope(), SearchScope::Files);
    }

    #[test]
    fn needs_a_few_characters() {
        let files = files(vec!["/Users/me/a.txt"]);
        assert!(files.search(&Query::new("a", Locale::En)).is_empty());
        assert_eq!(files.search(&Query::new("a.", Locale::En)).len(), 1);
    }

    #[test]
    fn ranks_files_below_an_equal_app_match() {
        let files = files(vec!["/Users/me/Documents/report.pdf"]);
        let found = files.search(&Query::new("report.pdf", Locale::En));
        assert_eq!(found[0].score, matcher::EXACT / FILE_SCORE_DIVISOR);
        assert!(found[0].score < matcher::PREFIX);
    }

    #[test]
    fn titles_are_names_and_subtitles_are_folders() {
        let files = files(vec![
            "/Users/me/Documents/report.pdf",
            "/Users/me/report notes.txt",
            "/Volumes/Disk/report.key",
        ]);
        let found = files.search(&Query::new("report", Locale::En));
        let rows: Vec<(&str, Option<&str>)> = found
            .iter()
            .map(|found| (found.title.as_str(), found.subtitle.as_deref()))
            .collect();
        // The folder below home is joined with the platform's separator.
        let documents = format!("~{}Documents", std::path::MAIN_SEPARATOR);
        assert!(rows.contains(&("report.pdf", Some(documents.as_str()))));
        assert!(rows.contains(&("report notes.txt", Some("~"))));
        assert!(rows.contains(&("report.key", Some("/Volumes/Disk"))));
        assert!(found
            .iter()
            .all(|found| found.kind == ResultKind::File && found.revealable));
    }

    #[test]
    fn matches_decomposed_names() {
        let decomposed: String = "/Users/me/계산서.pdf".nfd().collect();
        let files = files(vec![Box::leak(decomposed.into_boxed_str())]);
        let found = files.search(&Query::new("계산서", Locale::Ko));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "계산서.pdf");
        assert!(found[0].title.chars().count() == 7, "title is NFC");
    }

    #[test]
    fn prefers_shallow_paths_among_equal_matches() {
        let files = files(vec![
            "/Users/me/code/app/node/deep/README.md",
            "/Users/me/code/README.md",
        ]);
        let found = files.search(&Query::new("readme", Locale::En));
        assert_eq!(found[0].key, "/Users/me/code/README.md");
    }

    #[test]
    fn drops_names_that_do_not_match() {
        let files = files(vec!["/Users/me/unrelated.txt"]);
        assert!(files.search(&Query::new("report", Locale::En)).is_empty());
    }

    #[test]
    fn resolves_existing_absolute_paths_only() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("a.txt");
        std::fs::write(&file, b"").unwrap();
        let files = files(vec![]);
        assert_eq!(
            files.resolve(file.to_str().unwrap()),
            Some(Action::Open(file.clone()))
        );
        assert_eq!(files.resolve("relative.txt"), None);
        assert_eq!(
            files.resolve(directory.path().join("gone.txt").to_str().unwrap()),
            None
        );
    }

    fn leaked(path: &Path) -> &'static str {
        Box::leak(path.to_str().unwrap().to_owned().into_boxed_str())
    }

    #[test]
    fn directories_are_folders_and_the_rest_files() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("report drafts");
        std::fs::create_dir(&folder).unwrap();
        let file = directory.path().join("report.txt");
        std::fs::write(&file, b"").unwrap();
        let gone = directory.path().join("report gone");
        let files = files(vec![leaked(&folder), leaked(&file), leaked(&gone)]);
        let found = files.search(&Query::new("report", Locale::En));
        let kind_of = |path: &Path| {
            found
                .iter()
                .find(|candidate| candidate.key == path.to_str().unwrap())
                .map(|candidate| candidate.kind)
        };
        assert_eq!(kind_of(&folder), Some(ResultKind::Folder));
        assert_eq!(kind_of(&file), Some(ResultKind::File));
        // Unreadable paths stay files.
        assert_eq!(kind_of(&gone), Some(ResultKind::File));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn packages_are_files() {
        let directory = tempfile::tempdir().unwrap();
        // Spotlight results never include `.app` (see `is_noise`), so a
        // document package stands for them.
        let package = directory.path().join("Report.rtfd");
        std::fs::create_dir(&package).unwrap();
        let link = directory.path().join("report link");
        std::os::unix::fs::symlink(&package, &link).unwrap();
        let files = files(vec![leaked(&package), leaked(&link)]);
        let found = files.search(&Query::new("report", Locale::En));
        assert_eq!(found.len(), 2);
        assert!(found
            .iter()
            .all(|candidate| candidate.kind == ResultKind::File));
    }

    #[cfg(unix)]
    #[test]
    fn links_to_directories_are_folders() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("drafts");
        std::fs::create_dir(&folder).unwrap();
        let link = directory.path().join("report drafts");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        let files = files(vec![leaked(&link)]);
        let found = files.search(&Query::new("report", Locale::En));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ResultKind::Folder);
    }

    #[test]
    fn noise_is_hidden_bundled_or_dependencies() {
        assert!(is_noise(Path::new("/Users/me/.config/a.txt")));
        assert!(is_noise(Path::new("/Users/me/x/node_modules/a/README.md")));
        assert!(is_noise(Path::new("/Applications/Safari.app")));
        assert!(!is_noise(Path::new("/Users/me/Documents/README.md")));
    }
}
