//! App icons, served to the panel through the `ratelpaw-icon` URI scheme.
//!
//! A search result carries only an icon URL with an opaque id. The panel's
//! `<img>` asks the scheme for it; the handler looks the id up in the app
//! index and the browsers web search and bookmarks found (so it can only ever serve icons
//! of known apps, never an arbitrary path), renders the icon on a blocking thread the first time and
//! caches it as PNG in the app cache directory. Searching never waits for an
//! icon.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use tauri::http::{header, Response, StatusCode};

use super::apps::AppIndex;

pub const SCHEME: &str = "ratelpaw-icon";
/// Rendered size: 32 points on a 2× display.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const ICON_PIXELS: u32 = 64;
const ICON_ID_LENGTH: usize = 16;
const PNG_TYPE: &str = "image/png";
/// The id changes when the app changes, so a served icon never goes stale.
const CACHE_FOREVER: &str = "max-age=31536000, immutable";

/// The URL the panel loads an icon from. WebView2 (Windows) serves custom
/// schemes as `http://<scheme>.localhost/`.
pub fn url(id: &str) -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.localhost/{id}")
    } else {
        format!("{SCHEME}://localhost/{id}")
    }
}

/// A stable id for the icon of `path` as last modified at `modified`
/// (64-bit FNV-1a, hex). Stable across runs and Rust versions, so the
/// cache survives restarts.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn icon_id(path: &Path, modified: Option<SystemTime>) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let stamp = modified
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_nanos());
    let bytes = path
        .to_string_lossy()
        .into_owned()
        .into_bytes()
        .into_iter()
        .chain([0])
        .chain(stamp.to_le_bytes());
    let hash = bytes.fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    });
    format!("{hash:016x}")
}

pub fn is_icon_id(text: &str) -> bool {
    text.len() == ICON_ID_LENGTH
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

type Renderer = Box<dyn Fn(&Path) -> Option<Vec<u8>> + Send + Sync>;

/// Apps whose icons may be served, by icon id.
pub trait IconSource: Send + Sync {
    fn path_for_icon(&self, icon: &str) -> Option<PathBuf>;
}

impl IconSource for AppIndex {
    fn path_for_icon(&self, icon: &str) -> Option<PathBuf> {
        AppIndex::path_for_icon(self, icon)
    }
}

pub struct IconCache {
    dir: PathBuf,
    sources: Vec<Arc<dyn IconSource>>,
    render: Renderer,
}

impl IconCache {
    pub fn new(dir: PathBuf, apps: Arc<AppIndex>, render: Renderer) -> Self {
        Self {
            dir,
            sources: vec![apps],
            render,
        }
    }

    /// Also serves the icons `source` knows (the browsers of web search).
    pub fn with_source(mut self, source: Arc<dyn IconSource>) -> Self {
        self.sources.push(source);
        self
    }

    /// Icons as the platform draws them (macOS); none elsewhere.
    pub fn for_platform(dir: PathBuf, apps: Arc<AppIndex>) -> Self {
        #[cfg(target_os = "macos")]
        let render: Renderer = Box::new(|path| super::apps::macos::render_icon(path, ICON_PIXELS));
        #[cfg(not(target_os = "macos"))]
        let render: Renderer = Box::new(|_| None);
        Self::new(dir, apps, render)
    }

    /// The PNG for icon `id`, from the cache or freshly rendered. Blocking.
    pub fn png(&self, id: &str) -> Option<Vec<u8>> {
        if !is_icon_id(id) {
            return None;
        }
        let app = self
            .sources
            .iter()
            .find_map(|source| source.path_for_icon(id))?;
        let cached = self.dir.join(format!("{id}.png"));
        if let Ok(bytes) = fs::read(&cached) {
            return Some(bytes);
        }
        let bytes = (self.render)(&app)?;
        if let Err(error) = write_atomically(&cached, &bytes) {
            // Still served; it is rendered again next time.
            log::warn!("An app icon could not be cached: {error}");
        }
        Some(bytes)
    }

    /// Answers a request for `<scheme>://localhost/<id>`. Blocking.
    pub fn respond(&self, request_path: &str) -> Response<Vec<u8>> {
        let id = request_path.trim_start_matches('/');
        match self.png(id) {
            Some(bytes) => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, PNG_TYPE)
                .header(header::CACHE_CONTROL, CACHE_FOREVER)
                .body(bytes),
            None => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::new()),
        }
        .unwrap_or_else(|error| {
            log::error!("An icon response could not be built: {error}");
            Response::new(Vec::new())
        })
    }
}

fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let directory = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent directory")
    })?;
    fs::create_dir_all(directory)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".icon-")
        .suffix(".tmp")
        .tempfile_in(directory)?;
    temporary.write_all(bytes)?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use super::*;
    use crate::launcher::apps::AppEntry;

    #[test]
    fn ids_are_stable_hex_and_change_with_the_app() {
        let path = Path::new("/Applications/Safari.app");
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let id = icon_id(path, Some(then));
        assert!(is_icon_id(&id), "{id}");
        assert_eq!(id, icon_id(path, Some(then)));
        assert_ne!(id, icon_id(path, Some(then + Duration::from_secs(1))));
        assert_ne!(id, icon_id(Path::new("/Applications/Mail.app"), Some(then)));
        assert!(!is_icon_id("../../etc/passwd"));
        assert!(!is_icon_id("0123456789ABCDEF"));
    }

    #[test]
    fn urls_use_the_platform_form() {
        let url = url("0123456789abcdef");
        if cfg!(windows) {
            assert_eq!(url, "http://ratelpaw-icon.localhost/0123456789abcdef");
        } else {
            assert_eq!(url, "ratelpaw-icon://localhost/0123456789abcdef");
        }
    }

    fn cache(dir: &Path, renders: Arc<AtomicUsize>) -> (IconCache, String) {
        let index = Arc::new(AppIndex::default());
        let id = icon_id(Path::new("/Applications/Safari.app"), None);
        index.replace(vec![AppEntry {
            path: PathBuf::from("/Applications/Safari.app"),
            title: "Safari".into(),
            aliases: Vec::new(),
            icon: Some(id.clone()),
        }]);
        let cache = IconCache::new(
            dir.to_path_buf(),
            index,
            Box::new(move |_| {
                renders.fetch_add(1, Ordering::SeqCst);
                Some(b"png".to_vec())
            }),
        );
        (cache, id)
    }

    #[test]
    fn renders_once_then_serves_from_the_cache() {
        let directory = tempfile::tempdir().unwrap();
        let renders = Arc::new(AtomicUsize::new(0));
        let (cache, id) = cache(directory.path(), Arc::clone(&renders));
        assert_eq!(cache.png(&id).as_deref(), Some(&b"png"[..]));
        assert_eq!(cache.png(&id).as_deref(), Some(&b"png"[..]));
        assert_eq!(renders.load(Ordering::SeqCst), 1);
        assert!(directory.path().join(format!("{id}.png")).is_file());
    }

    #[test]
    fn serves_only_icons_of_indexed_apps() {
        let directory = tempfile::tempdir().unwrap();
        let renders = Arc::new(AtomicUsize::new(0));
        let (cache, id) = cache(directory.path(), Arc::clone(&renders));
        let ok = cache.respond(&format!("/{id}"));
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers()[header::CONTENT_TYPE], PNG_TYPE);
        for path in [
            "/ffffffffffffffff",
            "/../secret",
            "/",
            "/Applications/Safari.app",
        ] {
            assert_eq!(
                cache.respond(path).status(),
                StatusCode::NOT_FOUND,
                "{path}"
            );
        }
        assert_eq!(renders.load(Ordering::SeqCst), 1);
    }
}
