//! A bounded directory walk for building indexes (apps, Start Menu
//! shortcuts, user folders on Windows).
//!
//! It never follows symbolic links into directories (no loops), skips hidden
//! entries, stops at `max_depth` and after `max_entries` collected items, and
//! ignores folders it cannot read.

use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// 0 lists only the root's own entries.
    pub max_depth: usize,
    pub max_entries: usize,
}

/// What to do with an entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Visit {
    /// Collect it and do not look inside (a file, or an `.app` bundle).
    Collect,
    /// Look inside if it is a directory.
    Descend,
    Skip,
}

/// An entry as `classify` sees it.
pub struct Entry<'a> {
    pub path: &'a Path,
    pub name: &'a str,
    /// A real directory, or a symbolic link to one (never entered).
    pub is_dir: bool,
}

/// Walks `roots` breadth first and returns what `classify` collected.
pub fn walk(roots: &[PathBuf], limits: Limits, classify: impl Fn(&Entry) -> Visit) -> Vec<PathBuf> {
    let mut collected = Vec::new();
    let mut level: Vec<PathBuf> = roots.to_vec();
    for _depth in 0..=limits.max_depth {
        let mut next = Vec::new();
        for directory in &level {
            let Ok(entries) = fs::read_dir(directory) else {
                continue;
            };
            for entry in entries.flatten() {
                if collected.len() >= limits.max_entries {
                    return collected;
                }
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                let is_symlink = file_type.is_symlink();
                let is_dir = if is_symlink {
                    fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir())
                } else {
                    file_type.is_dir()
                };
                let view = Entry {
                    path: &path,
                    name,
                    is_dir,
                };
                match classify(&view) {
                    Visit::Collect => collected.push(path),
                    Visit::Descend if is_dir && !is_symlink => next.push(path),
                    Visit::Descend | Visit::Skip => {}
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    collected
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        let mut names: Vec<String> = paths
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn files(entry: &Entry) -> Visit {
        if entry.is_dir {
            Visit::Descend
        } else {
            Visit::Collect
        }
    }

    #[test]
    fn respects_depth_and_skips_hidden_entries() {
        let root = tempfile::tempdir().unwrap();
        touch(&root.path().join("a.txt"));
        touch(&root.path().join("one/b.txt"));
        touch(&root.path().join("one/two/c.txt"));
        touch(&root.path().join(".hidden/d.txt"));
        touch(&root.path().join(".e.txt"));
        let limits = Limits {
            max_depth: 1,
            max_entries: 100,
        };
        let found = walk(&[root.path().to_path_buf()], limits, files);
        assert_eq!(names(&found), ["a.txt", "b.txt"]);
    }

    #[test]
    fn stops_after_the_entry_limit() {
        let root = tempfile::tempdir().unwrap();
        for index in 0..10 {
            touch(&root.path().join(format!("{index}.txt")));
        }
        let limits = Limits {
            max_depth: 3,
            max_entries: 4,
        };
        assert_eq!(walk(&[root.path().to_path_buf()], limits, files).len(), 4);
    }

    #[test]
    fn collects_bundles_without_entering_them() {
        let root = tempfile::tempdir().unwrap();
        touch(&root.path().join("Tool.app/Contents/Info.plist"));
        touch(&root.path().join("Folder/Nested.app/Contents/Info.plist"));
        let limits = Limits {
            max_depth: 3,
            max_entries: 100,
        };
        let found = walk(&[root.path().to_path_buf()], limits, |entry| {
            if entry.name.ends_with(".app") && entry.is_dir {
                Visit::Collect
            } else if entry.is_dir {
                Visit::Descend
            } else {
                Visit::Skip
            }
        });
        assert_eq!(names(&found), ["Nested.app", "Tool.app"]);
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_directory_links() {
        let root = tempfile::tempdir().unwrap();
        touch(&root.path().join("real/a.txt"));
        std::os::unix::fs::symlink(root.path(), root.path().join("real/loop")).unwrap();
        let limits = Limits {
            max_depth: 5,
            max_entries: 100,
        };
        let found = walk(&[root.path().to_path_buf()], limits, files);
        assert_eq!(names(&found), ["a.txt"]);
    }

    #[test]
    fn ignores_missing_roots() {
        let limits = Limits {
            max_depth: 1,
            max_entries: 10,
        };
        assert!(walk(&[PathBuf::from("/does/not/exist")], limits, files).is_empty());
    }
}
