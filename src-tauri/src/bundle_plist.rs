//! Reading property lists from app bundles (macOS) with a size bound, for
//! the app index and for the app the settings window's dialog picked.

use std::{
    fs::{self, File},
    io::{Cursor, Read},
    path::Path,
};

/// Info.plist and string tables are small; anything larger is not read.
pub const MAX_PLIST_BYTES: u64 = 4 * 1024 * 1024;

/// The bytes of the regular file at `path` if it holds at most
/// `MAX_PLIST_BYTES`; None for anything else (a folder, a FIFO, a device,
/// a larger file). Checked before opening, so a FIFO is normally never
/// opened; the open itself does not block (a FIFO swapped in after the
/// check is opened non-blocking and refused), the open handle is checked
/// again, and the read stops past the limit.
pub fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    if !fits(&fs::metadata(path).ok()?) {
        return None;
    }
    let file = open_regular(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_PLIST_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_PLIST_BYTES).then_some(bytes)
}

fn fits(metadata: &fs::Metadata) -> bool {
    metadata.is_file() && metadata.len() <= MAX_PLIST_BYTES
}

/// Opens `path` without blocking (O_NONBLOCK on unix, so a FIFO with no
/// writer does not hang the open) and keeps the handle only if it is a
/// regular file within the limit.
fn open_regular(path: &Path) -> Option<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    fits(&file.metadata().ok()?).then_some(file)
}

/// The property list at `path`, read with `read_bounded`.
pub fn read(path: &Path) -> Option<plist::Value> {
    plist::Value::from_reader(Cursor::new(read_bounded(path)?)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = r#"<?xml version="1.0"?><plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.example.App</string></dict></plist>"#;

    #[test]
    fn reads_a_small_plist_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Info.plist");
        fs::write(&path, PLIST).unwrap();
        let value = read(&path).unwrap();
        assert_eq!(
            value
                .as_dictionary()
                .and_then(|info| info.get("CFBundleIdentifier"))
                .and_then(plist::Value::as_string),
            Some("com.example.App")
        );
    }

    #[test]
    fn refuses_folders_missing_and_oversized_files() {
        let folder = tempfile::tempdir().unwrap();
        assert!(read(folder.path()).is_none(), "a folder");
        assert!(read(&folder.path().join("missing.plist")).is_none());
        let large = folder.path().join("Large.plist");
        let file = File::create(&large).unwrap();
        file.set_len(MAX_PLIST_BYTES + 1).unwrap();
        assert!(read_bounded(&large).is_none(), "past the limit");
        let at_limit = folder.path().join("Limit.plist");
        File::create(&at_limit)
            .unwrap()
            .set_len(MAX_PLIST_BYTES)
            .unwrap();
        assert_eq!(
            read_bounded(&at_limit).map(|bytes| bytes.len() as u64),
            Some(MAX_PLIST_BYTES)
        );
    }

    #[cfg(unix)]
    #[test]
    fn never_opens_a_fifo() {
        let folder = tempfile::tempdir().unwrap();
        let fifo = folder.path().join("Info.plist");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(read(&fifo).is_none());
    }

    /// A FIFO swapped in between the metadata check and the open: the open
    /// helper itself must return at once instead of waiting for a writer.
    #[cfg(unix)]
    #[test]
    fn the_open_does_not_block_on_a_fifo() {
        let folder = tempfile::tempdir().unwrap();
        let fifo = folder.path().join("Info.plist");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(open_regular(&fifo).is_none());
        });
        let refused = finished
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("opening a FIFO blocked");
        assert!(refused, "a FIFO is not a regular file");
    }
}
