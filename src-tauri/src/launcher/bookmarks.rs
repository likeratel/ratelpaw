//! Bookmarks of Chromium-based browsers (`bookmark:<key>`).
//!
//! Chrome, Edge, Brave, Vivaldi, Arc and Chromium keep their bookmarks in a
//! JSON file named `Bookmarks` in each profile's folder (Chrome also keeps
//! those of an account signed in without sync in `AccountBookmarks`, read
//! the same way), under the
//! browser's data folder (`VENDORS`). Only browsers that `browsers::discover`
//! found installed are read, every profile of each: the profile folders and
//! their names come from the data folder's `Local State`
//! (`profile.info_cache`), or, when that cannot be read, from the folders
//! named `Default` and `Profile …`. Arc keeps its sidebar elsewhere: only
//! what is in its `Bookmarks` file is found. Safari and Firefox are not read.
//!
//! A bookmark is found by its title, its folder path (`Bookmarks bar/Work`)
//! or its URL (without `https://` and `www.`), in that order of strength,
//! never by scattered letters, and always one match level below another row
//! that matches as well (`TITLE_PENALTY`; levels in `Registry::rank`): an
//! exact title ranks with prefix matches, below an app or command whose name
//! is exactly what was typed, however often it was run.
//! Only `http` and `https` bookmarks are kept, and a URL once per browser
//! (the first one found: `Default` first, `Bookmarks` before
//! `AccountBookmarks`, then the bookmarks bar, other bookmarks and mobile
//! bookmarks). An answer keeps at most `MAX_ROWS` bookmarks, chosen after
//! the usage boost (`Provider::max_rows`).
//!
//! The files are read when the indexes are rebuilt (`refresh`, which also
//! finds the browsers again) and, in the background, every time the panel
//! opens; a file whose modification time and size are unchanged is not
//! read again. A file that is too large or cannot be parsed is logged and
//! left out, also one nested deeper than the JSON parser accepts
//! (`MAX_PARSED_FOLDER_DEPTH`).
//!
//! The key is a hash of the browser and the URL, so a run counts for ranking
//! without the URL ending up in `usage.json`. As with web search, the URL
//! and browser are bound to the key when the row is shown, so running it
//! opens exactly that page; in the system's default browser if the
//! bookmark's browser is no longer installed by then.
//!
//! macOS lets an app read another app's data folder only when the user
//! turned on Full Disk Access for it. While a file of an installed browser
//! is refused (`io::ErrorKind::PermissionDenied`: `EPERM` or `EACCES`; a
//! missing file is not refused), access counts as blocked
//! (`Bookmarks::access_blocked`): a search that matches the "Allow bookmark
//! access" row (`ALLOW_ACCESS_KEY`) offers it, which opens the bookmark
//! access notice, and the first read after launch tells `on_first_read`,
//! which opens that notice once. A refused file is read again on every
//! reload (it is not cached), so access granted later is noticed
//! (`check_access`). Other platforms never count as blocked.

use std::{
    collections::{HashMap, HashSet},
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, RwLock,
    },
    time::SystemTime,
};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{
    action::Action,
    icons::{self, IconSource},
    matcher::{self, Prepared, Score},
    web::Targets,
    Candidate, Locale, Provider, Query, ResultKind,
};
use crate::{
    browsers::{self, Browser, Discovery},
    scripts::is_deceptive,
};

pub const PROVIDER_ID: &str = "bookmark";
/// A `Bookmarks` file larger than this is left out.
const MAX_BOOKMARKS_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// A `Local State` file larger than this is not read (the profile folders
/// are then looked for directly).
const MAX_LOCAL_STATE_BYTES: u64 = 16 * 1024 * 1024;
/// Bookmarks kept, all browsers and profiles together; the rest are left
/// out. Scoring this many (titles, folders and URLs prepared in advance)
/// took 24–53 ms per search in a release build on an Apple Silicon Mac,
/// within the search's 250 ms budget (a debug build takes 0.8–2 s).
const MAX_BOOKMARKS: usize = 20_000;
/// Nodes (bookmarks and folders) looked at in one file at most.
const MAX_NODES_PER_FILE: usize = 100_000;
/// Folders nested deeper than this (below a root) are not read.
const MAX_FOLDER_DEPTH: usize = 32;
/// The deepest folder nesting below a root that the JSON parser accepts
/// (`serde_json` stops at 128 levels of arrays and objects, two per
/// folder): a file nested deeper cannot be parsed and is left out whole.
#[cfg(test)]
const MAX_PARSED_FOLDER_DEPTH: usize = 61;
/// Profiles read per browser at most.
const MAX_PROFILES: usize = 32;
/// Longest bookmark title, folder name or profile name kept, in characters.
const MAX_NAME_CHARS: usize = 256;
/// Longest URL kept, in bytes.
const MAX_URL_BYTES: usize = 4096;
/// Characters of a URL (after `match_url` drops the scheme and `www.`)
/// a query is matched against.
const MAX_MATCHED_URL_CHARS: usize = 256;
/// Bookmark rows an answer keeps at most (`Provider::max_rows`, applied by
/// the registry after the usage boost), so many bookmarks matching a short
/// query never push out other rows.
const MAX_ROWS: usize = 10;
/// Candidates a search returns, best by match first: more than `MAX_ROWS`,
/// so a bookmark run often can pass equal matches that were found earlier.
const MAX_CANDIDATES: usize = 50;
/// Hex digits of the key: 64 bits of the hash.
const KEY_HEX_DIGITS: usize = 16;
/// How many bookmarks are scored between checks for a newer search.
const CANCEL_CHECK_EVERY: usize = 512;
/// The weakest match kept: a substring, also typed with the other layout.
/// Scattered letters across thousands of titles and URLs are noise.
const MIN_MATCH: Score = matcher::SUBSTRING - matcher::LAYOUT_PENALTY;
/// Taken off a title match: the gap between two matches, so a bookmark
/// (also matched with the other layout) is ranked at exactly the next
/// weaker match level: an exact title with prefix matches, and so on.
const TITLE_PENALTY: Score = matcher::EXACT - matcher::PREFIX;
/// A folder path match ranks below the same match of a title, at the same
/// level.
const FOLDER_PENALTY: Score = TITLE_PENALTY + 20;
/// A URL match ranks below the same match of a folder path, at the same
/// level.
const URL_PENALTY: Score = FOLDER_PENALTY + 20;
/// The parts of a profile row's subtitle.
const SUBTITLE_SEPARATOR: &str = " · ";
/// Between the folders of a path.
const FOLDER_SEPARATOR: &str = "/";
/// The bookmark roots read, in order, with the name used when the file
/// gives none.
const ROOTS: [(&str, &str); 3] = [
    ("bookmark_bar", "Bookmarks bar"),
    ("other", "Other bookmarks"),
    ("synced", "Mobile bookmarks"),
];
const BOOKMARKS_FILE: &str = "Bookmarks";
/// Chrome keeps the bookmarks of an account signed in without sync in a
/// second file of the same format.
const ACCOUNT_BOOKMARKS_FILE: &str = "AccountBookmarks";
/// The files read in each profile, in order.
const BOOKMARKS_FILES: [&str; 2] = [BOOKMARKS_FILE, ACCOUNT_BOOKMARKS_FILE];
const LOCAL_STATE_FILE: &str = "Local State";
const DEFAULT_PROFILE: &str = "Default";
const NUMBERED_PROFILE_PREFIX: &str = "Profile ";
/// The key of the row that opens the bookmark access notice while access
/// is blocked. Never a bookmark's key (those are hex digits).
pub const ALLOW_ACCESS_KEY: &str = "allow-access";
const ALLOW_ACCESS_TITLE_EN: &str = "Allow bookmark access";
const ALLOW_ACCESS_TITLE_KO: &str = "북마크 접근 허용";
const ALLOW_ACCESS_SUBTITLE_EN: &str =
    "Turn on Full Disk Access so RatelPaw can read browser bookmarks";
const ALLOW_ACCESS_SUBTITLE_KO: &str =
    "전체 디스크 접근 권한을 켜야 브라우저 북마크를 읽을 수 있습니다";
/// The weakest match that shows the access row: the start of a word of its
/// title or a keyword (also typed with the other layout), never a letter
/// inside one.
const ALLOW_ACCESS_MIN_MATCH: Score = matcher::WORD_PREFIX - matcher::LAYOUT_PENALTY;
/// The shortest query that shows the access row, so one letter does not.
const ALLOW_ACCESS_MIN_CHARS: usize = 2;
/// Words that find the row besides its titles, in either language.
const ALLOW_ACCESS_KEYWORDS: &[&str] = &[
    "bookmarks",
    "permission",
    "full disk access",
    "권한",
    "전체 디스크 접근",
];

// Every match is the same distance above the next weaker one, so the title
// penalty moves each down exactly one level; every bookmark kept still
// scores above zero. `each_bookmark_is_one_level_below_its_match` checks
// the levels.
const _: () = assert!(matcher::PREFIX - matcher::WORD_PREFIX == TITLE_PENALTY);
const _: () = assert!(matcher::WORD_PREFIX - matcher::SUBSTRING == TITLE_PENALTY);
const _: () = assert!(MIN_MATCH > URL_PENALTY);

/// A Chromium-based browser whose bookmarks are read: where its data
/// folder is and how `browsers::discover` names it.
#[derive(Debug, Eq, PartialEq)]
pub struct Vendor {
    /// For the log.
    pub name: &'static str,
    /// macOS: the bundle id.
    pub mac_bundle_id: &'static str,
    /// macOS: the data folder, under `~/Library/Application Support`.
    pub mac_dir: &'static [&'static str],
    /// Windows: the `StartMenuInternet` key (a per-user install may add a
    /// `.<suffix>`), or None where the browser is not read.
    pub windows_key: Option<&'static str>,
    /// Windows: the data folder, under `%LOCALAPPDATA%`.
    pub windows_dir: Option<&'static [&'static str]>,
}

/// The browsers read. Arc on Windows is a packaged app with its data
/// elsewhere, so it is read on macOS only.
pub const VENDORS: &[Vendor] = &[
    Vendor {
        name: "Google Chrome",
        mac_bundle_id: "com.google.Chrome",
        mac_dir: &["Google", "Chrome"],
        windows_key: Some("Google Chrome"),
        windows_dir: Some(&["Google", "Chrome", "User Data"]),
    },
    Vendor {
        name: "Microsoft Edge",
        mac_bundle_id: "com.microsoft.edgemac",
        mac_dir: &["Microsoft Edge"],
        windows_key: Some("Microsoft Edge"),
        windows_dir: Some(&["Microsoft", "Edge", "User Data"]),
    },
    Vendor {
        name: "Brave",
        mac_bundle_id: "com.brave.Browser",
        mac_dir: &["BraveSoftware", "Brave-Browser"],
        windows_key: Some("Brave"),
        windows_dir: Some(&["BraveSoftware", "Brave-Browser", "User Data"]),
    },
    Vendor {
        name: "Vivaldi",
        mac_bundle_id: "com.vivaldi.Vivaldi",
        mac_dir: &["Vivaldi"],
        windows_key: Some("Vivaldi"),
        windows_dir: Some(&["Vivaldi", "User Data"]),
    },
    Vendor {
        name: "Arc",
        mac_bundle_id: "company.thebrowser.Browser",
        mac_dir: &["Arc", "User Data"],
        windows_key: None,
        windows_dir: None,
    },
    Vendor {
        name: "Chromium",
        mac_bundle_id: "org.chromium.Chromium",
        mac_dir: &["Chromium"],
        windows_key: Some("Chromium"),
        windows_dir: Some(&["Chromium", "User Data"]),
    },
];

impl Vendor {
    /// The id `browsers::discover` gives this browser on this platform.
    fn browser_id(&self) -> Option<&'static str> {
        if cfg!(target_os = "macos") {
            Some(self.mac_bundle_id)
        } else if cfg!(windows) {
            self.windows_key
        } else {
            None
        }
    }

    /// The data folder under `base` (macOS: `~/Library/Application
    /// Support`; Windows: `%LOCALAPPDATA%`).
    fn data_dir(&self, base: &Path) -> Option<PathBuf> {
        let parts = if cfg!(target_os = "macos") {
            Some(self.mac_dir)
        } else if cfg!(windows) {
            self.windows_dir
        } else {
            None
        }?;
        Some(
            parts
                .iter()
                .fold(base.to_path_buf(), |dir, part| dir.join(part)),
        )
    }
}

/// Whether a discovered browser `id` is the one named `wanted`. Windows
/// keys are compared ignoring case and may carry a per-user `.<suffix>`
/// ("Google Chrome.ABC123"); macOS bundle ids must be equal (a suffix there
/// is another app: `com.google.Chrome.beta`).
fn same_browser(id: &str, wanted: &str, windows: bool) -> bool {
    if !windows {
        return id == wanted;
    }
    let suffixed = id
        .get(..wanted.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(wanted))
        && id[wanted.len()..].starts_with('.');
    id.eq_ignore_ascii_case(wanted) || suffixed
}

/// A browser's data folder to read.
pub struct Source {
    pub vendor: &'static Vendor,
    pub data_dir: PathBuf,
}

/// The data folders of `VENDORS` under `base` on this platform.
fn sources_under(base: &Path) -> Vec<Source> {
    VENDORS
        .iter()
        .filter_map(|vendor| {
            Some(Source {
                vendor,
                data_dir: vendor.data_dir(base)?,
            })
        })
        .collect()
}

/// A bookmark as read from a file.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Parsed {
    title: String,
    /// The folders from the root down, joined by `FOLDER_SEPARATOR`.
    folder: String,
    /// As `url::Url` writes it.
    url: String,
}

/// A profile folder and the name the browser shows for it.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Profile {
    dir: String,
    name: String,
}

/// A bookmark ready to be matched and shown.
#[derive(Clone, Debug)]
struct Entry {
    key: String,
    title: String,
    /// The title, folder path and URL as matched (`match_url`), prepared
    /// once so a search does not normalize them again.
    matched_title: Prepared,
    matched_folder: Prepared,
    matched_url: Prepared,
    subtitle: String,
    url: String,
    /// Into `Index::browsers`.
    browser: usize,
}

/// What was read for one browser.
struct BrowserBookmarks {
    browser: Browser,
    /// Each `Bookmarks` and `AccountBookmarks` file found, in order, with
    /// its profile and what it holds.
    profiles: Vec<(Profile, Arc<Vec<Parsed>>)>,
    /// Profiles the browser has, with or without bookmarks.
    profile_count: usize,
}

#[derive(Default)]
struct Index {
    browsers: Vec<Browser>,
    entries: Vec<Entry>,
}

/// What running a row opens, fixed when it was shown.
#[derive(Clone, Debug)]
struct Target {
    url: String,
    browser: Browser,
}

/// A file as last seen: modification time and size.
type Stamp = (Option<SystemTime>, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    metadata
        .is_file()
        .then(|| (metadata.modified().ok(), metadata.len()))
}

/// Whether the OS refused access to `path` (rather than it missing), for a
/// file `stamp` found nothing for.
fn metadata_denied(path: &Path) -> bool {
    fs::metadata(path).is_err_and(|error| is_denied(&error))
}

/// macOS: the app lacks Full Disk Access (`EPERM`), or the file's own
/// permissions refuse it (`EACCES`).
fn is_denied(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
}

/// Why a file was not used.
#[derive(Debug)]
struct ReadError {
    reason: String,
    /// The OS refused access (`is_denied`).
    denied: bool,
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        Self {
            denied: is_denied(&error),
            reason: error.to_string(),
        }
    }
}

impl From<String> for ReadError {
    fn from(reason: String) -> Self {
        Self {
            reason,
            denied: false,
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.reason)
    }
}

type Profiles = Arc<Vec<Profile>>;

/// A file as read last time. A refused one (`denied`) is read again even
/// when unchanged, so access granted since is noticed.
struct Cached<T> {
    stamp: Stamp,
    value: T,
    denied: bool,
}

/// Files read before, kept while they are unchanged.
#[derive(Default)]
struct Cache {
    bookmarks: HashMap<PathBuf, Cached<Arc<Vec<Parsed>>>>,
    /// None where `Local State` could not be used.
    local_states: HashMap<PathBuf, Cached<Option<Profiles>>>,
    /// What the index was last built from.
    signature: Option<Signature>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Signature {
    browsers: Vec<Browser>,
    /// Each browser's profiles.
    profiles: Vec<Vec<Profile>>,
    /// Each profile's bookmark files as last seen.
    files: Vec<(PathBuf, Option<Stamp>)>,
    /// A file was refused, so the same files may hold more once allowed.
    denied: bool,
}

type Discover = Box<dyn Fn() -> Discovery + Send + Sync>;
/// Told once, after the first `refresh`, whether access is blocked.
type FirstRead = Box<dyn FnOnce(bool) + Send>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Shared {
    sources: Vec<Source>,
    discover: Discover,
    found: RwLock<Arc<Discovery>>,
    cache: Mutex<Cache>,
    index: RwLock<Arc<Index>>,
    /// A panel-opening reload is running.
    reloading: AtomicBool,
    /// The last reload was refused a file of an installed browser.
    denied: AtomicBool,
    /// Whether a refused file counts as blocked access (macOS).
    reports_denied: bool,
    first_read: Mutex<Option<FirstRead>>,
}

/// Clears `reloading` when a background reload stops, even by a panic.
struct ReloadGuard(Arc<Shared>);

impl Drop for ReloadGuard {
    fn drop(&mut self) {
        self.0.reloading.store(false, Ordering::Release);
    }
}

pub struct Bookmarks {
    shared: Arc<Shared>,
    targets: Mutex<Targets<Target>>,
}

impl Bookmarks {
    pub fn new(sources: Vec<Source>, discover: Discover) -> Self {
        Self {
            shared: Arc::new(Shared {
                sources,
                discover,
                found: RwLock::new(Arc::new(Discovery::default())),
                cache: Mutex::new(Cache::default()),
                index: RwLock::new(Arc::new(Index::default())),
                reloading: AtomicBool::new(false),
                denied: AtomicBool::new(false),
                reports_denied: cfg!(target_os = "macos"),
                first_read: Mutex::new(None),
            }),
            targets: Mutex::new(Targets::new()),
        }
    }

    /// As `new`, counting refused files as blocked access on any platform.
    #[cfg(test)]
    fn reporting_denied(sources: Vec<Source>, discover: Discover) -> Self {
        let mut bookmarks = Self::new(sources, discover);
        Arc::get_mut(&mut bookmarks.shared)
            .expect("not shared yet")
            .reports_denied = true;
        bookmarks
    }

    /// Whether macOS refuses a file of an installed browser (Full Disk
    /// Access is off), as of the last read. Always false elsewhere.
    pub fn access_blocked(&self) -> bool {
        self.shared.access_blocked()
    }

    /// `callback` is told, once after the first `refresh` (at launch),
    /// whether access is blocked.
    pub fn on_first_read(&self, callback: FirstRead) {
        *lock(&self.shared.first_read) = Some(callback);
    }

    /// Reads the files again now (on the caller's thread) and answers
    /// whether access is allowed, so bookmarks are searchable at once when
    /// it is.
    pub fn check_access(&self) -> bool {
        let denied = self.shared.reload();
        !(self.shared.reports_denied && denied)
    }

    /// The platform's data folders (macOS: under `~/Library/Application
    /// Support`; Windows: under `%LOCALAPPDATA%`) and browsers.
    pub fn for_platform(home: Option<PathBuf>) -> Self {
        let base = if cfg!(target_os = "macos") {
            home.map(|home| home.join("Library").join("Application Support"))
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            None
        };
        let sources = base.as_deref().map(sources_under).unwrap_or_default();
        Self::new(sources, Box::new(browsers::discover))
    }

    fn index(&self) -> Arc<Index> {
        Arc::clone(
            &self
                .shared
                .index
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    /// Reloads changed files on a thread of its own, unless one is running.
    fn reload_in_background(&self) {
        if self.shared.reloading.swap(true, Ordering::AcqRel) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name("ratelpaw-bookmarks".into())
            .spawn(move || {
                let guard = ReloadGuard(shared);
                guard.0.reload();
            });
        if let Err(error) = spawned {
            self.shared.reloading.store(false, Ordering::Release);
            log::error!("Bookmarks could not be reloaded: {error}");
        }
    }

    #[cfg(test)]
    fn wait_for_reload(&self) {
        while self.shared.reloading.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

impl Shared {
    fn found(&self) -> Arc<Discovery> {
        Arc::clone(
            &self
                .found
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    fn access_blocked(&self) -> bool {
        self.reports_denied && self.denied.load(Ordering::Acquire)
    }

    /// Reads what changed since the last time, for the browsers found last,
    /// swaps in a new index if anything did, and notes whether a file was
    /// refused.
    /// Returns whether a file was refused; stored under the cache lock, so
    /// reloads that overlap store their results in the order they read.
    fn reload(&self) -> bool {
        let mut cache = lock(&self.cache);
        // Read under the lock, so a reload that waited for another one uses
        // the browsers `refresh` stored meanwhile.
        let found = self.found();
        let mut files = Vec::new();
        let mut profile_lists = Vec::new();
        let mut browsers = Vec::new();
        let mut read = Vec::new();
        let mut used_bookmarks = HashSet::new();
        let mut used_states = HashSet::new();
        let mut denied = false;
        for source in &self.sources {
            let Some(wanted) = source.vendor.browser_id() else {
                continue;
            };
            let Some(browser) = found
                .browsers
                .iter()
                .find(|browser| same_browser(&browser.id, wanted, cfg!(windows)))
            else {
                continue;
            };
            let state_path = source.data_dir.join(LOCAL_STATE_FILE);
            used_states.insert(state_path.clone());
            // `Local State` changes often (the browser writes it while it
            // runs); only the profiles it lists matter.
            let (listed, state_denied) =
                cache_profiles(&mut cache, &state_path, stamp(&state_path));
            denied |= state_denied;
            let profiles = match listed {
                Some(profiles) => profiles.to_vec(),
                None => {
                    let (profiles, dir_denied) = profiles_on_disk(&source.data_dir);
                    denied |= dir_denied;
                    profiles
                }
            };
            profile_lists.push(profiles.clone());
            let profile_count = profiles.len();
            let mut loaded = Vec::new();
            for profile in profiles {
                for file in BOOKMARKS_FILES {
                    let path = source.data_dir.join(&profile.dir).join(file);
                    let file_stamp = stamp(&path);
                    files.push((path.clone(), file_stamp));
                    let Some(file_stamp) = file_stamp else {
                        denied |= metadata_denied(&path);
                        continue;
                    };
                    used_bookmarks.insert(path.clone());
                    let (parsed, file_denied) =
                        cache_bookmarks(&mut cache, &path, file_stamp, source.vendor);
                    denied |= file_denied;
                    loaded.push((profile.clone(), parsed));
                }
            }
            browsers.push(browser.clone());
            read.push(BrowserBookmarks {
                browser: browser.clone(),
                profiles: loaded,
                profile_count,
            });
        }
        cache
            .bookmarks
            .retain(|path, _| used_bookmarks.contains(path));
        cache
            .local_states
            .retain(|path, _| used_states.contains(path));
        let signature = Signature {
            browsers,
            profiles: profile_lists,
            files,
            denied,
        };
        self.denied.store(denied, Ordering::Release);
        if cache.signature.as_ref() == Some(&signature) {
            return denied;
        }
        let index = build_index(read);
        log::info!(
            "Read {} bookmarks of {} browsers.",
            index.entries.len(),
            index.browsers.len()
        );
        *self
            .index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(index);
        cache.signature = Some(signature);
        denied
    }
}

/// Whether a file refused before (and refused again now) was already
/// logged: it is read on every reload until access is allowed, and logged
/// once, also when it changed meanwhile (the browser rewrites `Local State`
/// while it runs).
fn logged_before<T>(previous: Option<&Cached<T>>, error: &ReadError) -> bool {
    error.denied && previous.is_some_and(|cached| cached.denied)
}

/// The profiles listed in `Local State`, read again only when it changed
/// (or was refused); None when it is missing or cannot be used. Also
/// whether it was refused.
fn cache_profiles(
    cache: &mut Cache,
    path: &Path,
    file_stamp: Option<Stamp>,
) -> (Option<Profiles>, bool) {
    let Some(file_stamp) = file_stamp else {
        return (None, metadata_denied(path));
    };
    let previous = cache.local_states.get(path);
    if let Some(cached) = previous.filter(|cached| cached.stamp == file_stamp && !cached.denied) {
        return (cached.value.clone(), false);
    }
    let (profiles, denied) = match read_limited(path, MAX_LOCAL_STATE_BYTES)
        .and_then(|text| profiles_from_local_state(&text).map_err(ReadError::from))
    {
        Ok(profiles) => (Some(Arc::new(profiles)), false),
        Err(error) => {
            if !logged_before(previous, &error) {
                log::warn!(
                    "The browser profiles in {} could not be read: {error}",
                    path.display()
                );
            }
            (None, error.denied)
        }
    };
    cache.local_states.insert(
        path.to_path_buf(),
        Cached {
            stamp: file_stamp,
            value: profiles.clone(),
            denied,
        },
    );
    (profiles, denied)
}

/// The bookmarks of `path`, read again only when it changed (or was
/// refused), and whether it was refused. A file that cannot be read counts
/// as empty until it changes.
fn cache_bookmarks(
    cache: &mut Cache,
    path: &Path,
    file_stamp: Stamp,
    vendor: &Vendor,
) -> (Arc<Vec<Parsed>>, bool) {
    let previous = cache.bookmarks.get(path);
    if let Some(cached) = previous.filter(|cached| cached.stamp == file_stamp && !cached.denied) {
        return (Arc::clone(&cached.value), false);
    }
    let (parsed, denied) = match read_limited(path, MAX_BOOKMARKS_FILE_BYTES)
        .and_then(|text| parse_bookmarks(&text).map_err(ReadError::from))
    {
        Ok(parsed) => (parsed, false),
        Err(error) => {
            if !logged_before(previous, &error) {
                log::warn!(
                    "{} bookmarks in {} were left out: {error}",
                    vendor.name,
                    path.display()
                );
            }
            (Vec::new(), error.denied)
        }
    };
    let parsed = Arc::new(parsed);
    cache.bookmarks.insert(
        path.to_path_buf(),
        Cached {
            stamp: file_stamp,
            value: Arc::clone(&parsed),
            denied,
        },
    );
    (parsed, denied)
}

/// The file as text, unless it is larger than `max_bytes`.
fn read_limited(path: &Path, max_bytes: u64) -> Result<String, ReadError> {
    let file = fs::File::open(path)?;
    let mut text = String::new();
    file.take(max_bytes + 1).read_to_string(&mut text)?;
    if text.len() as u64 > max_bytes {
        return Err(format!("it is larger than {max_bytes} bytes").into());
    }
    Ok(text)
}

/// The profile folders named in `Local State` (`profile.info_cache`), with
/// the names the browser shows; `Default` first, then `Profile 1`,
/// `Profile 2`, … and any others by name.
fn profiles_from_local_state(text: &str) -> Result<Vec<Profile>, String> {
    let state: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let cache = state
        .get("profile")
        .and_then(|profile| profile.get("info_cache"))
        .and_then(Value::as_object)
        .ok_or("it lists no profiles")?;
    let profiles = cache
        .iter()
        .filter(|(dir, _)| is_profile_dir(dir))
        .map(|(dir, info)| {
            let name = info
                .get("name")
                .and_then(Value::as_str)
                .map(clean)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| dir.clone());
            Profile {
                dir: dir.clone(),
                name,
            }
        })
        .collect();
    Ok(sorted_profiles(profiles))
}

/// Without a usable `Local State`: the folders named `Default` or
/// `Profile …` in the data folder, each named after its folder. Also
/// whether the folder could not be listed because it was refused.
fn profiles_on_disk(data_dir: &Path) -> (Vec<Profile>, bool) {
    let entries = match fs::read_dir(data_dir) {
        Ok(entries) => entries,
        Err(error) => return (Vec::new(), is_denied(&error)),
    };
    let profiles = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|dir| {
            is_profile_dir(dir)
                && (dir == DEFAULT_PROFILE || dir.starts_with(NUMBERED_PROFILE_PREFIX))
        })
        .map(|dir| Profile {
            name: dir.clone(),
            dir,
        })
        .collect();
    (sorted_profiles(profiles), false)
}

/// A single plain folder name inside the data folder: nothing that could
/// lead out of it (separators, `..`) or hide what it is.
fn is_profile_dir(dir: &str) -> bool {
    !dir.is_empty()
        && dir.chars().count() <= MAX_NAME_CHARS
        && dir != "."
        && dir != ".."
        && !dir
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || is_deceptive(c))
}

/// `Default` first, then numbered profiles by number, then the rest by
/// name; at most `MAX_PROFILES`.
fn sorted_profiles(mut profiles: Vec<Profile>) -> Vec<Profile> {
    fn order(dir: &str) -> (u8, u64, &str) {
        if dir == DEFAULT_PROFILE {
            return (0, 0, dir);
        }
        match dir
            .strip_prefix(NUMBERED_PROFILE_PREFIX)
            .and_then(|number| number.parse::<u64>().ok())
        {
            Some(number) => (1, number, dir),
            None => (2, 0, dir),
        }
    }
    profiles.sort_by(|left, right| order(&left.dir).cmp(&order(&right.dir)));
    profiles.truncate(MAX_PROFILES);
    profiles
}

/// The `http` and `https` bookmarks of a `Bookmarks` file, roots in the
/// order of `ROOTS`, each folder's children in order.
fn parse_bookmarks(text: &str) -> Result<Vec<Parsed>, String> {
    let file: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let roots = file
        .get("roots")
        .and_then(Value::as_object)
        .ok_or("it has no bookmark roots")?;
    let mut walk = Walk::default();
    for (key, fallback) in ROOTS {
        let Some(root) = roots.get(key) else {
            continue;
        };
        let name = folder_name(root).unwrap_or_else(|| fallback.to_owned());
        walk.folder(root, &name, 0);
    }
    Ok(walk.found)
}

#[derive(Default)]
struct Walk {
    found: Vec<Parsed>,
    nodes: usize,
}

impl Walk {
    fn full(&self) -> bool {
        self.found.len() >= MAX_BOOKMARKS || self.nodes >= MAX_NODES_PER_FILE
    }

    /// The bookmarks in `folder` (at `path`, `depth` folders below a root).
    fn folder(&mut self, folder: &Value, path: &str, depth: usize) {
        let Some(children) = folder.get("children").and_then(Value::as_array) else {
            return;
        };
        for child in children {
            if self.full() {
                return;
            }
            self.nodes += 1;
            match child.get("type").and_then(Value::as_str) {
                Some("url") => {
                    if let Some(parsed) = bookmark(child, path) {
                        self.found.push(parsed);
                    }
                }
                Some("folder") if depth < MAX_FOLDER_DEPTH => {
                    let name = folder_name(child).unwrap_or_default();
                    let inner = format!("{path}{FOLDER_SEPARATOR}{name}");
                    self.folder(child, &inner, depth + 1);
                }
                _ => {}
            }
        }
    }
}

fn folder_name(folder: &Value) -> Option<String> {
    folder
        .get("name")
        .and_then(Value::as_str)
        .map(clean)
        .filter(|name| !name.is_empty())
}

/// One `url` node, if its URL is an `http` or `https` link with a host.
fn bookmark(node: &Value, folder: &str) -> Option<Parsed> {
    let url = web_url(node.get("url")?.as_str()?)?;
    let title = node
        .get("name")
        .and_then(Value::as_str)
        .map(clean)
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| clean(&url));
    Some(Parsed {
        title,
        folder: folder.to_owned(),
        url,
    })
}

/// `text` as an `http` or `https` URL with a host, as the parser writes it.
fn web_url(text: &str) -> Option<String> {
    if text.len() > MAX_URL_BYTES {
        return None;
    }
    let url = url::Url::parse(text).ok()?;
    let web = matches!(url.scheme(), "http" | "https");
    let host = url.host_str().is_some_and(|host| !host.is_empty());
    let written = String::from(url);
    (web && host && written.len() <= MAX_URL_BYTES).then_some(written)
}

/// The name without characters that could disguise it
/// (`scripts::is_deceptive`), trimmed, at most `MAX_NAME_CHARS` long.
fn clean(name: &str) -> String {
    name.chars()
        .filter(|&c| !is_deceptive(c))
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME_CHARS)
        .collect()
}

/// The URL as matched: without the scheme and a leading `www.`, so typing
/// `https` or `www` does not find every bookmark, and at most
/// `MAX_MATCHED_URL_CHARS` long (the rest is mostly query strings).
fn match_url(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    rest.strip_prefix("www.")
        .unwrap_or(rest)
        .chars()
        .take(MAX_MATCHED_URL_CHARS)
        .collect()
}

/// The key of a bookmark: a hash of its browser and URL.
fn key(browser_id: &str, url: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(browser_id.as_bytes());
    hash.update([0]);
    hash.update(url.as_bytes());
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()[..KEY_HEX_DIGITS]
        .to_owned()
}

/// `profile · folder · URL`, the profile only when the browser has more
/// than one.
fn subtitle(profile: Option<&str>, folder: &str, url: &str) -> String {
    profile
        .into_iter()
        .chain([folder, url])
        .collect::<Vec<_>>()
        .join(SUBTITLE_SEPARATOR)
}

/// The rows of every browser read: each URL once per browser, at most
/// `MAX_BOOKMARKS` in all (the first browsers in `VENDORS` first).
fn build_index(read: Vec<BrowserBookmarks>) -> Index {
    let mut index = Index::default();
    for BrowserBookmarks {
        browser,
        profiles,
        profile_count,
    } in read
    {
        let position = index.browsers.len();
        let mut seen = HashSet::new();
        for (profile, parsed) in &profiles {
            let shown_profile = (profile_count > 1).then_some(profile.name.as_str());
            for bookmark in parsed.iter() {
                if index.entries.len() >= MAX_BOOKMARKS {
                    break;
                }
                if !seen.insert(bookmark.url.as_str()) {
                    continue;
                }
                index.entries.push(Entry {
                    key: key(&browser.id, &bookmark.url),
                    title: bookmark.title.clone(),
                    matched_title: Prepared::new(&bookmark.title),
                    matched_folder: Prepared::new(&bookmark.folder),
                    matched_url: Prepared::ignoring_case_starts(&match_url(&bookmark.url)),
                    subtitle: subtitle(shown_profile, &bookmark.folder, &bookmark.url),
                    url: bookmark.url.clone(),
                    browser: position,
                });
            }
        }
        index.browsers.push(browser);
    }
    index
}

/// The bookmark's score: its best match by title, folder path or URL,
/// each a little weaker than the one before (`TITLE_PENALTY`,
/// `FOLDER_PENALTY`, `URL_PENALTY`), or None below `MIN_MATCH`.
fn score(pattern: &matcher::Pattern, entry: &Entry) -> Option<Score> {
    [
        (&entry.matched_title, TITLE_PENALTY),
        (&entry.matched_folder, FOLDER_PENALTY),
        (&entry.matched_url, URL_PENALTY),
    ]
    .into_iter()
    .filter_map(|(text, penalty)| {
        pattern
            .score_prepared(text)
            .filter(|score| *score >= MIN_MATCH)
            .map(|score| score - penalty)
    })
    .max()
}

/// The "Allow bookmark access" row, if a query of at least
/// `ALLOW_ACCESS_MIN_CHARS` matches the start of a word of its title (in
/// either language) or a keyword. Ranked like a bookmark title
/// (`TITLE_PENALTY`), a level below its match, so it never passes a row
/// whose name is exactly what was typed.
fn allow_access_row(query: &Query) -> Option<Candidate> {
    if query.text.chars().count() < ALLOW_ACCESS_MIN_CHARS {
        return None;
    }
    let names = [ALLOW_ACCESS_TITLE_EN, ALLOW_ACCESS_TITLE_KO];
    let score = query
        .pattern
        .best_score(
            names
                .into_iter()
                .chain(ALLOW_ACCESS_KEYWORDS.iter().copied()),
        )
        .filter(|score| *score >= ALLOW_ACCESS_MIN_MATCH)?;
    let (title, subtitle) = match query.locale {
        Locale::En => (ALLOW_ACCESS_TITLE_EN, ALLOW_ACCESS_SUBTITLE_EN),
        Locale::Ko => (ALLOW_ACCESS_TITLE_KO, ALLOW_ACCESS_SUBTITLE_KO),
    };
    Some(Candidate {
        key: ALLOW_ACCESS_KEY.into(),
        title: title.into(),
        subtitle: Some(subtitle.into()),
        kind: ResultKind::Bookmark,
        icon: None,
        revealable: false,
        argument: None,
        score: score - TITLE_PENALTY,
    })
}

impl Provider for Bookmarks {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    /// The best `MAX_CANDIDATES` bookmarks, and the "Allow bookmark access"
    /// row while access is blocked and the query matches it; an empty query
    /// lists none.
    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.text.is_empty() {
            return Vec::new();
        }
        let access_row = self
            .access_blocked()
            .then(|| allow_access_row(query))
            .flatten();
        let index = self.index();
        let mut found: Vec<(Score, &Entry)> = Vec::new();
        for (position, entry) in index.entries.iter().enumerate() {
            if position % CANCEL_CHECK_EVERY == 0 && query.cancel.is_cancelled() {
                return Vec::new();
            }
            if let Some(score) = score(&query.pattern, entry) {
                found.push((score, entry));
            }
        }
        // Stable: equal scores keep the order of the files.
        found.sort_by(|(left, _), (right, _)| right.cmp(left));
        found.truncate(MAX_CANDIDATES);
        let mut targets = lock(&self.targets);
        let bookmarks = found.into_iter().map(|(score, entry)| {
            let browser = &index.browsers[entry.browser];
            targets.bind(
                &entry.key,
                Target {
                    url: entry.url.clone(),
                    browser: browser.clone(),
                },
            );
            Candidate {
                key: entry.key.clone(),
                title: entry.title.clone(),
                subtitle: Some(entry.subtitle.clone()),
                kind: ResultKind::Bookmark,
                icon: browser.icon.as_deref().map(icons::url),
                revealable: false,
                argument: None,
                score,
            }
        });
        access_row.into_iter().chain(bookmarks).collect()
    }

    /// Opens the URL shown in the bookmark's browser, or in the system's
    /// default browser if that one is no longer found. The access row opens
    /// the bookmark access notice.
    fn resolve(&self, key: &str) -> Option<Action> {
        if key == ALLOW_ACCESS_KEY {
            return Some(Action::OpenBookmarkAccessNotice);
        }
        let target = lock(&self.targets).get(key).cloned()?;
        let found = self.shared.found();
        let browser = found
            .browsers
            .iter()
            .find(|browser| browser.id == target.browser.id)
            .cloned();
        Some(Action::WebSearch {
            url: target.url,
            browser,
        })
    }

    /// Finds the browsers again and reads the files that changed. The
    /// first time, tells `on_first_read` whether access is blocked.
    fn refresh(&self) {
        let found = (self.shared.discover)();
        *self
            .shared
            .found
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(found);
        self.shared.reload();
        let first_read = lock(&self.shared.first_read).take();
        if let Some(first_read) = first_read {
            first_read(self.access_blocked());
        }
    }

    fn max_rows(&self) -> Option<usize> {
        Some(MAX_ROWS)
    }

    fn panel_opened(&self) {
        self.reload_in_background();
    }
}

impl IconSource for Bookmarks {
    fn path_for_icon(&self, icon: &str) -> Option<PathBuf> {
        self.index()
            .browsers
            .iter()
            .find(|browser| browser.icon.as_deref() == Some(icon))
            .map(|browser| browser.app.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::launcher::{match_level, usage::Usage, Locale, Registry, SearchScope};

    const CHROME: &Vendor = &VENDORS[0];
    const EDGE: &Vendor = &VENDORS[1];

    fn browser(vendor: &Vendor, name: &str) -> Browser {
        Browser {
            id: vendor.browser_id().unwrap_or(vendor.mac_bundle_id).into(),
            name: name.into(),
            app: PathBuf::from(format!("/Applications/{name}.app")),
            icon: Some(format!("{:016x}", name.len())),
        }
    }

    fn url_node(name: &str, url: &str) -> Value {
        serde_json::json!({ "type": "url", "name": name, "url": url })
    }

    fn folder_node(name: &str, children: Vec<Value>) -> Value {
        serde_json::json!({ "type": "folder", "name": name, "children": children })
    }

    fn bookmarks_file(bar: Vec<Value>, other: Vec<Value>) -> String {
        serde_json::json!({
            "checksum": "x",
            "roots": {
                "bookmark_bar": folder_node("Bookmarks bar", bar),
                "other": folder_node("Other bookmarks", other),
                "synced": folder_node("Mobile bookmarks", vec![]),
            },
            "version": 1
        })
        .to_string()
    }

    fn local_state(profiles: &[(&str, &str)]) -> String {
        let cache: serde_json::Map<String, Value> = profiles
            .iter()
            .map(|(dir, name)| ((*dir).to_owned(), serde_json::json!({ "name": name })))
            .collect();
        serde_json::json!({ "profile": { "info_cache": cache } }).to_string()
    }

    #[test]
    fn parses_web_bookmarks_with_their_folders_in_order() {
        let text = bookmarks_file(
            vec![
                url_node("Pull requests", "https://github.com/pulls"),
                folder_node(
                    "Work",
                    vec![
                        url_node("Docs", "https://docs.example.com/a b"),
                        url_node("Script", "javascript:alert(1)"),
                        folder_node("Deep", vec![url_node("", "http://deep.example/")]),
                    ],
                ),
                url_node("Local", "file:///etc/passwd"),
                url_node("Bidi \u{202e}name", "https://example.org"),
            ],
            vec![url_node("Later", "https://later.example/")],
        );
        let parsed = parse_bookmarks(&text).unwrap();
        let rows: Vec<(&str, &str, &str)> = parsed
            .iter()
            .map(|p| (p.title.as_str(), p.folder.as_str(), p.url.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Pull requests", "Bookmarks bar", "https://github.com/pulls"),
                (
                    "Docs",
                    "Bookmarks bar/Work",
                    "https://docs.example.com/a%20b"
                ),
                (
                    "http://deep.example/",
                    "Bookmarks bar/Work/Deep",
                    "http://deep.example/"
                ),
                ("Bidi name", "Bookmarks bar", "https://example.org/"),
                ("Later", "Other bookmarks", "https://later.example/"),
            ]
        );
    }

    #[test]
    fn a_broken_file_is_an_error_and_deep_folders_stop() {
        assert!(parse_bookmarks("{").is_err());
        assert!(parse_bookmarks("{\"roots\": 3}").is_err());
        assert_eq!(parse_bookmarks("{\"roots\": {}}").unwrap(), []);
        let mut deep = vec![url_node("Bottom", "https://bottom.example/")];
        for level in (0..=MAX_FOLDER_DEPTH).rev() {
            deep = vec![
                url_node(
                    &format!("At {level}"),
                    &format!("https://e.example/{level}"),
                ),
                folder_node(&format!("F{level}"), deep),
            ];
        }
        let parsed = parse_bookmarks(&bookmarks_file(deep, vec![])).unwrap();
        // Folders F0..F{MAX-1} are entered; the one below is not.
        assert_eq!(parsed.len(), MAX_FOLDER_DEPTH + 1);
        assert!(parsed.iter().all(|p| p.title != "Bottom"));
    }

    #[test]
    fn web_urls_only() {
        assert_eq!(
            web_url("https://Example.com"),
            Some("https://example.com/".into())
        );
        for refused in [
            "javascript:void(0)",
            "chrome://settings",
            "data:text/html,hi",
            "file:///tmp/a",
            "mailto:a@example.com",
            "https://",
            "not a url",
        ] {
            assert_eq!(web_url(refused), None, "{refused}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES));
        assert_eq!(web_url(&long), None);
    }

    #[test]
    fn profiles_come_from_local_state_default_first() {
        let text = local_state(&[
            ("Profile 10", "Ten"),
            ("Profile 2", "Work"),
            ("Default", "Personal"),
            ("Guest Profile", ""),
            ("../evil", "Evil"),
            ("a/b", "Slash"),
        ]);
        let profiles = profiles_from_local_state(&text).unwrap();
        let dirs: Vec<(&str, &str)> = profiles
            .iter()
            .map(|p| (p.dir.as_str(), p.name.as_str()))
            .collect();
        assert_eq!(
            dirs,
            [
                ("Default", "Personal"),
                ("Profile 2", "Work"),
                ("Profile 10", "Ten"),
                ("Guest Profile", "Guest Profile"),
            ]
        );
        assert!(profiles_from_local_state("{}").is_err());
        assert!(profiles_from_local_state("nope").is_err());
    }

    #[test]
    fn windows_keys_may_carry_a_suffix_bundle_ids_may_not() {
        assert!(same_browser(
            "com.google.Chrome",
            "com.google.Chrome",
            false
        ));
        assert!(!same_browser(
            "com.google.Chrome.beta",
            "com.google.Chrome",
            false
        ));
        assert!(same_browser("Google Chrome", "Google Chrome", true));
        assert!(same_browser("GOOGLE CHROME.ABC123", "Google Chrome", true));
        assert!(!same_browser("Google Chrome Beta", "Google Chrome", true));
        assert!(!same_browser("Google", "Google Chrome", true));
    }

    #[test]
    fn subtitles_name_the_profile_only_when_there_are_several() {
        assert_eq!(
            subtitle(None, "Bookmarks bar/Work", "https://a.example/"),
            "Bookmarks bar/Work · https://a.example/"
        );
        assert_eq!(
            subtitle(Some("Work"), "Other bookmarks", "https://a.example/"),
            "Work · Other bookmarks · https://a.example/"
        );
    }

    #[test]
    fn keys_hash_the_browser_and_url() {
        let chrome = key("com.google.Chrome", "https://a.example/");
        assert_eq!(chrome.len(), KEY_HEX_DIGITS);
        assert!(chrome.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(!chrome.contains("example"));
        assert_eq!(chrome, key("com.google.Chrome", "https://a.example/"));
        assert_ne!(chrome, key("com.microsoft.edgemac", "https://a.example/"));
        assert_ne!(chrome, key("com.google.Chrome", "https://b.example/"));
    }

    /// A data folder with `Local State` and a `Bookmarks` file per profile.
    fn data_dir(profiles: &[(&str, &str, String)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<(&str, &str)> = profiles.iter().map(|(d, n, _)| (*d, *n)).collect();
        fs::write(dir.path().join(LOCAL_STATE_FILE), local_state(&names)).unwrap();
        for (profile, _, bookmarks) in profiles {
            fs::create_dir_all(dir.path().join(profile)).unwrap();
            fs::write(dir.path().join(profile).join(BOOKMARKS_FILE), bookmarks).unwrap();
        }
        dir
    }

    fn provider(sources: Vec<Source>, browsers: Vec<Browser>) -> Bookmarks {
        let found = Discovery::tidy(browsers, None);
        let bookmarks = Bookmarks::new(sources, Box::new(move || found.clone()));
        bookmarks.refresh();
        bookmarks
    }

    fn titles(found: &[Candidate]) -> Vec<&str> {
        found.iter().map(|c| c.title.as_str()).collect()
    }

    fn search(bookmarks: &Bookmarks, text: &str) -> Vec<Candidate> {
        bookmarks.search(&Query::new(text, Locale::En))
    }

    fn work_bookmarks() -> String {
        bookmarks_file(
            vec![
                url_node("Pull requests", "https://github.com/pulls"),
                folder_node(
                    "Pulling",
                    vec![url_node("Rope shop", "https://rope.example/")],
                ),
                url_node("Issues", "https://github.com/issues?q=pull"),
            ],
            vec![url_node("Pull requests again", "https://github.com/pulls")],
        )
    }

    #[test]
    fn each_bookmark_is_one_level_below_its_match() {
        use matcher::{EXACT, LAYOUT_PENALTY, PREFIX, SUBSTRING, WORD_PREFIX};
        for matched in [EXACT, PREFIX, WORD_PREFIX, SUBSTRING] {
            for typed in [matched, matched - LAYOUT_PENALTY] {
                assert!(typed >= MIN_MATCH, "{typed}");
                let level = match_level(typed);
                for penalty in [TITLE_PENALTY, FOLDER_PENALTY, URL_PENALTY] {
                    assert_eq!(
                        match_level(typed - penalty),
                        level - 1,
                        "{typed} - {penalty}"
                    );
                }
                // The access row, ranked like a title, from a word prefix up.
                if typed >= ALLOW_ACCESS_MIN_MATCH {
                    assert_eq!(match_level(typed - TITLE_PENALTY), level - 1, "{typed}");
                }
            }
        }
        // Scattered letters are left out.
        const { assert!(matcher::SUBSEQUENCE < MIN_MATCH) };
    }

    #[test]
    fn finds_by_title_then_folder_then_url() {
        let chrome_dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: chrome_dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        let found = search(&bookmarks, "pull");
        // The second "Pull requests" is the same URL: left out.
        assert_eq!(titles(&found), ["Pull requests", "Rope shop", "Issues"]);
        assert_eq!(found[0].score, matcher::PREFIX - TITLE_PENALTY);
        assert_eq!(found[1].score, matcher::WORD_PREFIX - FOLDER_PENALTY);
        // `q=pull`: a word in the URL.
        assert_eq!(found[2].score, matcher::WORD_PREFIX - URL_PENALTY);
        assert!(found.iter().all(|c| c.kind == ResultKind::Bookmark));
        assert_eq!(
            found[0].subtitle.as_deref(),
            Some("Bookmarks bar · https://github.com/pulls")
        );
        assert_eq!(
            found[0].icon,
            Some(icons::url(&format!("{:016x}", "Google Chrome".len())))
        );
        assert_eq!(
            bookmarks.resolve(&found[0].key),
            Some(Action::WebSearch {
                url: "https://github.com/pulls".into(),
                browser: Some(browser(CHROME, "Google Chrome")),
            })
        );
        // `https` and `www` do not find every bookmark; scattered letters
        // find nothing.
        assert!(search(&bookmarks, "https").is_empty());
        assert!(search(&bookmarks, "prq").is_empty());
        assert!(search(&bookmarks, "").is_empty());
        assert_eq!(bookmarks.resolve("0123456789abcdef"), None);
        assert_eq!(
            bookmarks.path_for_icon(&format!("{:016x}", "Google Chrome".len())),
            Some(PathBuf::from("/Applications/Google Chrome.app"))
        );
    }

    #[test]
    fn reads_installed_browsers_and_every_profile() {
        let chrome_dir = data_dir(&[
            ("Default", "Personal", work_bookmarks()),
            (
                "Profile 1",
                "Work",
                bookmarks_file(
                    vec![
                        url_node("Pull requests", "https://github.com/pulls"),
                        url_node("Pull board", "https://board.example/"),
                    ],
                    vec![],
                ),
            ),
        ]);
        let edge_dir = data_dir(&[(
            "Default",
            "Edge",
            bookmarks_file(vec![url_node("Pull Edge", "https://edge.example/")], vec![]),
        )]);
        let sources = || {
            vec![
                Source {
                    vendor: CHROME,
                    data_dir: chrome_dir.path().to_path_buf(),
                },
                Source {
                    vendor: EDGE,
                    data_dir: edge_dir.path().to_path_buf(),
                },
            ]
        };
        // Edge is not installed: its folder is not read.
        let chrome_only = provider(sources(), vec![browser(CHROME, "Google Chrome")]);
        let found = search(&chrome_only, "pull");
        assert_eq!(
            titles(&found),
            ["Pull requests", "Pull board", "Rope shop", "Issues"]
        );
        assert_eq!(
            found[1].subtitle.as_deref(),
            Some("Work · Bookmarks bar · https://board.example/")
        );
        assert_eq!(
            found[0].subtitle.as_deref(),
            Some("Personal · Bookmarks bar · https://github.com/pulls")
        );
        let both = provider(
            sources(),
            vec![
                browser(CHROME, "Google Chrome"),
                browser(EDGE, "Microsoft Edge"),
            ],
        );
        let found = search(&both, "pull edge");
        assert_eq!(titles(&found), ["Pull Edge"]);
        assert_eq!(
            found[0].subtitle.as_deref(),
            Some("Bookmarks bar · https://edge.example/")
        );
        assert_ne!(
            key(&browser(CHROME, "").id, "https://edge.example/"),
            found[0].key
        );
    }

    #[test]
    fn without_local_state_the_profile_folders_are_used() {
        let dir = tempfile::tempdir().unwrap();
        for profile in ["Default", "Profile 3", "System Profile"] {
            fs::create_dir_all(dir.path().join(profile)).unwrap();
            fs::write(
                dir.path().join(profile).join(BOOKMARKS_FILE),
                bookmarks_file(
                    vec![url_node(
                        &format!("Pull {profile}"),
                        &format!("https://example.com/{}", profile.replace(' ', "")),
                    )],
                    vec![],
                ),
            )
            .unwrap();
        }
        fs::write(dir.path().join(LOCAL_STATE_FILE), "{ broken").unwrap();
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        let found = search(&bookmarks, "pull");
        assert_eq!(titles(&found), ["Pull Default", "Pull Profile 3"]);
        assert!(found[0]
            .subtitle
            .as_deref()
            .unwrap()
            .starts_with("Default · "));
    }

    #[test]
    fn a_broken_or_oversized_file_is_left_out() {
        let dir = data_dir(&[
            ("Default", "A", "{ not json".into()),
            ("Profile 1", "B", work_bookmarks()),
        ]);
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        assert_eq!(search(&bookmarks, "pull requests").len(), 1);
        let big = dir.path().join("big");
        fs::write(&big, vec![b' '; 11]).unwrap();
        assert!(read_limited(&big, 10).is_err());
        assert!(read_limited(&big, 11).is_ok());
    }

    #[test]
    fn reads_a_changed_file_again_when_the_panel_opens() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        assert!(search(&bookmarks, "fresh").is_empty());
        // Unchanged: nothing is rebuilt, also when `Local State` changed
        // without changing the profiles.
        let before = bookmarks.index();
        bookmarks.panel_opened();
        bookmarks.wait_for_reload();
        assert!(Arc::ptr_eq(&before, &bookmarks.index()));
        fs::write(
            dir.path().join(LOCAL_STATE_FILE),
            serde_json::json!({
                "browser": { "last_run": 2 },
                "profile": { "info_cache": { "Default": { "name": "Me" } } }
            })
            .to_string(),
        )
        .unwrap();
        bookmarks.panel_opened();
        bookmarks.wait_for_reload();
        assert!(Arc::ptr_eq(&before, &bookmarks.index()));
        // A new size (and usually time) marks the file changed.
        std::thread::sleep(Duration::from_millis(20));
        fs::write(
            dir.path().join("Default").join(BOOKMARKS_FILE),
            bookmarks_file(
                vec![url_node("Fresh page", "https://fresh.example/")],
                vec![],
            ),
        )
        .unwrap();
        bookmarks.panel_opened();
        bookmarks.wait_for_reload();
        assert_eq!(titles(&search(&bookmarks, "fresh")), ["Fresh page"]);
        assert!(search(&bookmarks, "pull").is_empty());
    }

    #[test]
    fn an_uninstalled_browser_opens_in_the_default_one() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let installed = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&installed);
        let bookmarks = Bookmarks::new(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            Box::new(move || {
                let browsers = if flag.load(Ordering::Acquire) {
                    vec![browser(CHROME, "Google Chrome")]
                } else {
                    Vec::new()
                };
                Discovery::tidy(browsers, None)
            }),
        );
        bookmarks.refresh();
        let found = search(&bookmarks, "pull requests");
        installed.store(false, Ordering::Release);
        bookmarks.refresh();
        assert_eq!(
            bookmarks.resolve(&found[0].key),
            Some(Action::WebSearch {
                url: "https://github.com/pulls".into(),
                browser: None,
            })
        );
        assert!(search(&bookmarks, "pull").is_empty());
    }

    async fn quit_ids(registry: &Registry, sequence: u64) -> Vec<String> {
        registry
            .search("quit", Locale::En, sequence, SearchScope::Apps)
            .await
            .results
            .into_iter()
            .map(|result| result.id)
            .collect()
    }

    #[tokio::test]
    async fn bookmarks_stay_below_an_exact_name_and_count_by_hash() {
        let dir = data_dir(&[(
            "Default",
            "Me",
            bookmarks_file(vec![url_node("Quit", "https://quit.example/")], vec![]),
        )]);
        let bookmarks: Arc<dyn Provider> = Arc::new(provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        ));
        let registry = Registry::new(
            vec![
                Arc::clone(&bookmarks),
                Arc::new(super::super::builtin::BuiltinCommands),
            ],
            Usage::in_memory(),
        )
        .unwrap();
        let found = quit_ids(&registry, 1).await;
        let bookmark_id = found
            .iter()
            .find(|id| id.starts_with("bookmark:"))
            .unwrap()
            .clone();
        // Run the bookmark often: it still stays below Quit RatelPaw.
        for _ in 0..50 {
            assert!(registry.record_use(&bookmark_id));
        }
        let found = quit_ids(&registry, 2).await;
        assert_eq!(found[0], "builtin:quit");
        assert!(found.contains(&bookmark_id));
        assert!(!bookmark_id.contains("quit.example"));
        assert!(matches!(
            registry.resolve(&bookmark_id),
            Ok(Action::WebSearch { .. })
        ));
        // A made-up key is not run.
        assert!(registry.resolve("bookmark:0123456789abcdef").is_err());
    }

    /// Reads this computer's bookmarks; run by hand with `--ignored`.
    #[test]
    #[ignore = "reads the bookmarks of the browsers installed here"]
    fn reads_this_computers_bookmarks() {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let bookmarks = Bookmarks::for_platform(home);
        bookmarks.refresh();
        let index = bookmarks.index();
        let names: Vec<&str> = index.browsers.iter().map(|b| b.name.as_str()).collect();
        println!(
            "browsers read: {names:?}; bookmarks: {}",
            index.entries.len()
        );
        let started = std::time::Instant::now();
        let found = bookmarks.search(&Query::new("a", Locale::En));
        println!(
            "search \"a\": {} rows in {:?}",
            found.len(),
            started.elapsed()
        );
    }

    fn nested(levels: usize) -> String {
        let mut deep = vec![url_node("Bottom", "https://bottom.example/")];
        for level in (0..levels).rev() {
            deep = vec![folder_node(&format!("F{level}"), deep)];
        }
        bookmarks_file(deep, vec![])
    }

    #[test]
    fn a_file_nested_deeper_than_the_parser_accepts_is_left_out() {
        assert!(parse_bookmarks(&nested(MAX_PARSED_FOLDER_DEPTH)).is_ok());
        assert!(parse_bookmarks(&nested(MAX_PARSED_FOLDER_DEPTH + 1)).is_err());
    }

    #[test]
    fn a_file_stops_after_max_nodes() {
        let mut children: Vec<Value> = (0..MAX_NODES_PER_FILE)
            .map(|_| serde_json::json!({ "type": "folder", "name": "", "children": [] }))
            .collect();
        children.push(url_node("Late", "https://late.example/"));
        let mut walk = Walk::default();
        walk.folder(&serde_json::json!({ "children": children }), "Root", 0);
        assert_eq!(walk.nodes, MAX_NODES_PER_FILE);
        assert!(walk.found.is_empty());
    }

    #[test]
    fn at_most_max_bookmarks_in_all_and_max_profiles() {
        let parsed = |prefix: &str, count: usize| {
            Arc::new(
                (0..count)
                    .map(|index| Parsed {
                        title: format!("{prefix} {index}"),
                        folder: "Bookmarks bar".into(),
                        url: format!("https://{prefix}.example/{index}"),
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let profile = Profile {
            dir: DEFAULT_PROFILE.into(),
            name: "Me".into(),
        };
        let index = build_index(vec![
            BrowserBookmarks {
                browser: browser(CHROME, "Google Chrome"),
                profiles: vec![(profile.clone(), parsed("chrome", MAX_BOOKMARKS - 5))],
                profile_count: 1,
            },
            BrowserBookmarks {
                browser: browser(EDGE, "Microsoft Edge"),
                profiles: vec![(profile, parsed("edge", 10))],
                profile_count: 1,
            },
        ]);
        assert_eq!(index.entries.len(), MAX_BOOKMARKS);
        assert_eq!(
            index.entries.iter().filter(|e| e.browser == 1).count(),
            5,
            "the second browser gets what is left"
        );
        let many = (0..MAX_PROFILES + 8)
            .map(|number| Profile {
                dir: format!("Profile {number}"),
                name: format!("P{number}"),
            })
            .collect();
        let kept = sorted_profiles(many);
        assert_eq!(kept.len(), MAX_PROFILES);
        assert_eq!(kept[0].dir, "Profile 0");
        assert_eq!(
            kept[MAX_PROFILES - 1].dir,
            format!("Profile {}", MAX_PROFILES - 1)
        );
    }

    #[tokio::test]
    async fn an_answer_keeps_max_rows_chosen_after_the_usage_boost() {
        let many = (0..MAX_CANDIDATES + 5)
            .map(|index| {
                url_node(
                    &format!("Pull {index}"),
                    &format!("https://p.example/{index}"),
                )
            })
            .collect();
        let dir = data_dir(&[("Default", "Me", bookmarks_file(many, vec![]))]);
        let bookmarks = Arc::new(provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        ));
        // The provider returns more than an answer keeps.
        let found = search(&bookmarks, "pull");
        assert_eq!(found.len(), MAX_CANDIDATES);
        assert_eq!(found[0].title, "Pull 0");
        let registry = Registry::new(
            vec![
                Arc::clone(&bookmarks) as Arc<dyn Provider>,
                Arc::new(super::super::builtin::BuiltinCommands),
            ],
            Usage::in_memory(),
        )
        .unwrap();
        let titles_of = |results: &[crate::launcher::SearchResult]| {
            results
                .iter()
                .filter(|result| result.kind == ResultKind::Bookmark)
                .map(|result| result.title.clone())
                .collect::<Vec<_>>()
        };
        let first = registry
            .search("pull", Locale::En, 1, SearchScope::Apps)
            .await
            .results;
        let shown = titles_of(&first);
        assert_eq!(shown.len(), MAX_ROWS);
        assert_eq!(shown[MAX_ROWS - 1], format!("Pull {}", MAX_ROWS - 1));
        // The 12th of the equal matches, run often, makes it in first.
        let often = found
            .iter()
            .find(|candidate| candidate.title == format!("Pull {}", MAX_ROWS + 1))
            .unwrap();
        for _ in 0..5 {
            assert!(registry.record_use(&format!("{PROVIDER_ID}:{}", often.key)));
        }
        let again = titles_of(
            &registry
                .search("pull", Locale::En, 2, SearchScope::Apps)
                .await
                .results,
        );
        assert_eq!(again.len(), MAX_ROWS);
        assert_eq!(again[0], format!("Pull {}", MAX_ROWS + 1));
        assert_eq!(again[1], "Pull 0");
    }

    #[test]
    fn a_newer_search_stops_a_search() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        assert!(!search(&bookmarks, "pull").is_empty());
        let cancelled = super::super::CancelToken {
            newest: Arc::new(std::sync::atomic::AtomicU64::new(2)),
            mine: 1,
        };
        let query = Query::with_cancel("pull", Locale::En, cancelled);
        assert!(bookmarks.search(&query).is_empty());
    }

    #[test]
    fn only_the_start_of_a_long_url_is_matched() {
        let path = "a".repeat(MAX_MATCHED_URL_CHARS);
        let url = format!("https://www.long.example/{path}zzqfar");
        assert_eq!(match_url(&url).chars().count(), MAX_MATCHED_URL_CHARS);
        assert!(match_url(&url).starts_with("long.example/"));
        let dir = data_dir(&[(
            "Default",
            "Me",
            bookmarks_file(vec![url_node("Long page", &url)], vec![]),
        )]);
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        assert!(search(&bookmarks, "zzqfar").is_empty());
        assert_eq!(titles(&search(&bookmarks, "long.example")), ["Long page"]);
    }

    #[test]
    fn only_a_refusal_counts_as_denied() {
        assert!(is_denied(&io::Error::from(io::ErrorKind::PermissionDenied)));
        assert!(!is_denied(&io::Error::from(io::ErrorKind::NotFound)));
        #[cfg(unix)]
        {
            // EPERM (macOS without Full Disk Access) and EACCES.
            assert!(is_denied(&io::Error::from_raw_os_error(1)));
            assert!(is_denied(&io::Error::from_raw_os_error(13)));
            // ENOENT.
            assert!(!is_denied(&io::Error::from_raw_os_error(2)));
        }
        let missing = tempfile::tempdir().unwrap().path().join("gone");
        assert!(!metadata_denied(&missing));
        assert!(!profiles_on_disk(&missing).1);
    }

    #[test]
    fn a_file_refused_again_is_logged_once_even_after_it_changed() {
        let refused = || ReadError::from(io::Error::from(io::ErrorKind::PermissionDenied));
        let cached = |stamp: Stamp, denied: bool| Cached {
            stamp,
            value: (),
            denied,
        };
        let before: Stamp = (None, 10);
        // Chrome rewrote `Local State`: a new time and size.
        let rewritten = cached((Some(SystemTime::UNIX_EPOCH), 99), true);
        assert!(logged_before(Some(&rewritten), &refused()));
        assert!(logged_before(Some(&cached(before, true)), &refused()));
        // Refused for the first time, or another failure: logged.
        assert!(!logged_before::<()>(None, &refused()));
        assert!(!logged_before(Some(&cached(before, false)), &refused()));
        let broken = ReadError::from(String::from("it is broken"));
        assert!(!logged_before(Some(&cached(before, true)), &broken));
    }

    /// A provider that counts refusals as blocked access, reading Chrome
    /// from `dir`.
    fn reporting(dir: &Path) -> Bookmarks {
        let found = Discovery::tidy(vec![browser(CHROME, "Google Chrome")], None);
        Bookmarks::reporting_denied(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.to_path_buf(),
            }],
            Box::new(move || found.clone()),
        )
    }

    #[test]
    fn a_missing_data_folder_or_file_is_not_blocked() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = reporting(&dir.path().join("Never run"));
        bookmarks.refresh();
        assert!(!bookmarks.access_blocked());
        let profile_only = data_dir(&[("Default", "Me", work_bookmarks())]);
        fs::remove_file(profile_only.path().join("Default").join(BOOKMARKS_FILE)).unwrap();
        let bookmarks = reporting(profile_only.path());
        bookmarks.refresh();
        assert!(!bookmarks.access_blocked());
        assert!(search(&bookmarks, "allow bookmark").is_empty());
    }

    #[cfg(unix)]
    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_refused_data_folder_blocks_until_allowed() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        set_mode(dir.path(), 0o000);
        let bookmarks = reporting(dir.path());
        let told = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&told);
        bookmarks.on_first_read(Box::new(move |blocked| lock(&record).push(blocked)));
        bookmarks.refresh();
        assert!(bookmarks.access_blocked());
        assert_eq!(*lock(&told), [true]);
        assert!(!bookmarks.check_access());
        // Told once per run, not on later reads.
        bookmarks.refresh();
        assert_eq!(*lock(&told), [true]);
        set_mode(dir.path(), 0o755);
        assert!(bookmarks.check_access());
        assert!(!bookmarks.access_blocked());
        assert_eq!(
            titles(&search(&bookmarks, "pull requests")),
            ["Pull requests"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_refused_file_is_read_again_although_unchanged() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let file = dir.path().join("Default").join(BOOKMARKS_FILE);
        set_mode(&file, 0o000);
        let bookmarks = reporting(dir.path());
        bookmarks.refresh();
        assert!(bookmarks.access_blocked());
        assert!(search(&bookmarks, "pull requests")
            .iter()
            .all(|found| found.key == ALLOW_ACCESS_KEY));
        // Same time and size: still read again, and the rows rebuilt.
        set_mode(&file, 0o644);
        bookmarks.panel_opened();
        bookmarks.wait_for_reload();
        assert!(!bookmarks.access_blocked());
        assert_eq!(
            titles(&search(&bookmarks, "pull requests")),
            ["Pull requests"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_access_row_shows_only_while_blocked_and_asked_for() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let state = dir.path().join(LOCAL_STATE_FILE);
        set_mode(&state, 0o000);
        let profile = dir.path().join("Default");
        set_mode(&profile, 0o000);
        let bookmarks = reporting(dir.path());
        bookmarks.refresh();
        assert!(bookmarks.access_blocked());
        let access = |text: &str, locale: Locale| {
            bookmarks
                .search(&Query::new(text, locale))
                .into_iter()
                .find(|found| found.key == ALLOW_ACCESS_KEY)
        };
        for text in [
            "bookmark",
            "Allow",
            "북마크",
            "권한",
            "permission",
            "full disk",
        ] {
            assert!(access(text, Locale::En).is_some(), "{text}");
        }
        for text in ["", "a", "zz", "chrome", "llow", "pull"] {
            assert!(access(text, Locale::En).is_none(), "{text}");
        }
        let english = access("bookmark", Locale::En).unwrap();
        assert_eq!(english.title, "Allow bookmark access");
        assert_eq!(english.kind, ResultKind::Bookmark);
        assert!(english.score < matcher::EXACT - TITLE_PENALTY + 1);
        assert_eq!(
            access("북마크", Locale::Ko).unwrap().title,
            "북마크 접근 허용"
        );
        assert_eq!(
            bookmarks.resolve(ALLOW_ACCESS_KEY),
            Some(Action::OpenBookmarkAccessNotice)
        );
        set_mode(&state, 0o644);
        set_mode(&profile, 0o755);
        assert!(bookmarks.check_access());
        assert!(access("bookmark", Locale::En).is_none());
    }

    #[test]
    fn readable_files_are_not_blocked_and_tell_the_first_read() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let bookmarks = reporting(dir.path());
        let told = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&told);
        bookmarks.on_first_read(Box::new(move |blocked| lock(&record).push(blocked)));
        // Opening the panel before the first refresh does not count.
        bookmarks.panel_opened();
        bookmarks.wait_for_reload();
        assert!(lock(&told).is_empty());
        bookmarks.refresh();
        assert_eq!(*lock(&told), [false]);
        assert!(bookmarks.check_access());
        assert!(search(&bookmarks, "bookmark")
            .iter()
            .all(|found| found.key != ALLOW_ACCESS_KEY));
    }

    #[test]
    fn account_bookmarks_are_read_with_the_others() {
        let dir = data_dir(&[("Default", "Me", work_bookmarks())]);
        let account = dir.path().join("Default").join(ACCOUNT_BOOKMARKS_FILE);
        fs::write(
            &account,
            bookmarks_file(
                vec![
                    url_node("Pull requests (account)", "https://github.com/pulls"),
                    url_node("Pull account", "https://account.example/"),
                ],
                vec![],
            ),
        )
        .unwrap();
        let bookmarks = provider(
            vec![Source {
                vendor: CHROME,
                data_dir: dir.path().to_path_buf(),
            }],
            vec![browser(CHROME, "Google Chrome")],
        );
        // The same URL in both files is listed once, from `Bookmarks`.
        assert_eq!(
            titles(&search(&bookmarks, "pull")),
            ["Pull requests", "Pull account", "Rope shop", "Issues"]
        );
        // A change to the account file alone is read when the panel opens.
        std::thread::sleep(Duration::from_millis(20));
        fs::write(
            &account,
            bookmarks_file(
                vec![url_node("Account fresh", "https://fresh.example/")],
                vec![],
            ),
        )
        .unwrap();
        bookmarks.panel_opened();
        bookmarks.wait_for_reload();
        assert_eq!(titles(&search(&bookmarks, "fresh")), ["Account fresh"]);
        assert!(search(&bookmarks, "pull account").is_empty());
    }
}
