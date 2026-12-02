//! Clipboard history: watches the system clipboard, records what the rules
//! allow (`rules`), keeps it in SQLite (`store`) and serves it to the panel.
//!
//! The watcher polls the clipboard's change counter (`NSPasteboard
//! changeCount` on macOS, `GetClipboardSequenceNumber` on Windows) every
//! `POLL_INTERVAL` on its own thread and only reads the clipboard when it
//! changed. Reading and writing the clipboard both hold `watch`, so the
//! watcher never sees ratelpaw's own write half done, and a write is
//! recognized by the change count it produced: it only moves the existing
//! item to the top and is never recorded again.
//!
//! Locks are taken in the order `watch` → `store`, never the other way.

pub mod commands;
mod image;
pub mod model;
mod platform;
pub mod rules;
pub mod scheme;
pub mod store;

use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant, SystemTime},
};

use serde::Serialize;

use self::{
    model::{Captured, ClipContent, NewContent, Snapshot, SourceApp},
    rules::{Accepted, Skip},
    store::{ClipKind, ClipRow, Retention, Store},
};
use crate::{
    launcher::issued::IssuedIds,
    settings::{ClipboardSettings, MAX_DAYS_RANGE, MAX_ITEMS_RANGE},
};

/// How often the clipboard's change counter is checked.
pub const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// How often retention is enforced while nothing is copied, so items
/// expire by age even when the app runs for days.
const PRUNE_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// A newly recorded item is deleted again when the clipboard is emptied
/// within this long and nothing else was copied in between: password
/// managers (also their browser extensions and command-line tools, which
/// this app cannot tell apart from other apps) clear the clipboard about
/// 90 s after copying a password. The margin covers the polling interval.
pub const AUTO_CLEAR_WINDOW: Duration = Duration::from_secs(120);
/// Most items returned by one `clipboard_list`.
pub const MAX_LIST_ITEMS: u32 = 200;
/// Longest clipboard id accepted over IPC (an `i64` in decimal).
const MAX_ID_CHARS: usize = 19;

/// The system clipboard and the frontmost app, replaceable in tests.
pub trait ClipboardSystem: Send + Sync {
    /// Grows whenever any app changes the clipboard.
    fn change_count(&self) -> i64;
    fn read(&self) -> Snapshot;
    /// Replaces the clipboard's content; returns the change count after.
    fn write(&self, content: &ClipContent) -> io::Result<i64>;
    fn frontmost_app(&self) -> Option<SourceApp>;
}

/// The clipboard of this platform.
pub fn system() -> Arc<dyn ClipboardSystem> {
    platform::system()
}

#[derive(Debug, Eq, PartialEq)]
pub enum HistoryError {
    /// Not a clipboard id.
    Malformed(&'static str),
    /// Not listed by a recent `clipboard_list`, or deleted since.
    Unknown,
    /// The history database could not be opened at launch.
    Unavailable,
    /// The database failed; the detail was logged.
    Storage,
    /// The clipboard could not be written; the detail was logged.
    Write,
}

/// One row of `clipboard_list` (`ClipboardItem` in `CONTRACT.md`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub kind: &'static str,
    /// The start of a text item (`store::PREVIEW_CHARS` characters).
    pub text: Option<String>,
    /// Characters in a text item.
    pub text_length: Option<u64>,
    pub image: Option<ClipboardImage>,
    pub source_app: Option<String>,
    /// When it was last copied, in ms since the Unix epoch.
    pub copied_at: i64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ClipboardImage {
    /// Thumbnail URL (`scheme::url`).
    pub url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
struct Watch {
    /// The change count the watcher last handled; `None` before the first
    /// check, which only notes it (what was copied before launch is not
    /// recorded).
    last_seen: Option<i64>,
    /// The change count of ratelpaw's latest write.
    own_change: Option<i64>,
    /// The app in front at the previous check.
    previous_front: Option<SourceApp>,
    last_prune: Option<Instant>,
    /// The item the latest change added (not merged), while a clipboard
    /// cleared right after it would delete it again (`AUTO_CLEAR_WINDOW`).
    recent: Option<(i64, Instant)>,
    /// The change count at which the clipboard read as empty while `recent`
    /// was set: confirmed by reading again at the next check before
    /// anything is deleted, since macOS clears the pasteboard and then
    /// fills it under one change count.
    confirming: Option<i64>,
}

/// What a clipboard change asks of the history, worked on after the
/// watch lock is released.
enum Change {
    Record {
        accepted: Accepted,
        source: Option<SourceApp>,
        settings: ClipboardSettings,
        /// `ClipboardHistory::clears` when the clipboard was read.
        clears: u64,
    },
    /// The clipboard was emptied; the item recorded just before, if any.
    Cleared(Option<(i64, Instant)>),
}

/// A clipboard a password manager emptied after its timeout: nothing on
/// it at all, or text that is "" or only NUL characters (some browser
/// extensions clear that way). Whitespace is something the user copied (a
/// blank line, a tab, an empty cell); unsupported content and a clipboard
/// that could not be read are unknown. Neither counts as cleared.
fn is_cleared(snapshot: &Snapshot) -> bool {
    if snapshot.flags.sensitive || snapshot.flags.files {
        return false;
    }
    match &snapshot.content {
        Captured::Empty => true,
        Captured::Text(text) => text.chars().all(|character| character == '\0'),
        Captured::Nothing | Captured::Image(_) | Captured::TooLarge { .. } => false,
    }
}

pub struct ClipboardHistory {
    store: Option<Mutex<Store>>,
    system: Arc<dyn ClipboardSystem>,
    settings: Mutex<ClipboardSettings>,
    watch: Mutex<Watch>,
    issued: Mutex<IssuedIds>,
    /// False while the settings are defaults standing in for a settings
    /// file that could not be read: the user's own (perhaps longer)
    /// retention is unknown, so only the largest allowed one applies
    /// (`FALLBACK_RETENTION`).
    retention_trusted: AtomicBool,
    /// Counts `clear` calls, so a change read before Clear All is never
    /// stored after it.
    clears: AtomicU64,
}

/// The retention while the settings file could not be used: the largest
/// values settings accept.
pub const FALLBACK_RETENTION: Retention = Retention {
    max_items: *MAX_ITEMS_RANGE.end(),
    max_days: *MAX_DAYS_RANGE.end(),
};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

fn retention(settings: &ClipboardSettings) -> Retention {
    Retention {
        max_items: settings.max_items,
        max_days: settings.max_days,
    }
}

fn storage_error(context: &str, error: impl std::fmt::Display) -> HistoryError {
    log::error!("{context}: {error}");
    HistoryError::Storage
}

/// A clipboard id as the panel sends it: a positive decimal number.
pub fn parse_id(id: &str) -> Result<i64, HistoryError> {
    let well_formed = !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id.bytes().all(|byte| byte.is_ascii_digit())
        && !id.starts_with('0');
    let malformed = HistoryError::Malformed("A clipboard id must be a positive number.");
    if !well_formed {
        return Err(malformed);
    }
    id.parse::<i64>().map_err(|_| malformed)
}

impl ClipboardHistory {
    /// `store` is `None` when the database could not be opened; the panel
    /// then reports the history as unavailable and nothing is recorded.
    /// `retention_trusted` is false when `settings` are defaults standing in
    /// for an unreadable settings file; until settings are applied
    /// (`apply_settings`), only `FALLBACK_RETENTION` is enforced.
    pub fn new(
        store: Option<Store>,
        system: Arc<dyn ClipboardSystem>,
        settings: ClipboardSettings,
        retention_trusted: bool,
    ) -> Self {
        if !retention_trusted {
            log::warn!(
                "Clipboard items are kept up to the largest retention until settings are saved."
            );
        }
        let history = Self {
            store: store.map(Mutex::new),
            system,
            settings: Mutex::new(settings),
            watch: Mutex::new(Watch::default()),
            issued: Mutex::new(IssuedIds::default()),
            retention_trusted: AtomicBool::new(retention_trusted),
            clears: AtomicU64::new(0),
        };
        // Enforced at launch too, so a long pause still expires old items.
        history.prune(now_ms());
        history
    }

    /// Starts the watcher thread.
    pub fn watch(self: &Arc<Self>) {
        let history = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("ratelpaw-clipboard".into())
            .spawn(move || loop {
                history.tick(now_ms());
                std::thread::sleep(POLL_INTERVAL);
            });
        if let Err(error) = spawned {
            log::error!("The clipboard could not be watched: {error}");
        }
    }

    pub fn settings(&self) -> ClipboardSettings {
        lock(&self.settings).clone()
    }

    pub fn recording(&self) -> bool {
        lock(&self.settings).enabled
    }

    /// Settings the user saved apply at once, including a shorter
    /// retention.
    pub fn apply_settings(&self, settings: &ClipboardSettings) {
        *lock(&self.settings) = settings.clone();
        self.retention_trusted.store(true, Ordering::Release);
        self.prune(now_ms());
    }

    /// Pauses or resumes recording, changing nothing else.
    pub fn set_recording(&self, enabled: bool) {
        lock(&self.settings).enabled = enabled;
    }

    /// The retention to enforce for `settings`.
    fn retention_for(&self, settings: &ClipboardSettings) -> Retention {
        if self.retention_trusted.load(Ordering::Acquire) {
            retention(settings)
        } else {
            FALLBACK_RETENTION
        }
    }

    fn prune(&self, now: i64) {
        let Some(store) = &self.store else { return };
        let retention = self.retention_for(&self.settings());
        match lock(store).prune(retention, now) {
            Ok(0) => {}
            Ok(removed) => log::info!("Removed {removed} expired clipboard items."),
            Err(error) => log::error!("Old clipboard items could not be removed: {error}"),
        }
    }

    /// One check of the clipboard; the watcher calls it every
    /// `POLL_INTERVAL`.
    pub fn tick(&self, now: i64) {
        if let Some(change) = self.check(now) {
            self.apply(change, now);
        }
    }

    fn apply(&self, change: Change, now: i64) {
        match change {
            Change::Record {
                accepted,
                source,
                settings,
                clears,
            } => self.record(accepted, source.as_ref(), now, &settings, clears),
            Change::Cleared(Some((id, recorded))) => self.forget_cleared(id, recorded),
            Change::Cleared(None) => {}
        }
    }

    /// The part of a check that reads the clipboard, under the watch lock
    /// (so it never sees ratelpaw's own write half done). Converting and
    /// storing happen after the lock is released.
    fn check(&self, now: i64) -> Option<Change> {
        let mut watch = lock(&self.watch);
        let count = self.system.change_count();
        let front = self.system.frontmost_app();
        let previous_front = std::mem::replace(&mut watch.previous_front, front.clone());
        let due = watch
            .last_prune
            .is_none_or(|last| last.elapsed() >= PRUNE_INTERVAL);
        if due {
            watch.last_prune = Some(Instant::now());
            self.prune(now);
        }
        let seen_before = watch.last_seen;
        let rereading = watch.confirming.take() == Some(count) && seen_before == Some(count);
        if !rereading && (seen_before.is_none() || seen_before == Some(count)) {
            watch.last_seen = Some(count);
            return None;
        }
        watch.last_seen = Some(count);
        let settings = self.settings();
        // Paused, or ratelpaw's own write: the change is noted above, so it
        // is never recorded later.
        if watch.own_change == Some(count) || !settings.enabled || self.store.is_none() {
            watch.recent = None;
            return None;
        }
        let clears = self.clears.load(Ordering::Acquire);
        let snapshot = self.system.read();
        if self.system.change_count() != count {
            // Another copy landed while reading: the reading may mix both.
            // Read again at the next check.
            watch.last_seen = seen_before;
            return None;
        }
        let empty = snapshot.content == Captured::Empty && snapshot.flags == Default::default();
        if empty && !rereading && watch.recent.is_some() {
            // Maybe another app's write caught half done: confirm first.
            watch.confirming = Some(count);
            return None;
        }
        // Any change ends the auto-clear window; only a clear deletes.
        let recent = watch.recent.take();
        if is_cleared(&snapshot) {
            return Some(Change::Cleared(recent));
        }
        let sources = [front.as_ref(), previous_front.as_ref()];
        match rules::decide(snapshot, &sources, &settings.excluded_apps) {
            Ok(accepted) => Some(Change::Record {
                accepted,
                source: front,
                settings,
                clears,
            }),
            Err(skip) => {
                log::info!("A clipboard change was not recorded: {skip}.");
                None
            }
        }
    }

    fn record(
        &self,
        accepted: Accepted,
        source: Option<&SourceApp>,
        now: i64,
        settings: &ClipboardSettings,
        clears: u64,
    ) {
        let Some(store) = &self.store else { return };
        // Cleared since the read: the copy belongs to what was cleared.
        // Checked while holding the store lock, which `clear` holds while
        // counting, so no clear can slip in before the write.
        let cleared_since = || self.clears.load(Ordering::Acquire) != clears;
        // Hashed before decoding, so a copied-again image is only moved up.
        let hash = match &accepted {
            Accepted::Text(text) => store::hash_text(text),
            Accepted::Image(raw) => store::hash_image(raw.bytes()),
        };
        let mut guard = lock(store);
        if cleared_since() {
            return;
        }
        let merged = guard.merge(&hash, source, now);
        drop(guard);
        match merged {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(error) => {
                log::error!("A clipboard item could not be stored: {error}");
                return;
            }
        }
        let content = match accepted {
            Accepted::Text(text) => NewContent::Text(text),
            Accepted::Image(raw) => match image::prepare(raw) {
                Ok(prepared) => NewContent::Image(prepared),
                Err(image::ImageError::TooLarge { bytes }) => {
                    log::info!(
                        "A clipboard change was not recorded: {}.",
                        Skip::TooLarge { bytes }
                    );
                    return;
                }
                Err(image::ImageError::Unreadable(detail)) => {
                    log::info!(
                        "A clipboard change was not recorded: {} ({detail}).",
                        Skip::UnreadableImage
                    );
                    return;
                }
            },
        };
        let retention = self.retention_for(settings);
        let mut guard = lock(store);
        if cleared_since() {
            return;
        }
        let added = guard.add_hashed(&content, &hash, source, now, Some(retention));
        drop(guard);
        match added {
            Ok(added) if !added.merged => {
                lock(&self.watch).recent = Some((added.id, Instant::now()));
            }
            Ok(_) => {}
            Err(error) => log::error!("A clipboard item could not be stored: {error}"),
        }
    }

    /// The clipboard was emptied soon after `id` was recorded: a password
    /// manager clearing what it copied. The item goes too.
    fn forget_cleared(&self, id: i64, recorded: Instant) {
        if recorded.elapsed() > AUTO_CLEAR_WINDOW {
            return;
        }
        let Some(store) = &self.store else { return };
        match lock(store).delete(id) {
            Ok(true) => {
                log::info!("Removed the item copied just before the clipboard was cleared.")
            }
            Ok(false) => {}
            Err(error) => log::error!("A cleared clipboard item could not be removed: {error}"),
        }
    }

    fn store(&self) -> Result<MutexGuard<'_, Store>, HistoryError> {
        self.store
            .as_ref()
            .map(lock)
            .ok_or(HistoryError::Unavailable)
    }

    /// Items whose text or source app contains `query`, newest first. Their
    /// ids are the only ones the other calls accept.
    pub fn list(&self, query: &str) -> Result<Vec<ClipboardItem>, HistoryError> {
        let normalized = crate::launcher::matcher::normalize(query);
        let rows = self
            .store()?
            .list(&normalized, MAX_LIST_ITEMS)
            .map_err(|error| storage_error("The clipboard history could not be read", error))?;
        let items: Vec<ClipboardItem> = rows.into_iter().map(item).collect();
        let mut issued = lock(&self.issued);
        for item in &items {
            issued.issue(&item.id);
        }
        Ok(items)
    }

    /// The row id of an id a recent list returned.
    fn issued_id(&self, id: &str) -> Result<i64, HistoryError> {
        let row = parse_id(id)?;
        if lock(&self.issued).contains(id) {
            Ok(row)
        } else {
            Err(HistoryError::Unknown)
        }
    }

    /// Puts an item back on the clipboard and moves it to the top. The
    /// watcher recognizes the write and does not record it again.
    pub fn copy(&self, id: &str) -> Result<(), HistoryError> {
        let row = self.issued_id(id)?;
        let content = self
            .store()?
            .content(row)
            .map_err(|error| storage_error("A clipboard item could not be read", error))?
            .ok_or(HistoryError::Unknown)?;
        {
            let mut watch = lock(&self.watch);
            let count = self.system.write(&content).map_err(|error| {
                log::error!("The clipboard could not be written: {error}");
                HistoryError::Write
            })?;
            watch.own_change = Some(count);
        }
        self.store()?
            .promote(row, now_ms())
            .map_err(|error| storage_error("A clipboard item could not be moved up", error))?;
        Ok(())
    }

    /// Puts new text on the clipboard (a calculation's result). Unlike
    /// `copy`, the watcher records it like any other copy, so it shows up
    /// in the history (unless recording is paused).
    pub fn write_text(&self, text: &str) -> Result<(), HistoryError> {
        self.system
            .write(&ClipContent::Text(text.to_owned()))
            .map(|_| ())
            .map_err(|error| {
                log::error!("The clipboard could not be written: {error}");
                HistoryError::Write
            })
    }

    pub fn delete(&self, id: &str) -> Result<(), HistoryError> {
        let row = self.issued_id(id)?;
        let removed = self
            .store()?
            .delete(row)
            .map_err(|error| storage_error("A clipboard item could not be deleted", error))?;
        if removed {
            Ok(())
        } else {
            Err(HistoryError::Unknown)
        }
    }

    pub fn clear(&self) -> Result<(), HistoryError> {
        // Before the store lock: the watcher takes the watch lock first.
        lock(&self.watch).recent = None;
        let mut store = self.store()?;
        // Counted under the store lock: a change read before this is not
        // stored after it (see `record`).
        self.clears.fetch_add(1, Ordering::AcqRel);
        store
            .clear()
            .map_err(|error| storage_error("The clipboard history could not be cleared", error))
    }

    /// The thumbnail of an image item a recent list returned.
    pub fn thumbnail(&self, id: &str) -> Option<Vec<u8>> {
        let row = self.issued_id(id).ok()?;
        match self.store().ok()?.thumbnail(row) {
            Ok(thumbnail) => thumbnail,
            Err(error) => {
                log::error!("A clipboard thumbnail could not be read: {error}");
                None
            }
        }
    }
}

fn item(row: ClipRow) -> ClipboardItem {
    let id = row.id.to_string();
    let image = match (row.kind, row.width, row.height) {
        (ClipKind::Image, Some(width), Some(height)) => Some(ClipboardImage {
            url: scheme::url(&id),
            width,
            height,
        }),
        _ => None,
    };
    ClipboardItem {
        kind: match row.kind {
            ClipKind::Text => "text",
            ClipKind::Image => "image",
        },
        id,
        text: row.preview,
        text_length: row.text_length,
        image,
        source_app: row.source_name,
        copied_at: row.copied_at,
    }
}

#[cfg(test)]
pub mod testing {
    //! A clipboard in memory, for tests of the history and the commands.

    use super::*;
    use crate::clipboard::model::{Captured, Flags};

    #[derive(Default)]
    pub struct FakeSystem {
        pub count: Mutex<i64>,
        pub snapshot: Mutex<Option<Snapshot>>,
        pub front: Mutex<Option<SourceApp>>,
        pub written: Mutex<Vec<ClipContent>>,
        pub fail_write: Mutex<bool>,
        pub reads: Mutex<usize>,
        /// The next read sees another app copy while it reads.
        pub copy_during_read: Mutex<Option<Snapshot>>,
    }

    impl FakeSystem {
        /// Another app copies `text`.
        pub fn copy_text(&self, text: &str) {
            self.copy(Snapshot {
                flags: Flags::default(),
                content: Captured::Text(text.into()),
            });
        }

        pub fn copy(&self, snapshot: Snapshot) {
            *lock(&self.count) += 1;
            *lock(&self.snapshot) = Some(snapshot);
        }

        pub fn set_front(&self, id: &str) {
            *lock(&self.front) = Some(SourceApp {
                id: id.into(),
                name: id.rsplit('.').next().unwrap_or(id).into(),
            });
        }
    }

    impl ClipboardSystem for FakeSystem {
        fn change_count(&self) -> i64 {
            *lock(&self.count)
        }

        fn read(&self) -> Snapshot {
            *lock(&self.reads) += 1;
            let read = lock(&self.snapshot)
                .clone()
                .unwrap_or(Snapshot::flagged(Flags::default()));
            if let Some(next) = lock(&self.copy_during_read).take() {
                self.copy(next);
            }
            read
        }

        fn write(&self, content: &ClipContent) -> io::Result<i64> {
            if *lock(&self.fail_write) {
                return Err(io::Error::other("pasteboard refused"));
            }
            lock(&self.written).push(content.clone());
            let snapshot = match content {
                ClipContent::Text(text) => Captured::Text(text.clone()),
                ClipContent::Image(png) => Captured::Image(model::RawImage::Png(png.clone())),
            };
            *lock(&self.snapshot) = Some(Snapshot {
                flags: Flags::default(),
                content: snapshot,
            });
            let mut count = lock(&self.count);
            *count += 1;
            Ok(*count)
        }

        fn frontmost_app(&self) -> Option<SourceApp> {
            lock(&self.front).clone()
        }
    }

    pub fn history(settings: ClipboardSettings) -> (Arc<FakeSystem>, ClipboardHistory) {
        history_trusting(settings, true)
    }

    /// `retention_trusted` false: the settings stand in for an unreadable
    /// settings file.
    pub fn history_trusting(
        settings: ClipboardSettings,
        retention_trusted: bool,
    ) -> (Arc<FakeSystem>, ClipboardHistory) {
        let system = Arc::new(FakeSystem::default());
        let history = ClipboardHistory::new(
            Some(Store::in_memory()),
            Arc::clone(&system) as Arc<dyn ClipboardSystem>,
            settings,
            retention_trusted,
        );
        // The first check only notes the launch-time content.
        history.tick(1);
        (system, history)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        model::{Captured, Flags, RawImage},
        testing::{history, history_trusting, FakeSystem},
        *,
    };

    fn texts(history: &ClipboardHistory) -> Vec<String> {
        history
            .list("")
            .unwrap()
            .into_iter()
            .map(|item| item.text.unwrap_or_else(|| "<image>".into()))
            .collect()
    }

    #[test]
    fn what_was_copied_before_launch_is_not_recorded() {
        let system = Arc::new(FakeSystem::default());
        system.copy_text("from before");
        let history = ClipboardHistory::new(
            Some(Store::in_memory()),
            Arc::clone(&system) as Arc<dyn ClipboardSystem>,
            ClipboardSettings::default(),
            true,
        );
        history.tick(1);
        assert!(texts(&history).is_empty());
        assert_eq!(*lock(&system.reads), 0);
    }

    #[test]
    fn records_new_copies_once_and_reads_only_on_change() {
        let (system, history) = history(ClipboardSettings::default());
        system.set_front("com.apple.Notes");
        system.copy_text("first");
        history.tick(2);
        history.tick(3);
        history.tick(4);
        assert_eq!(*lock(&system.reads), 1);
        system.copy_text("second");
        history.tick(5);
        assert_eq!(texts(&history), ["second", "first"]);
        assert_eq!(
            history.list("").unwrap()[0].source_app.as_deref(),
            Some("Notes")
        );
    }

    #[test]
    fn duplicates_move_to_the_top() {
        let (system, history) = history(ClipboardSettings::default());
        for (index, text) in ["a", "b", "a"].into_iter().enumerate() {
            system.copy_text(text);
            history.tick(10 + index as i64);
        }
        assert_eq!(texts(&history), ["a", "b"]);
    }

    #[test]
    fn excluded_apps_and_private_markers_are_skipped() {
        let (system, history) = history(ClipboardSettings::default());
        system.set_front(if cfg!(target_os = "macos") {
            "com.1password.1password"
        } else {
            "1Password.exe"
        });
        system.copy_text("password");
        history.tick(2);
        // Switched to another app right after copying: still skipped.
        system.copy_text("password 2");
        system.set_front("com.apple.Safari");
        history.tick(3);
        system.copy(Snapshot {
            flags: Flags {
                sensitive: true,
                files: false,
            },
            content: Captured::Text("one-time code".into()),
        });
        history.tick(4);
        assert!(texts(&history).is_empty());
        // Removing the app from the list records its copies again.
        history.apply_settings(&ClipboardSettings {
            excluded_apps: Vec::new(),
            ..ClipboardSettings::default()
        });
        system.copy_text("allowed now");
        history.tick(5);
        assert_eq!(texts(&history), ["allowed now"]);
    }

    #[test]
    fn paused_recording_skips_copies_for_good() {
        let paused = ClipboardSettings {
            enabled: false,
            ..ClipboardSettings::default()
        };
        let (system, history) = history(paused);
        system.copy_text("while paused");
        history.tick(2);
        history.apply_settings(&ClipboardSettings::default());
        history.tick(3);
        assert!(texts(&history).is_empty(), "not recorded after resuming");
        system.copy_text("after");
        history.tick(4);
        assert_eq!(texts(&history), ["after"]);
    }

    #[test]
    fn oversized_and_broken_content_is_skipped() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text(&"x".repeat(rules::MAX_TEXT_BYTES + 1));
        history.tick(2);
        system.copy(Snapshot {
            flags: Flags::default(),
            content: Captured::Image(RawImage::Png(b"broken".to_vec())),
        });
        history.tick(3);
        assert!(texts(&history).is_empty());
        system.copy(Snapshot {
            flags: Flags::default(),
            content: Captured::Image(RawImage::Png(image::sample_png(8, 6, 1))),
        });
        history.tick(4);
        let items = history.list("").unwrap();
        assert_eq!(items.len(), 1);
        let picture = items[0].image.as_ref().expect("an image");
        assert_eq!((picture.width, picture.height), (8, 6));
        assert!(picture.url.ends_with(&format!("/{}", items[0].id)));
    }

    #[test]
    fn copying_an_item_back_promotes_it_without_a_new_row() {
        let (system, history) = history(ClipboardSettings::default());
        for (index, text) in ["older", "newer"].into_iter().enumerate() {
            system.copy_text(text);
            history.tick(10 + index as i64);
        }
        let older = history.list("older").unwrap()[0].id.clone();
        history.copy(&older).unwrap();
        assert_eq!(*lock(&system.written), [ClipContent::Text("older".into())]);
        // The watcher sees its own write: no new row, no second read.
        let reads = *lock(&system.reads);
        history.tick(20);
        assert_eq!(*lock(&system.reads), reads);
        assert_eq!(texts(&history), ["older", "newer"]);
        assert_eq!(history.list("").unwrap().len(), 2);
    }

    #[test]
    fn written_text_is_recorded_like_any_copy() {
        let (system, history) = history(ClipboardSettings::default());
        history.write_text("521570").unwrap();
        assert_eq!(*lock(&system.written), [ClipContent::Text("521570".into())]);
        history.tick(2);
        assert_eq!(texts(&history), ["521570"]);
        *lock(&system.fail_write) = true;
        assert_eq!(history.write_text("1"), Err(HistoryError::Write));
    }

    #[test]
    fn only_listed_ids_are_accepted() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("secret");
        history.tick(2);
        // Exists, but no list returned it yet.
        assert_eq!(history.copy("1"), Err(HistoryError::Unknown));
        assert_eq!(history.delete("1"), Err(HistoryError::Unknown));
        assert_eq!(history.thumbnail("1"), None);
        let id = history.list("").unwrap()[0].id.clone();
        assert_eq!(id, "1");
        assert_eq!(history.copy(&id), Ok(()));
        for malformed in [
            "",
            "0",
            "01",
            "-1",
            "1a",
            "abc",
            "../1",
            "99999999999999999999",
        ] {
            assert!(
                matches!(history.copy(malformed), Err(HistoryError::Malformed(_))),
                "{malformed}"
            );
        }
        // Listed once, then deleted: gone for good.
        history.delete(&id).unwrap();
        assert_eq!(history.delete(&id), Err(HistoryError::Unknown));
        assert_eq!(history.copy(&id), Err(HistoryError::Unknown));
    }

    #[test]
    fn a_failed_write_is_reported_and_changes_nothing() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("a");
        history.tick(2);
        system.copy_text("b");
        history.tick(3);
        let a = history.list("a").unwrap()[0].id.clone();
        *lock(&system.fail_write) = true;
        assert_eq!(history.copy(&a), Err(HistoryError::Write));
        assert_eq!(texts(&history), ["b", "a"]);
    }

    #[test]
    fn clear_removes_everything() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("a");
        history.tick(2);
        let id = history.list("").unwrap()[0].id.clone();
        history.clear().unwrap();
        assert!(texts(&history).is_empty());
        assert_eq!(history.copy(&id), Err(HistoryError::Unknown));
    }

    #[test]
    fn a_shorter_retention_applies_at_once() {
        let (system, history) = history(ClipboardSettings::default());
        for (index, text) in ["a", "b", "c"].into_iter().enumerate() {
            system.copy_text(text);
            history.tick(now_ms() + index as i64);
        }
        history.apply_settings(&ClipboardSettings {
            max_items: 1,
            ..ClipboardSettings::default()
        });
        assert_eq!(texts(&history), ["c"]);
    }

    #[test]
    fn only_the_largest_retention_applies_while_the_settings_file_could_not_be_used() {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let fallback = ClipboardSettings {
            max_items: 1,
            max_days: 1,
            ..ClipboardSettings::default()
        };
        let (system, history) = history_trusting(fallback.clone(), false);
        let start = now_ms();
        for (index, text) in ["a", "b", "c"].into_iter().enumerate() {
            system.copy_text(text);
            history.tick(start + index as i64);
        }
        // Past the fallback's one item and one day, within the hard cap.
        system.copy_text("d");
        history.tick(start + 300 * DAY);
        assert_eq!(texts(&history), ["d", "c", "b", "a"]);
        // Past 365 days: the hard cap still applies.
        system.copy_text("e");
        history.tick(start + 366 * DAY);
        assert_eq!(texts(&history), ["e", "d"]);
        // Pausing and resuming is not a save of the settings.
        history.set_recording(false);
        history.set_recording(true);
        system.copy_text("f");
        history.tick(start + 366 * DAY + 1);
        assert_eq!(texts(&history).len(), 3);
        // Settings the user saves apply, retention included.
        history.apply_settings(&fallback);
        assert_eq!(texts(&history), ["f"]);
    }

    #[test]
    fn set_recording_changes_only_recording() {
        let settings = ClipboardSettings {
            max_items: 7,
            ..ClipboardSettings::default()
        };
        let (_, history) = history(settings.clone());
        history.set_recording(false);
        assert_eq!(
            history.settings(),
            ClipboardSettings {
                enabled: false,
                ..settings
            }
        );
    }

    fn empty() -> Snapshot {
        Snapshot {
            flags: Flags::default(),
            content: Captured::Empty,
        }
    }

    fn unsupported() -> Snapshot {
        Snapshot::flagged(Flags::default())
    }

    #[test]
    fn a_copy_cleared_soon_after_is_removed() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("kept");
        history.tick(2);
        // A password manager empties the clipboard after its timeout.
        system.copy_text("hunter2");
        history.tick(3);
        assert_eq!(texts(&history), ["hunter2", "kept"]);
        system.copy(empty());
        history.tick(4);
        assert_eq!(texts(&history), ["hunter2", "kept"], "confirmed first");
        history.tick(5);
        assert_eq!(texts(&history), ["kept"]);
        // Some browser extensions clear with "" or NUL characters.
        for clearing in ["", "\0", "\0\0\0"] {
            system.copy_text("secret");
            history.tick(5);
            assert_eq!(texts(&history), ["secret", "kept"]);
            system.copy_text(clearing);
            history.tick(6);
            assert_eq!(texts(&history), ["kept"], "{clearing:?}");
        }
        // Clearing again removes nothing more.
        system.copy(empty());
        history.tick(7);
        assert_eq!(texts(&history), ["kept"]);
    }

    #[test]
    fn anything_but_a_real_clear_keeps_the_copy() {
        let broken_image = Snapshot {
            flags: Flags::default(),
            content: Captured::Image(RawImage::Png(b"broken".to_vec())),
        };
        let sensitive = Snapshot::flagged(Flags {
            sensitive: true,
            files: false,
        });
        let whitespace = |text: &str| Snapshot {
            flags: Flags::default(),
            content: Captured::Text(text.into()),
        };
        for (what, next) in [
            // Rich text only, a PDF selection, an app's own objects; or
            // the clipboard could not be read.
            ("unsupported or unreadable", unsupported()),
            ("an image that cannot be converted", broken_image),
            ("a blank line", whitespace("\n")),
            ("a tab", whitespace("\t")),
            ("spaces", whitespace("   ")),
            ("a concealed item", sensitive),
        ] {
            let (system, history) = history(ClipboardSettings::default());
            system.copy_text("A");
            history.tick(2);
            system.copy(next);
            history.tick(3);
            assert_eq!(texts(&history), ["A"], "{what}");
            // The window has ended: a clear now removes nothing.
            system.copy(empty());
            history.tick(4);
            assert_eq!(texts(&history), ["A"], "{what}, then cleared");
        }
    }

    #[test]
    fn an_empty_read_during_another_apps_write_deletes_nothing() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("A");
        history.tick(2);
        // macOS: the other app has cleared the pasteboard (one change)...
        system.copy(empty());
        history.tick(3);
        // ...and fills it before the next check, under the same count.
        *lock(&system.snapshot) = Some(Snapshot {
            flags: Flags::default(),
            content: Captured::Text("B".into()),
        });
        history.tick(4);
        assert_eq!(texts(&history), ["B", "A"]);
        // Nothing more happens at that count.
        history.tick(5);
        assert_eq!(texts(&history), ["B", "A"]);
    }

    #[test]
    fn a_clear_after_a_merge_removes_nothing() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("note");
        history.tick(2);
        system.copy_text("older");
        history.tick(3);
        // Copied again: an existing item is only moved up.
        system.copy_text("note");
        history.tick(4);
        system.copy(empty());
        history.tick(5);
        assert_eq!(texts(&history), ["note", "older"]);
    }

    #[test]
    fn a_change_read_before_clear_all_is_not_stored_after_it() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("old");
        history.tick(2);
        system.copy_text("read before clearing");
        let change = history.check(3).expect("a change to record");
        history.clear().unwrap();
        history.apply(change, 3);
        assert!(texts(&history).is_empty());
        // Later copies are recorded as usual.
        system.copy_text("after");
        history.tick(4);
        assert_eq!(texts(&history), ["after"]);
    }

    #[test]
    fn a_copy_landing_during_a_read_is_read_again() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy_text("first");
        *lock(&system.copy_during_read) = Some(Snapshot {
            flags: Flags::default(),
            content: Captured::Text("second".into()),
        });
        history.tick(2);
        assert!(texts(&history).is_empty(), "a mixed reading is dropped");
        history.tick(3);
        assert_eq!(texts(&history), ["second"]);
    }

    #[test]
    fn a_copied_again_image_is_merged_before_decoding() {
        let (system, history) = history(ClipboardSettings::default());
        let png = image::sample_png(8, 6, 1);
        system.copy(Snapshot {
            flags: Flags::default(),
            content: Captured::Image(RawImage::Png(png.clone())),
        });
        history.tick(2);
        system.copy_text("between");
        history.tick(3);
        system.copy(Snapshot {
            flags: Flags::default(),
            content: Captured::Image(RawImage::Png(png)),
        });
        history.tick(4);
        assert_eq!(texts(&history), ["<image>", "between"]);
    }

    #[test]
    fn without_a_database_the_history_is_unavailable() {
        let history = ClipboardHistory::new(
            None,
            Arc::new(FakeSystem::default()),
            ClipboardSettings::default(),
            true,
        );
        history.tick(1);
        assert_eq!(history.list(""), Err(HistoryError::Unavailable));
        assert_eq!(history.clear(), Err(HistoryError::Unavailable));
    }
}
