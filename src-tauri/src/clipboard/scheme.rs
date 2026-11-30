//! Image thumbnails, served to the panel through the `ratelrun-clip` URI
//! scheme. The URL holds a clipboard id only; the handler looks it up in
//! the history (it must be an id a recent list returned), so it never reads
//! a path. Responses are not cached: a deleted item's image must not stay
//! in the web view's cache.

use tauri::http::{header, Response, StatusCode};

use super::ClipboardHistory;

pub const SCHEME: &str = "ratelrun-clip";
const PNG_TYPE: &str = "image/png";
const NO_STORE: &str = "no-store";

/// The thumbnail URL of item `id`. WebView2 (Windows) serves custom
/// schemes as `http://<scheme>.localhost/`.
pub fn url(id: &str) -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.localhost/{id}")
    } else {
        format!("{SCHEME}://localhost/{id}")
    }
}

/// Answers a request for `<scheme>://localhost/<id>`. Blocking.
pub fn respond(history: Option<&ClipboardHistory>, request_path: &str) -> Response<Vec<u8>> {
    let id = request_path.trim_start_matches('/');
    let thumbnail = history.and_then(|history| history.thumbnail(id));
    match thumbnail {
        Some(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, PNG_TYPE)
            .header(header::CACHE_CONTROL, NO_STORE)
            .body(bytes),
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(header::CACHE_CONTROL, NO_STORE)
            .body(Vec::new()),
    }
    .unwrap_or_else(|error| {
        log::error!("A thumbnail response could not be built: {error}");
        Response::new(Vec::new())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clipboard::{
            image::sample_png,
            model::{Captured, Flags, RawImage, Snapshot},
            testing::history,
        },
        settings::ClipboardSettings,
    };

    #[test]
    fn urls_use_the_platform_form() {
        if cfg!(windows) {
            assert_eq!(url("12"), "http://ratelrun-clip.localhost/12");
        } else {
            assert_eq!(url("12"), "ratelrun-clip://localhost/12");
        }
    }

    #[test]
    fn serves_thumbnails_of_listed_images_only() {
        let (system, history) = history(ClipboardSettings::default());
        system.copy(Snapshot {
            flags: Flags::default(),
            content: Captured::Image(RawImage::Png(sample_png(10, 10, 5))),
        });
        history.tick(2);
        system.copy_text("text");
        history.tick(3);
        // Not listed yet.
        assert_eq!(
            respond(Some(&history), "/1").status(),
            StatusCode::NOT_FOUND
        );
        let items = history.list("").unwrap();
        let image = items.iter().find(|item| item.kind == "image").unwrap();
        let text = items.iter().find(|item| item.kind == "text").unwrap();
        let ok = respond(Some(&history), &format!("/{}", image.id));
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers()[header::CONTENT_TYPE], PNG_TYPE);
        assert_eq!(ok.headers()[header::CACHE_CONTROL], NO_STORE);
        assert!(ok.body().starts_with(b"\x89PNG"));
        for path in [
            format!("/{}", text.id),
            "/../clipboard.sqlite3".into(),
            "/".into(),
            "/999".into(),
            "/Users/me/secret.png".into(),
        ] {
            assert_eq!(
                respond(Some(&history), &path).status(),
                StatusCode::NOT_FOUND,
                "{path}"
            );
        }
        assert_eq!(respond(None, "/1").status(), StatusCode::NOT_FOUND);
    }
}
