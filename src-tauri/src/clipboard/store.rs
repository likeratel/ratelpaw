//! Clipboard history in SQLite (`clipboard.sqlite3` in the app data dir).
//!
//! Images are stored as BLOBs in the same database, not as separate PNG
//! files: adding, merging, deleting and expiring an item is then one
//! transaction, so a crash can never leave an image file without its row
//! (or a row without its file), and "delete" and "clear" have one place to
//! remove data from. `secure_delete` overwrites freed pages with zeros, and
//! clearing everything also runs `VACUUM`, so deleted content does not stay
//! readable inside the file. The data is not encrypted.
//!
//! Row ids use `AUTOINCREMENT`, so the id of a deleted item is never given
//! to a new one: an id the panel still shows can never name other content.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

use super::model::{ClipContent, NewContent, SourceApp};
use crate::launcher::matcher;

pub const DATABASE_FILE: &str = "clipboard.sqlite3";
/// Characters of text returned for the list and preview.
pub const PREVIEW_CHARS: u32 = 2000;
const SCHEMA_VERSION: i64 = 1;
const MS_PER_DAY: i64 = 24 * 60 * 60 * 1000;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS clips (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL CHECK (kind IN ('text', 'image')),
    hash BLOB NOT NULL,
    text TEXT,
    search_text TEXT NOT NULL DEFAULT '',
    image BLOB,
    thumbnail BLOB,
    width INTEGER,
    height INTEGER,
    byte_size INTEGER NOT NULL,
    source_id TEXT,
    source_name TEXT,
    source_search TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    copied_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS clips_hash ON clips (hash);
CREATE INDEX IF NOT EXISTS clips_copied_at ON clips (copied_at);
";

/// How much history to keep.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Retention {
    pub max_items: u32,
    pub max_days: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipKind {
    Text,
    Image,
}

/// A row of the list, without the full content.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClipRow {
    pub id: i64,
    pub kind: ClipKind,
    /// The first `PREVIEW_CHARS` characters of a text item.
    pub preview: Option<String>,
    /// Characters in a text item.
    pub text_length: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub source_name: Option<String>,
    /// Milliseconds since the Unix epoch.
    pub copied_at: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Added {
    pub id: i64,
    /// The same content was already stored; it moved to the top.
    pub merged: bool,
}

pub struct Store {
    connection: Connection,
}

/// The dedupe key of a text item.
pub fn hash_text(text: &str) -> Vec<u8> {
    digest(b"text\0", text.as_bytes())
}

/// The dedupe key of an image item: its bytes as found on the clipboard,
/// so a copied-again image is recognized before it is decoded.
pub fn hash_image(bytes: &[u8]) -> Vec<u8> {
    digest(b"image\0", bytes)
}

fn digest(kind: &[u8], bytes: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(kind);
    hasher.update(bytes);
    hasher.finalize().to_vec()
}

/// Creates the file readable by the user only (SQLite gives its journal
/// the same permissions), and tightens an existing file.
#[cfg(unix)]
fn create_private(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

/// The app data folder is already private to the user on Windows.
#[cfg(not(unix))]
fn create_private(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

pub type OpenError = Box<dyn std::error::Error + Send + Sync>;

impl Store {
    /// Opens (creating if needed) the database in `directory`.
    pub fn open(directory: &Path) -> Result<Self, OpenError> {
        std::fs::create_dir_all(directory)?;
        let path = directory.join(DATABASE_FILE);
        create_private(&path)?;
        let connection = Connection::open(&path)?;
        Ok(Self::prepare(connection)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn prepare(connection: Connection) -> rusqlite::Result<Self> {
        connection.pragma_update(None, "secure_delete", "ON")?;
        // The rollback journal is deleted after each commit; no WAL file
        // keeps old pages around.
        connection.pragma_update(None, "journal_mode", "DELETE")?;
        connection.execute_batch(SCHEMA)?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(rusqlite::Error::InvalidQuery);
        }
        connection.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self { connection })
    }

    /// Stores `content`, or moves the same content to the top, then applies
    /// `retention`.
    #[cfg(test)]
    pub fn add(
        &mut self,
        content: &NewContent,
        source: Option<&SourceApp>,
        now: i64,
        retention: Retention,
    ) -> rusqlite::Result<Added> {
        let digest = match content {
            NewContent::Text(text) => hash_text(text),
            NewContent::Image(image) => hash_image(&image.png),
        };
        self.add_hashed(content, &digest, source, now, Some(retention))
    }

    /// Moves the item with dedupe key `digest` to the top, if there is one.
    pub fn merge(
        &mut self,
        digest: &[u8],
        source: Option<&SourceApp>,
        now: i64,
    ) -> rusqlite::Result<Option<i64>> {
        let source_id = source.map(|app| app.id.as_str());
        let source_name = source.map(|app| app.name.as_str());
        let source_search = source_name.map(matcher::normalize).unwrap_or_default();
        let id: Option<i64> = self
            .connection
            .query_row(
                "UPDATE clips SET copied_at = ?2, source_id = ?3, source_name = ?4, \
                 source_search = ?5 WHERE hash = ?1 RETURNING id",
                params![digest, now, source_id, source_name, source_search],
                |row| row.get(0),
            )
            .optional()?;
        Ok(id)
    }

    /// Stores `content` under dedupe key `digest`, or moves the item with
    /// that key to the top, then applies `retention` (none when `None`).
    pub fn add_hashed(
        &mut self,
        content: &NewContent,
        digest: &[u8],
        source: Option<&SourceApp>,
        now: i64,
        retention: Option<Retention>,
    ) -> rusqlite::Result<Added> {
        let source_id = source.map(|app| app.id.as_str());
        let source_name = source.map(|app| app.name.as_str());
        let source_search = source_name.map(matcher::normalize).unwrap_or_default();
        let transaction = self.connection.transaction()?;
        let existing: Option<i64> = transaction
            .query_row(
                "SELECT id FROM clips WHERE hash = ?1",
                params![digest],
                |row| row.get(0),
            )
            .optional()?;
        let added = match existing {
            Some(id) => {
                transaction.execute(
                    "UPDATE clips SET copied_at = ?2, source_id = ?3, source_name = ?4, \
                     source_search = ?5 WHERE id = ?1",
                    params![id, now, source_id, source_name, source_search],
                )?;
                Added { id, merged: true }
            }
            None => {
                match content {
                    NewContent::Text(text) => transaction.execute(
                        "INSERT INTO clips (kind, hash, text, search_text, byte_size, source_id, \
                         source_name, source_search, created_at, copied_at) \
                         VALUES ('text', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                        params![
                            digest,
                            text,
                            matcher::normalize(text),
                            text.len() as i64,
                            source_id,
                            source_name,
                            source_search,
                            now
                        ],
                    )?,
                    NewContent::Image(image) => transaction.execute(
                        "INSERT INTO clips (kind, hash, image, thumbnail, width, height, \
                         byte_size, source_id, source_name, source_search, created_at, copied_at) \
                         VALUES ('image', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                        params![
                            digest,
                            image.png,
                            image.thumbnail,
                            image.width,
                            image.height,
                            image.png.len() as i64,
                            source_id,
                            source_name,
                            source_search,
                            now
                        ],
                    )?,
                };
                Added {
                    id: transaction.last_insert_rowid(),
                    merged: false,
                }
            }
        };
        if let Some(retention) = retention {
            prune_in(&transaction, retention, now)?;
        }
        transaction.commit()?;
        Ok(added)
    }

    /// Moves an item to the top (ratelrun put it back on the clipboard).
    pub fn promote(&mut self, id: i64, now: i64) -> rusqlite::Result<bool> {
        let changed = self.connection.execute(
            "UPDATE clips SET copied_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(changed > 0)
    }

    /// Removes what is older than `max_days` or beyond `max_items`.
    pub fn prune(&mut self, retention: Retention, now: i64) -> rusqlite::Result<usize> {
        let transaction = self.connection.transaction()?;
        let removed = prune_in(&transaction, retention, now)?;
        transaction.commit()?;
        Ok(removed)
    }

    /// Most recent first; `query` (already normalized) narrows to items
    /// whose text or source app contains it.
    pub fn list(&self, query: &str, limit: u32) -> rusqlite::Result<Vec<ClipRow>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, kind, substr(text, 1, ?3), length(text), width, height, source_name, \
             copied_at FROM clips \
             WHERE ?1 = '' OR instr(search_text, ?1) > 0 OR instr(source_search, ?1) > 0 \
             ORDER BY copied_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![query, limit, PREVIEW_CHARS], |row| {
            let kind: String = row.get(1)?;
            Ok(ClipRow {
                id: row.get(0)?,
                kind: if kind == "image" {
                    ClipKind::Image
                } else {
                    ClipKind::Text
                },
                preview: row.get(2)?,
                text_length: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                source_name: row.get(6)?,
                copied_at: row.get(7)?,
            })
        })?;
        rows.collect()
    }

    #[cfg(test)]
    pub fn count(&self) -> rusqlite::Result<u64> {
        self.connection
            .query_row("SELECT count(*) FROM clips", [], |row| row.get(0))
    }

    /// What an item puts back on the clipboard.
    pub fn content(&self, id: i64) -> rusqlite::Result<Option<ClipContent>> {
        self.connection
            .query_row(
                "SELECT kind, text, image FROM clips WHERE id = ?1",
                params![id],
                |row| {
                    let kind: String = row.get(0)?;
                    Ok(if kind == "image" {
                        row.get::<_, Option<Vec<u8>>>(2)?.map(ClipContent::Image)
                    } else {
                        row.get::<_, Option<String>>(1)?.map(ClipContent::Text)
                    })
                },
            )
            .optional()
            .map(Option::flatten)
    }

    pub fn thumbnail(&self, id: i64) -> rusqlite::Result<Option<Vec<u8>>> {
        self.connection
            .query_row(
                "SELECT thumbnail FROM clips WHERE id = ?1 AND kind = 'image'",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map(Option::flatten)
    }

    pub fn delete(&mut self, id: i64) -> rusqlite::Result<bool> {
        let removed = self
            .connection
            .execute("DELETE FROM clips WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    /// Deletes everything and rebuilds the file so nothing is left in it.
    /// The items are gone once the delete succeeds (`secure_delete` zeroes
    /// their pages); a failed rebuild is only logged.
    pub fn clear(&mut self) -> rusqlite::Result<()> {
        self.connection.execute("DELETE FROM clips", [])?;
        if let Err(error) = self.connection.execute_batch("VACUUM") {
            log::warn!("The clipboard database could not be compacted after clearing: {error}");
        }
        Ok(())
    }
}

fn prune_in(connection: &Connection, retention: Retention, now: i64) -> rusqlite::Result<usize> {
    let cutoff = now.saturating_sub(i64::from(retention.max_days).saturating_mul(MS_PER_DAY));
    let expired = connection.execute("DELETE FROM clips WHERE copied_at < ?1", params![cutoff])?;
    let excess = connection.execute(
        "DELETE FROM clips WHERE id NOT IN \
         (SELECT id FROM clips ORDER BY copied_at DESC, id DESC LIMIT ?1)",
        params![retention.max_items],
    )?;
    Ok(expired + excess)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{image::sample_png, model::ImageData};

    const DAY: i64 = MS_PER_DAY;
    const KEEP_ALL: Retention = Retention {
        max_items: 5000,
        max_days: 365,
    };

    fn text(content: &str) -> NewContent {
        NewContent::Text(content.into())
    }

    fn image(shade: u8) -> NewContent {
        let png = sample_png(4, 4, shade);
        NewContent::Image(ImageData {
            thumbnail: png.clone(),
            png,
            width: 4,
            height: 4,
        })
    }

    fn notes() -> SourceApp {
        SourceApp {
            id: "com.apple.Notes".into(),
            name: "Notes".into(),
        }
    }

    fn previews(store: &Store, query: &str) -> Vec<String> {
        store
            .list(query, 100)
            .unwrap()
            .into_iter()
            .map(|row| row.preview.unwrap_or_else(|| format!("image {}", row.id)))
            .collect()
    }

    #[test]
    fn lists_the_newest_first() {
        let mut store = Store::in_memory();
        store.add(&text("one"), None, 1, KEEP_ALL).unwrap();
        store
            .add(&text("two"), Some(&notes()), 2, KEEP_ALL)
            .unwrap();
        assert_eq!(previews(&store, ""), ["two", "one"]);
        let rows = store.list("", 10).unwrap();
        assert_eq!(rows[0].source_name.as_deref(), Some("Notes"));
        assert_eq!(rows[0].copied_at, 2);
        assert_eq!(rows[0].text_length, Some(3));
    }

    #[test]
    fn copying_the_same_content_again_moves_it_to_the_top() {
        let mut store = Store::in_memory();
        let first = store.add(&text("same"), None, 1, KEEP_ALL).unwrap();
        store.add(&text("other"), None, 2, KEEP_ALL).unwrap();
        let again = store
            .add(&text("same"), Some(&notes()), 3, KEEP_ALL)
            .unwrap();
        assert_eq!(
            again,
            Added {
                id: first.id,
                merged: true
            }
        );
        assert_eq!(previews(&store, ""), ["same", "other"]);
        assert_eq!(store.count().unwrap(), 2);
        // The latest copy's app is shown.
        assert_eq!(
            store.list("", 1).unwrap()[0].source_name.as_deref(),
            Some("Notes")
        );
        // Text and an image never merge, nor do two different images.
        let a = store.add(&image(1), None, 4, KEEP_ALL).unwrap();
        let b = store.add(&image(2), None, 5, KEEP_ALL).unwrap();
        let a_again = store.add(&image(1), None, 6, KEEP_ALL).unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(
            a_again,
            Added {
                id: a.id,
                merged: true
            }
        );
        assert_eq!(store.count().unwrap(), 4);
    }

    #[test]
    fn keeps_at_most_max_items() {
        let mut store = Store::in_memory();
        let retention = Retention {
            max_items: 3,
            max_days: 30,
        };
        for (index, content) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
            store
                .add(&text(content), None, index as i64, retention)
                .unwrap();
        }
        assert_eq!(previews(&store, ""), ["e", "d", "c"]);
    }

    #[test]
    fn forgets_items_older_than_max_days() {
        let mut store = Store::in_memory();
        let retention = Retention {
            max_items: 500,
            max_days: 30,
        };
        let now = 100 * DAY;
        store
            .add(&text("old"), None, now - 31 * DAY, KEEP_ALL)
            .unwrap();
        store
            .add(&text("recent"), None, now - 29 * DAY, KEEP_ALL)
            .unwrap();
        // Enforced when adding…
        store.add(&text("new"), None, now, retention).unwrap();
        assert_eq!(previews(&store, ""), ["new", "recent"]);
        // …and on its own (at launch, when settings change, hourly).
        let removed = store.prune(retention, now + 2 * DAY).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(previews(&store, ""), ["new"]);
        let shorter = Retention {
            max_items: 500,
            max_days: 1,
        };
        assert_eq!(store.prune(shorter, now + 2 * DAY).unwrap(), 1);
        assert_eq!(store.count().unwrap(), 0);
    }

    #[test]
    fn copying_again_keeps_an_item_from_expiring() {
        let mut store = Store::in_memory();
        let retention = Retention {
            max_items: 500,
            max_days: 30,
        };
        let added = store.add(&text("kept"), None, 0, retention).unwrap();
        assert!(store.promote(added.id, 20 * DAY).unwrap());
        store.prune(retention, 40 * DAY).unwrap();
        assert_eq!(previews(&store, ""), ["kept"]);
        assert!(!store.promote(9999, 0).unwrap());
    }

    #[test]
    fn searches_text_and_source_case_insensitively() {
        let mut store = Store::in_memory();
        store.add(&text("Hello World"), None, 1, KEEP_ALL).unwrap();
        store
            .add(&text("회의록 정리"), Some(&notes()), 2, KEEP_ALL)
            .unwrap();
        store.add(&image(3), Some(&notes()), 3, KEEP_ALL).unwrap();
        assert_eq!(
            previews(&store, &matcher::normalize("WORLD")),
            ["Hello World"]
        );
        assert_eq!(
            previews(&store, &matcher::normalize("회의")),
            ["회의록 정리"]
        );
        assert_eq!(store.list("notes", 10).unwrap().len(), 2);
        assert!(store.list("zzz", 10).unwrap().is_empty());
        // `%` and `_` are plain characters, not patterns.
        assert!(store.list("%", 10).unwrap().is_empty());
    }

    #[test]
    fn returns_previews_and_content() {
        let mut store = Store::in_memory();
        let long = "가".repeat(PREVIEW_CHARS as usize + 10);
        let added = store.add(&text(&long), None, 1, KEEP_ALL).unwrap();
        let row = &store.list("", 1).unwrap()[0];
        assert_eq!(
            row.preview.as_ref().map(|preview| preview.chars().count()),
            Some(PREVIEW_CHARS as usize)
        );
        assert_eq!(row.text_length, Some(PREVIEW_CHARS as u64 + 10));
        assert_eq!(
            store.content(added.id).unwrap(),
            Some(ClipContent::Text(long))
        );
        let picture = store.add(&image(9), None, 2, KEEP_ALL).unwrap();
        assert!(matches!(
            store.content(picture.id).unwrap(),
            Some(ClipContent::Image(_))
        ));
        assert!(store.thumbnail(picture.id).unwrap().is_some());
        assert_eq!(store.thumbnail(added.id).unwrap(), None);
        assert_eq!(store.content(424242).unwrap(), None);
    }

    #[test]
    fn deleted_ids_are_never_reused() {
        let mut store = Store::in_memory();
        let first = store.add(&text("a"), None, 1, KEEP_ALL).unwrap();
        assert!(store.delete(first.id).unwrap());
        assert!(!store.delete(first.id).unwrap());
        let next = store.add(&text("b"), None, 2, KEEP_ALL).unwrap();
        assert!(next.id > first.id);
        store.clear().unwrap();
        let after_clear = store.add(&text("c"), None, 3, KEEP_ALL).unwrap();
        assert!(after_clear.id > next.id);
    }

    #[test]
    fn the_file_is_opened_with_secure_delete_and_a_deleted_journal() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(directory.path()).unwrap();
        let journal: String = store
            .connection
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "delete");
        let secure: i64 = store
            .connection
            .pragma_query_value(None, "secure_delete", |row| row.get(0))
            .unwrap();
        assert_eq!(secure, 1);
    }

    #[test]
    fn delete_and_clear_remove_the_data_from_the_file() {
        let directory = tempfile::tempdir().unwrap();
        let marker = "ratelrun-secret-marker-7f3a";
        let image_marker = sample_png(64, 64, 77);
        {
            let mut store = Store::open(directory.path()).unwrap();
            let secret = store.add(&text(marker), None, 1, KEEP_ALL).unwrap();
            store.add(&text("keep me"), None, 2, KEEP_ALL).unwrap();
            assert!(store.delete(secret.id).unwrap());
        }
        let path = directory.path().join(DATABASE_FILE);
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            !contains(&bytes, marker.as_bytes()),
            "a deleted item is overwritten"
        );
        assert!(contains(&bytes, b"keep me"));
        {
            let mut store = Store::open(directory.path()).unwrap();
            store
                .add(
                    &NewContent::Image(ImageData {
                        thumbnail: image_marker.clone(),
                        png: image_marker.clone(),
                        width: 64,
                        height: 64,
                    }),
                    None,
                    3,
                    KEEP_ALL,
                )
                .unwrap();
            store.clear().unwrap();
            assert_eq!(store.count().unwrap(), 0);
        }
        let bytes = std::fs::read(&path).unwrap();
        assert!(!contains(&bytes, b"keep me"));
        assert!(!contains(&bytes, &image_marker[8..]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[test]
    fn reopening_keeps_the_history() {
        let directory = tempfile::tempdir().unwrap();
        Store::open(directory.path())
            .unwrap()
            .add(&text("persisted"), None, 1, KEEP_ALL)
            .unwrap();
        let store = Store::open(directory.path()).unwrap();
        assert_eq!(previews(&store, ""), ["persisted"]);
    }
}
