//! How often and how recently each result was run, for ranking.
//!
//! Stored as `usage.json` in the app data directory, keyed by result id:
//!
//! ```json
//! { "version": 1, "entries": { "app:/Applications/Safari.app": { "count": 3, "lastUsed": 1764460800 } } }
//! ```
//!
//! The file is small and local; it only says which results were run, never
//! what was typed. A missing or damaged file starts an empty history.

use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::matcher::Score;

pub const USAGE_FILE: &str = "usage.json";
const USAGE_VERSION: u32 = 1;
/// Ids kept; the least recently used are dropped beyond this.
const MAX_ENTRIES: usize = 2000;
const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// The largest boost a result can get. Smaller than the gap between two
/// match levels (200), so usage orders results that match equally well but
/// never lifts a weaker match over a better one: a much-used prefix match
/// (Safari Technology Preview for "safari") stays below an exact one.
pub const MAX_BOOST: Score = 150;
/// Runs at which the frequency part reaches half of its maximum.
const HALF_FREQUENCY_RUNS: f64 = 3.0;
/// Days after which the recency part halves.
const RECENCY_HALF_LIFE_DAYS: f64 = 14.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEntry {
    pub count: u32,
    /// Unix time in seconds.
    pub last_used: u64,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct UsageFile {
    version: u32,
    entries: HashMap<String, UsageEntry>,
}

pub struct Usage {
    path: Option<PathBuf>,
    entries: Mutex<HashMap<String, UsageEntry>>,
    /// Serializes writes so an older snapshot never replaces a newer one.
    writing: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Ranking boost for a result run `entry.count` times, last at
/// `entry.last_used`. Grows with the count and fades with age.
pub fn boost(entry: &UsageEntry, now: u64) -> Score {
    let count = f64::from(entry.count);
    let frequency = count / (count + HALF_FREQUENCY_RUNS);
    let age_days = now.saturating_sub(entry.last_used) as f64 / SECONDS_PER_DAY;
    let recency = 0.5_f64.powf(age_days / RECENCY_HALF_LIFE_DAYS);
    (f64::from(MAX_BOOST) * frequency * recency).round() as Score
}

impl Usage {
    /// History that is never saved, for tests.
    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self {
            path: None,
            entries: Mutex::new(HashMap::new()),
            writing: Mutex::new(()),
        }
    }

    /// Reads `usage.json` in `data_dir`; problems are logged and start an
    /// empty history.
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(USAGE_FILE);
        let entries = match read(&path) {
            Ok(entries) => entries,
            Err(reason) => {
                log::warn!("Usage history was not loaded, starting empty: {reason}");
                HashMap::new()
            }
        };
        Self {
            path: Some(path),
            entries: Mutex::new(entries),
            writing: Mutex::new(()),
        }
    }

    pub fn boost(&self, id: &str, now: u64) -> Score {
        lock(&self.entries)
            .get(id)
            .map_or(0, |entry| boost(entry, now))
    }

    /// When `id` was last run (Unix seconds), if ever.
    pub fn last_used(&self, id: &str) -> Option<u64> {
        lock(&self.entries).get(id).map(|entry| entry.last_used)
    }

    #[cfg(test)]
    pub fn get(&self, id: &str) -> Option<UsageEntry> {
        lock(&self.entries).get(id).copied()
    }

    pub fn record(&self, id: &str, now: u64) {
        let mut entries = lock(&self.entries);
        let entry = entries.entry(id.to_owned()).or_insert(UsageEntry {
            count: 0,
            last_used: now,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used = now;
        if entries.len() > MAX_ENTRIES {
            prune(&mut entries);
        }
    }

    /// Writes the history atomically. Blocking; call off the async runtime.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let _writing = lock(&self.writing);
        let file = UsageFile {
            version: USAGE_VERSION,
            entries: lock(&self.entries).clone(),
        };
        write(path, &file)
    }
}

fn prune(entries: &mut HashMap<String, UsageEntry>) {
    let mut by_age: Vec<(u64, String)> = entries
        .iter()
        .map(|(id, entry)| (entry.last_used, id.clone()))
        .collect();
    by_age.sort();
    let excess = entries.len().saturating_sub(MAX_ENTRIES);
    for (_, id) in by_age.into_iter().take(excess) {
        entries.remove(&id);
    }
}

fn read(path: &Path) -> Result<HashMap<String, UsageEntry>, String> {
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(error.to_string()),
        Ok(metadata) if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES => {
            return Err("not a regular file of a sensible size".into())
        }
        Ok(_) => {}
    }
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let file: UsageFile = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if file.version != USAGE_VERSION {
        return Err(format!("unknown version {}", file.version));
    }
    let mut entries = file.entries;
    entries.retain(|id, _| super::split_result_id(id).is_ok());
    if entries.len() > MAX_ENTRIES {
        prune(&mut entries);
    }
    Ok(entries)
}

fn write(path: &Path, file: &UsageFile) -> std::io::Result<()> {
    let directory = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent directory")
    })?;
    fs::create_dir_all(directory)?;
    let text = serde_json::to_string(file).map_err(std::io::Error::other)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".usage-")
        .suffix(".tmp")
        .tempfile_in(directory)?;
    temporary.write_all(text.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;
    const NOW: u64 = 1_800_000_000;

    #[test]
    fn boost_grows_with_use_and_fades_with_age() {
        let once = boost(
            &UsageEntry {
                count: 1,
                last_used: NOW,
            },
            NOW,
        );
        let often = boost(
            &UsageEntry {
                count: 20,
                last_used: NOW,
            },
            NOW,
        );
        let stale = boost(
            &UsageEntry {
                count: 20,
                last_used: NOW - 28 * DAY,
            },
            NOW,
        );
        assert!(0 < once && once < often && often <= MAX_BOOST);
        assert_eq!(once, 38);
        // Two half-lives later a quarter is left.
        assert_eq!(stale, (f64::from(often) / 4.0).round() as Score);
        assert_eq!(
            boost(
                &UsageEntry {
                    count: 0,
                    last_used: NOW
                },
                NOW
            ),
            0
        );
        // A clock that went backwards does not inflate the boost.
        assert_eq!(
            boost(
                &UsageEntry {
                    count: 20,
                    last_used: NOW + DAY
                },
                NOW
            ),
            often
        );
    }

    #[test]
    fn records_counts_and_times() {
        let usage = Usage::in_memory();
        usage.record("app:/A.app", NOW - DAY);
        usage.record("app:/A.app", NOW);
        assert_eq!(
            usage.get("app:/A.app"),
            Some(UsageEntry {
                count: 2,
                last_used: NOW
            })
        );
        assert_eq!(usage.boost("app:/B.app", NOW), 0);
        assert!(usage.boost("app:/A.app", NOW) > 0);
    }

    #[test]
    fn saves_and_loads_atomically() {
        let directory = tempfile::tempdir().unwrap();
        let usage = Usage::load(directory.path());
        usage.record("file:/tmp/a.txt", NOW);
        usage.save().unwrap();
        usage.save().unwrap();
        let loaded = Usage::load(directory.path());
        assert_eq!(
            loaded.get("file:/tmp/a.txt").map(|entry| entry.count),
            Some(1)
        );
        let files = fs::read_dir(directory.path()).unwrap().count();
        assert_eq!(files, 1, "no temporary files are left behind");
    }

    #[test]
    fn a_damaged_or_foreign_file_starts_empty() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(USAGE_FILE);
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Usage::load(directory.path()).get("a:b"), None);
        fs::write(
            &path,
            r#"{"version":9,"entries":{"a:b":{"count":1,"lastUsed":1}}}"#,
        )
        .unwrap();
        assert_eq!(Usage::load(directory.path()).get("a:b"), None);
        // Ids that could never be issued are dropped on load.
        fs::write(
            &path,
            r#"{"version":1,"entries":{"bad":{"count":1,"lastUsed":1},"a:b":{"count":2,"lastUsed":1}}}"#,
        )
        .unwrap();
        let usage = Usage::load(directory.path());
        assert_eq!(usage.get("bad"), None);
        assert_eq!(usage.get("a:b").map(|entry| entry.count), Some(2));
    }

    #[test]
    fn keeps_the_most_recent_entries() {
        let usage = Usage::in_memory();
        for index in 0..=MAX_ENTRIES as u64 {
            usage.record(&format!("app:/{index}.app"), NOW + index);
        }
        assert_eq!(usage.get("app:/0.app"), None);
        assert!(usage.get(&format!("app:/{MAX_ENTRIES}.app")).is_some());
    }
}
