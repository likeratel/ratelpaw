//! File search with Spotlight (macOS), through the Metadata framework.
//!
//! `mdfind` was the plan, but it prints nothing until its query has finished
//! gathering: in a home folder with many matches ("readme") that took
//! 11–16 s, so any useful timeout would return no files at all. `MDQuery`
//! runs in-process, stops by itself after `limit` matches, hands over what it
//! has gathered so far when the deadline comes, and is stopped as soon as a
//! newer search starts. No process or shell is involved.
//!
//! Common names come back within the registry's short budget; rare ones
//! need a full pass over the index (about 0.7 s), so their results arrive
//! as a late answer (`Provider::late_budget`).
//!
//! The query is `kMDItemFSName == "*<text>*"c`: the text is escaped for the
//! query language (`\`, `"`, `*`, `?`), so it can only ever be a file name
//! fragment. Searches cover the home folder's visible folders (not
//! `~/Library`) and iCloud Drive.

use std::{
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    ptr::NonNull,
    thread,
    time::{Duration, Instant},
};

use objc2_core_foundation::{CFArray, CFRetained, CFString};

use super::{is_noise, FileSource};
use crate::launcher::Query;

/// Spotlight stops here and returns what it has. A query with few matches
/// has to look through the whole index, which took about 0.7 s here.
const QUERY_DEADLINE: Duration = Duration::from_millis(1200);
/// How long a search waits for Spotlight before answering with the other
/// results; common names are usually in by then.
const TIME_BUDGET: Duration = Duration::from_millis(100);
/// Spotlight's answer is still taken this long after the search started
/// (`search-updated`): the deadline plus setup and filtering.
const LATE_BUDGET: Duration = Duration::from_millis(1500);
/// How long one turn of the run loop waits for Spotlight's progress.
const RUN_LOOP_SLICE_SECONDS: f64 = 0.02;
/// Folders in the home folder that are never searched.
const SKIPPED_HOME_FOLDERS: [&str; 1] = ["Library"];
const ICLOUD_DRIVE: [&str; 3] = ["Library", "Mobile Documents", "com~apple~CloudDocs"];
const MAX_QUERY_TEXT_CHARS: usize = 256;

type MDQueryRef = *mut c_void;
type CFTypeRef = *const c_void;

const MD_QUERY_ASYNCHRONOUS: usize = 0;
/// `kCFRunLoopRunFinished`: the run loop had nothing to wait for.
const RUN_LOOP_FINISHED: i32 = 1;

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn MDQueryCreate(
        allocator: CFTypeRef,
        query_string: *const CFString,
        value_list_attrs: CFTypeRef,
        sorting_attrs: CFTypeRef,
    ) -> MDQueryRef;
    fn MDQuerySetSearchScope(query: MDQueryRef, scope: *const CFArray, options: u32);
    fn MDQuerySetMaxCount(query: MDQueryRef, size: isize);
    fn MDQuerySetBatchingParameters(query: MDQueryRef, params: MDQueryBatchingParams);
    fn MDQueryExecute(query: MDQueryRef, options: usize) -> u8;
    fn MDQueryStop(query: MDQueryRef);
    fn MDQueryIsGatheringComplete(query: MDQueryRef) -> u8;
    fn MDQueryDisableUpdates(query: MDQueryRef);
    fn MDQueryGetResultCount(query: MDQueryRef) -> isize;
    fn MDQueryGetResultAtIndex(query: MDQueryRef, index: isize) -> CFTypeRef;
    fn MDItemCreate(allocator: CFTypeRef, path: *const CFString) -> CFTypeRef;
    fn MDItemCopyAttribute(item: CFTypeRef, name: *const CFString) -> CFTypeRef;
    static kMDItemPath: *const CFString;
    static kMDItemDisplayName: *const CFString;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CFTypeRef);
    fn CFGetTypeID(object: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFRunLoopRunInMode(mode: CFTypeRef, seconds: f64, return_after_source: u8) -> i32;
    static kCFRunLoopDefaultMode: CFTypeRef;
}

/// `MDQueryBatchingParams`: how many results or milliseconds Spotlight
/// collects before it reports them.
#[repr(C)]
struct MDQueryBatchingParams {
    first_max_num: usize,
    first_max_ms: usize,
    progress_max_num: usize,
    progress_max_ms: usize,
    update_max_num: usize,
    update_max_ms: usize,
}

/// Report early and often, so a deadline still finds results to return.
const BATCHING: MDQueryBatchingParams = MDQueryBatchingParams {
    first_max_num: 50,
    first_max_ms: 30,
    progress_max_num: 100,
    progress_max_ms: 50,
    update_max_num: 100,
    update_max_ms: 1000,
};

/// Owns an `MDQuery` and stops and releases it when dropped.
struct MdQuery(NonNull<c_void>);

impl Drop for MdQuery {
    fn drop(&mut self) {
        // SAFETY: the query was created by MDQueryCreate and is released once.
        unsafe {
            MDQueryStop(self.0.as_ptr());
            CFRelease(self.0.as_ptr());
        }
    }
}

pub struct Spotlight {
    home: PathBuf,
}

impl Spotlight {
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }

    /// The home folder's visible folders except Library, plus iCloud Drive.
    fn scopes(&self) -> Vec<PathBuf> {
        let mut scopes: Vec<PathBuf> = fs::read_dir(&self.home)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                !name.starts_with('.') && !SKIPPED_HOME_FOLDERS.contains(&name.as_ref())
            })
            .map(|entry| entry.path())
            .collect();
        let icloud = ICLOUD_DRIVE
            .iter()
            .fold(self.home.clone(), |path, part| path.join(part));
        if icloud.is_dir() {
            scopes.push(icloud);
        }
        scopes
    }
}

impl FileSource for Spotlight {
    fn find(&self, query: &Query, limit: usize) -> Vec<PathBuf> {
        let Some(expression) = name_query(&query.text) else {
            return Vec::new();
        };
        let scopes = self.scopes();
        if scopes.is_empty() {
            return Vec::new();
        }
        let deadline = Instant::now() + QUERY_DEADLINE;
        let paths = run(&expression, &scopes, limit, deadline, || {
            query.cancel.is_cancelled()
        });
        paths
            .into_iter()
            .filter(|path| !is_noise(path.strip_prefix(&self.home).unwrap_or(path)))
            .collect()
    }

    fn time_budget(&self) -> Duration {
        TIME_BUDGET
    }

    fn late_budget(&self) -> Option<Duration> {
        Some(LATE_BUDGET)
    }
}

/// `kMDItemFSName == "*text*"c` with `text` escaped, or `None` for text
/// that has nothing to search for.
pub fn name_query(text: &str) -> Option<String> {
    let mut escaped = String::new();
    for character in text.chars().take(MAX_QUERY_TEXT_CHARS) {
        match character {
            '\\' | '"' | '*' | '?' => {
                escaped.push('\\');
                escaped.push(character);
            }
            control if control.is_control() => {}
            other => escaped.push(other),
        }
    }
    if escaped.trim().is_empty() {
        return None;
    }
    Some(format!("kMDItemFSName == \"*{escaped}*\"c"))
}

/// Runs `expression` over `scopes` until it has `limit` results, gathering
/// completes, `deadline` passes or `cancelled` says so.
fn run(
    expression: &str,
    scopes: &[PathBuf],
    limit: usize,
    deadline: Instant,
    cancelled: impl Fn() -> bool,
) -> Vec<PathBuf> {
    let expression = CFString::from_str(expression);
    let scope_strings: Vec<CFRetained<CFString>> = scopes
        .iter()
        .filter_map(|scope| scope.to_str().map(CFString::from_str))
        .collect();
    let scope_refs: Vec<&CFString> = scope_strings.iter().map(|scope| &**scope).collect();
    let scope_array = CFArray::from_objects(&scope_refs);
    // SAFETY: the arguments are valid CF objects or null where optional.
    let raw = unsafe {
        MDQueryCreate(
            std::ptr::null(),
            &*expression,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    let Some(query) = NonNull::new(raw).map(MdQuery) else {
        log::warn!("Spotlight rejected a file search.");
        return Vec::new();
    };
    let handle = query.0.as_ptr();
    // SAFETY: `handle` is a live query; the array outlives the call.
    let started = unsafe {
        MDQuerySetSearchScope(
            handle,
            (&*scope_array as *const CFArray<CFString>).cast(),
            0,
        );
        MDQuerySetMaxCount(handle, isize::try_from(limit).unwrap_or(isize::MAX));
        MDQuerySetBatchingParameters(handle, BATCHING);
        MDQueryExecute(handle, MD_QUERY_ASYNCHRONOUS) != 0
    };
    if !started {
        log::warn!("Spotlight could not start a file search.");
        return Vec::new();
    }
    // Progress arrives through this thread's run loop.
    loop {
        // SAFETY: plain query state reads and a run-loop turn on this thread.
        let complete = unsafe { MDQueryIsGatheringComplete(handle) != 0 };
        if complete || cancelled() || Instant::now() >= deadline {
            break;
        }
        let outcome =
            unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, RUN_LOOP_SLICE_SECONDS, 1) };
        if outcome == RUN_LOOP_FINISHED {
            thread::sleep(Duration::from_secs_f64(RUN_LOOP_SLICE_SECONDS));
        }
    }
    if cancelled() {
        return Vec::new();
    }
    // SAFETY: results are read from the stopped query it still owns.
    unsafe {
        MDQueryStop(handle);
        MDQueryDisableUpdates(handle);
        let count = MDQueryGetResultCount(handle).max(0);
        (0..count.min(isize::try_from(limit).unwrap_or(isize::MAX)))
            .filter_map(|index| item_path(MDQueryGetResultAtIndex(handle, index)))
            .collect()
    }
}

/// `kMDItemPath` of a result item.
///
/// # Safety
/// `item` must be an `MDItemRef` owned by a live query, or null.
unsafe fn item_path(item: CFTypeRef) -> Option<PathBuf> {
    string_attribute(item, kMDItemPath)
        .map(PathBuf::from)
        .filter(|path| Path::is_absolute(path))
}

/// A string attribute of an item, or `None` if it has none.
///
/// # Safety
/// `item` must be a live `MDItemRef`, or null; `name` a valid attribute key.
unsafe fn string_attribute(item: CFTypeRef, name: *const CFString) -> Option<String> {
    if item.is_null() {
        return None;
    }
    let value = MDItemCopyAttribute(item, name);
    if value.is_null() {
        return None;
    }
    let text = (CFGetTypeID(value) == CFStringGetTypeID())
        .then(|| (*value.cast::<CFString>()).to_string());
    CFRelease(value);
    text
}

/// The name Spotlight shows for `path`, localized for the user (계산기 for
/// Calculator.app), or `None` if the item is not indexed.
pub fn display_name(path: &Path) -> Option<String> {
    let path = CFString::from_str(path.to_str()?);
    // SAFETY: MDItemCreate returns a retained item or null; it is released
    // after the attribute is copied.
    unsafe {
        let item = MDItemCreate(std::ptr::null(), &*path);
        let name = string_attribute(item, kMDItemDisplayName);
        if !item.is_null() {
            CFRelease(item);
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::Locale;

    #[test]
    fn escapes_the_query_language() {
        assert_eq!(
            name_query("report").as_deref(),
            Some("kMDItemFSName == \"*report*\"c")
        );
        assert_eq!(
            name_query(r#"a"b\c*d?"#).as_deref(),
            Some(r#"kMDItemFSName == "*a\"b\\c\*d\?*"c"#)
        );
        assert_eq!(
            name_query("a\nb\u{0}").as_deref(),
            Some("kMDItemFSName == \"*ab*\"c")
        );
        assert_eq!(name_query("  "), None);
        assert_eq!(name_query("\n"), None);
    }

    #[test]
    fn scopes_skip_library_and_hidden_folders() {
        let home = tempfile::tempdir().unwrap();
        for folder in ["Documents", "Library", ".config", "Projects"] {
            fs::create_dir(home.path().join(folder)).unwrap();
        }
        fs::write(home.path().join("file.txt"), b"").unwrap();
        let mut scopes = Spotlight::new(home.path().to_path_buf()).scopes();
        scopes.sort();
        assert_eq!(
            scopes,
            [home.path().join("Documents"), home.path().join("Projects")]
        );
    }

    fn home() -> PathBuf {
        PathBuf::from(std::env::var_os("HOME").expect("HOME"))
    }

    /// Queries the real Spotlight index. Run with
    /// `cargo test -- --ignored spotlight`.
    #[test]
    #[ignore = "queries this Mac's Spotlight index"]
    fn spotlight_finds_files_within_the_deadline() {
        let source = Spotlight::new(home());
        for text in ["readme", "계산", "package", "ab", "a\"b*"] {
            let started = Instant::now();
            let found = source.find(&Query::new(text, Locale::Ko), 400);
            let took = started.elapsed();
            eprintln!("{text:?}: {} paths in {took:?}", found.len());
            for path in found.iter().take(3) {
                eprintln!("  {}", path.display());
            }
            assert!(took < LATE_BUDGET, "{text:?} took {took:?}");
            assert!(found.iter().all(|path| path.is_absolute()));
        }
        let common = source.find(&Query::new("readme", Locale::En), 400);
        assert!(!common.is_empty(), "a common name returns some files");
    }

    #[test]
    #[ignore = "queries this Mac's Spotlight index"]
    fn spotlight_matches_decomposed_korean_names() {
        let directory = tempfile::Builder::new()
            .prefix("ratelpaw-spotlight-")
            .tempdir_in(home().join("Documents"))
            .unwrap();
        let decomposed: String =
            unicode_normalization::UnicodeNormalization::nfd("ratelpaw계산서테스트.txt").collect();
        fs::write(directory.path().join(&decomposed), b"test").unwrap();
        // Give Spotlight a moment to index the new file.
        let source = Spotlight::new(home());
        let query = Query::new("ratelpaw계산서", Locale::Ko);
        let mut found = Vec::new();
        // Spotlight can take ten seconds or more to index a new file.
        for _ in 0..160 {
            found = source.find(&query, 50);
            if !found.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
        eprintln!("found {found:?}");
        assert!(!found.is_empty(), "Spotlight found the NFD-named file");
    }

    #[test]
    #[ignore = "queries this Mac's Spotlight index"]
    fn spotlight_names_apps_in_the_users_language() {
        let name = display_name(Path::new("/System/Applications/Calculator.app"));
        eprintln!("Calculator is shown as {name:?}");
        assert!(name.is_some());
    }

    #[test]
    #[ignore = "queries this Mac's Spotlight index"]
    fn spotlight_stops_when_cancelled() {
        let scopes = Spotlight::new(home()).scopes();
        let started = Instant::now();
        let found = run(
            &name_query("a").unwrap(),
            &scopes,
            10_000,
            Instant::now() + Duration::from_secs(5),
            || started.elapsed() > Duration::from_millis(50),
        );
        assert!(found.is_empty());
        assert!(started.elapsed() < Duration::from_millis(300));
    }
}
