//! A file index of a few user folders (Windows: Desktop, Documents,
//! Downloads), rebuilt in the background.
//!
//! Windows Search could cover more, but it means COM and OLE DB queries that
//! can only be tested on Windows. A bounded walk of the folders people keep
//! their files in is predictable, needs no service and is tested on every
//! platform. Its limits keep a refresh short even with a large Documents
//! folder; files deeper or beyond the limit are not found.

use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
    time::Duration,
};

use super::{FileSource, SKIPPED_FOLDERS};
use crate::launcher::{matcher::Score, scan, Query};

/// Folder levels below each user folder that are indexed.
const SCAN_DEPTH: usize = 4;
/// Files indexed across all folders.
const MAX_INDEXED_FILES: usize = 20_000;
/// Matching runs in memory, so it is quick.
const TIME_BUDGET: Duration = Duration::from_millis(250);

pub struct ScannedFolders {
    roots: Vec<PathBuf>,
    files: RwLock<Arc<Vec<PathBuf>>>,
}

impl ScannedFolders {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            files: RwLock::new(Arc::new(Vec::new())),
        }
    }

    fn snapshot(&self) -> Arc<Vec<PathBuf>> {
        let files = self
            .files
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Arc::clone(&files)
    }
}

impl FileSource for ScannedFolders {
    /// The best `limit` matches of the whole index: scored and ranked
    /// first (shallower paths win ties), then cut, so a good match deep in
    /// the walk order is not lost behind early weak ones.
    fn find(&self, query: &Query, limit: usize) -> Vec<PathBuf> {
        let files = self.snapshot();
        let mut scored: Vec<(Score, usize, &PathBuf)> = Vec::new();
        for path in files.iter() {
            if query.cancel.is_cancelled() {
                return Vec::new();
            }
            let score = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| query.pattern.score(name));
            if let Some(score) = score {
                scored.push((score, path.components().count(), path));
            }
        }
        scored.sort_by_key(|(score, depth, _)| (std::cmp::Reverse(*score), *depth));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, _, path)| path.clone())
            .collect()
    }

    fn time_budget(&self) -> Duration {
        TIME_BUDGET
    }

    fn refresh(&self) {
        let limits = scan::Limits {
            max_depth: SCAN_DEPTH,
            max_entries: MAX_INDEXED_FILES,
        };
        // The walk already skips hidden entries.
        let files = scan::walk(&self.roots, limits, |entry| {
            if entry.is_dir && SKIPPED_FOLDERS.contains(&entry.name) {
                scan::Visit::Skip
            } else if entry.is_dir {
                scan::Visit::Descend
            } else {
                scan::Visit::Collect
            }
        });
        log::info!("Indexed {} files in the user folders.", files.len());
        let mut current = self
            .files
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *current = Arc::new(files);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::Locale;

    #[test]
    fn indexes_the_folders_and_matches_names() {
        let root = tempfile::tempdir().unwrap();
        for path in [
            "Documents/report.docx",
            "Documents/deep/er/still/report-old.docx",
            "Documents/node_modules/report/index.js",
            "Downloads/photo.jpg",
        ] {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        let source = ScannedFolders::new(vec![
            root.path().join("Documents"),
            root.path().join("Downloads"),
        ]);
        let query = Query::new("report", Locale::En);
        assert!(source.find(&query, 10).is_empty(), "empty until refreshed");
        source.refresh();
        let mut names: Vec<String> = source
            .find(&query, 10)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["report-old.docx", "report.docx"]);
        assert_eq!(source.find(&query, 1).len(), 1);
    }

    #[test]
    fn keeps_the_best_matches_not_the_first_found() {
        let root = tempfile::tempdir().unwrap();
        // Many weak matches early in the walk, the exact name deep inside.
        for index in 0..20 {
            let path = root.path().join(format!("Documents/my-plan-{index}.txt"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        let deep = root.path().join("Documents/a/b/plan");
        std::fs::create_dir_all(deep.parent().unwrap()).unwrap();
        std::fs::write(&deep, b"").unwrap();
        let source = ScannedFolders::new(vec![root.path().join("Documents")]);
        source.refresh();
        let found = source.find(&Query::new("plan", Locale::En), 5);
        assert_eq!(found.len(), 5);
        assert_eq!(found[0], deep);
    }
}
