//! macOS: the apps Launch Services offers for `https` links, and the
//! default one.
//!
//! `NSWorkspace.URLsForApplicationsToOpenURL:` (macOS 12) lists every app
//! that declares it can open `https`. That list also holds apps that only
//! want to catch web links, so an app counts as a browser only if:
//!
//! - its `Info.plist` declares both `http` and `https` in
//!   `CFBundleURLTypes`, and an HTML document type in
//!   `CFBundleDocumentTypes` (`public.html` in `LSItemContentTypes`, or the
//!   `html`/`htm` extension), as browsers do and link catchers (chat apps,
//!   ChatGPT) do not;
//! - it is not on `NOT_BROWSERS`, apps known to declare all of that
//!   without being browsers (iTerm2);
//! - it is not ratelpaw itself;
//! - it is installed: inside an Applications folder (`/Applications`,
//!   `/System/Applications`, `~/Applications`, or the cryptex Safari lives
//!   in since macOS 13), so a copy on a mounted disk image (`/Volumes`), in
//!   `~/Downloads` or anywhere else is left out;
//! - it is not tucked away in a cache or a hidden folder, where test tools
//!   keep their own browser builds (Playwright's "Chrome for Testing" in
//!   `~/Library/Caches`).
//!
//! The default browser (`URLForApplicationToOpenURL:`) is always kept: the
//! user chose it. Two copies of one app (same bundle id) are listed once,
//! the default's copy or else the first Launch Services names.

use std::path::{Component, Path, PathBuf};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

use super::{Browser, Discovery};
use crate::{bundle_plist, launcher::apps};

/// Any `https` URL: Launch Services answers by scheme.
const PROBE_URL: &str = "https://example.com/";
const OWN_BUNDLE_ID: &str = "dev.harry.ratelpaw";
/// Apps that declare web links and HTML documents but are not browsers.
const NOT_BROWSERS: &[&str] = &["com.googlecode.iterm2"];
const WEB_SCHEMES: [&str; 2] = ["http", "https"];
const HTML_TYPE: &str = "public.html";
const HTML_EXTENSIONS: [&str; 2] = ["html", "htm"];
/// Where Safari is installed since macOS 13 (`/Applications/Safari.app`
/// links to it).
const CRYPTEX_APPLICATIONS: &str = "/System/Volumes/Preboot/Cryptexes/App/System/Applications";

pub fn discover() -> Discovery {
    let (handlers, default) = autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let Some(probe) = NSURL::URLWithString(&NSString::from_str(PROBE_URL)) else {
            return (Vec::new(), None);
        };
        let handlers: Vec<PathBuf> = workspace
            .URLsForApplicationsToOpenURL(&probe)
            .to_vec()
            .iter()
            .filter_map(|url| file_path(url))
            .collect();
        let default = workspace
            .URLForApplicationToOpenURL(&probe)
            .and_then(|url| file_path(&url));
        (handlers, default)
    });
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut roots = apps::macos::roots(home.as_deref());
    roots.push(PathBuf::from(CRYPTEX_APPLICATIONS));
    select(&handlers, default.as_deref(), &roots, |bundle| {
        let info = bundle_plist::read(&bundle.join("Contents").join("Info.plist"))?;
        let info = info.as_dictionary()?;
        let id = info.get("CFBundleIdentifier")?.as_string()?.to_owned();
        let entry = autoreleasepool(|_| apps::macos::describe(bundle))?;
        Some(Candidate {
            browser: Browser {
                id,
                name: entry.title,
                app: bundle.to_path_buf(),
                icon: entry.icon,
            },
            claims_web: claims_web(info),
        })
    })
}

fn file_path(url: &NSURL) -> Option<PathBuf> {
    url.path().map(|path| PathBuf::from(path.to_string()))
}

/// What is known about one handler.
struct Candidate {
    browser: Browser,
    /// It passes the `Info.plist` test above.
    claims_web: bool,
}

/// The browsers among `handlers` (in Launch Services' order) and the
/// default one, by the rules above. `roots` are the Applications folders;
/// `describe` reads a bundle.
fn select(
    handlers: &[PathBuf],
    default: Option<&Path>,
    roots: &[PathBuf],
    describe: impl Fn(&Path) -> Option<Candidate>,
) -> Discovery {
    let default_candidate = default.and_then(&describe);
    let default_id = default_candidate
        .as_ref()
        .map(|candidate| candidate.browser.id.clone())
        .filter(|id| id != OWN_BUNDLE_ID);
    let mut browsers: Vec<Browser> = Vec::new();
    if let (Some(candidate), Some(_)) = (default_candidate, &default_id) {
        browsers.push(candidate.browser);
    }
    for path in handlers {
        if default.is_some_and(|default| default == path) {
            continue;
        }
        let Some(candidate) = describe(path) else {
            continue;
        };
        let id = candidate.browser.id.as_str();
        let wanted = candidate.claims_web
            && id != OWN_BUNDLE_ID
            && !NOT_BROWSERS.contains(&id)
            && installed(path, roots);
        if wanted || default_id.as_deref() == Some(id) {
            browsers.push(candidate.browser);
        }
    }
    Discovery::tidy(browsers, default_id)
}

/// Whether `path` is inside one of `roots` (compared by whole folder
/// names, with no `..` that could lead out) and not tucked away.
fn installed(path: &Path, roots: &[PathBuf]) -> bool {
    let plain = path
        .components()
        .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    path.is_absolute()
        && plain
        && roots.iter().any(|root| path.starts_with(root))
        && !tucked_away(path)
}

/// Whether `path` lies in a hidden folder or in a `Library/Caches` folder.
fn tucked_away(path: &Path) -> bool {
    let parts: Vec<&str> = path
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .collect();
    parts.iter().any(|part| part.starts_with('.'))
        || parts
            .windows(2)
            .any(|pair| pair[0] == "Library" && pair[1] == "Caches")
}

/// Whether an app's `Info.plist` declares `http`, `https` and HTML
/// documents (see the module comment).
fn claims_web(info: &plist::Dictionary) -> bool {
    let schemes: Vec<String> = array(info, "CFBundleURLTypes")
        .iter()
        .filter_map(plist::Value::as_dictionary)
        .flat_map(|url_type| strings(url_type, "CFBundleURLSchemes"))
        .map(|scheme| scheme.to_ascii_lowercase())
        .collect();
    let web = WEB_SCHEMES
        .iter()
        .all(|wanted| schemes.iter().any(|scheme| scheme == wanted));
    let html = array(info, "CFBundleDocumentTypes")
        .iter()
        .filter_map(plist::Value::as_dictionary)
        .any(|document| {
            strings(document, "LSItemContentTypes")
                .iter()
                .any(|kind| kind.eq_ignore_ascii_case(HTML_TYPE))
                || strings(document, "CFBundleTypeExtensions")
                    .iter()
                    .any(|extension| {
                        HTML_EXTENSIONS
                            .iter()
                            .any(|html| extension.eq_ignore_ascii_case(html))
                    })
        });
    web && html
}

fn array<'a>(dictionary: &'a plist::Dictionary, key: &str) -> &'a [plist::Value] {
    dictionary
        .get(key)
        .and_then(plist::Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn strings(dictionary: &plist::Dictionary, key: &str) -> Vec<String> {
    array(dictionary, key)
        .iter()
        .filter_map(plist::Value::as_string)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(xml_body: &str) -> plist::Dictionary {
        let xml =
            format!(r#"<?xml version="1.0"?><plist version="1.0"><dict>{xml_body}</dict></plist>"#);
        plist::Value::from_reader_xml(xml.as_bytes())
            .unwrap()
            .into_dictionary()
            .unwrap()
    }

    const WEB_URLS: &str = "<key>CFBundleURLTypes</key><array><dict>\
        <key>CFBundleURLSchemes</key><array><string>http</string><string>HTTPS</string></array>\
        </dict></array>";
    const HTML_DOCUMENT: &str = "<key>CFBundleDocumentTypes</key><array><dict>\
        <key>LSItemContentTypes</key><array><string>public.html</string></array>\
        </dict></array>";
    const HTML_EXTENSION: &str = "<key>CFBundleDocumentTypes</key><array><dict>\
        <key>CFBundleTypeExtensions</key><array><string>HTM</string></array>\
        </dict></array>";

    #[test]
    fn a_browser_declares_web_links_and_html() {
        assert!(claims_web(&info(&format!("{WEB_URLS}{HTML_DOCUMENT}"))));
        assert!(claims_web(&info(&format!("{WEB_URLS}{HTML_EXTENSION}"))));
        // A link catcher: web links but no HTML documents (ChatGPT).
        assert!(!claims_web(&info(WEB_URLS)));
        // HTML documents but no web links (an editor).
        assert!(!claims_web(&info(HTML_DOCUMENT)));
        // https only.
        let https_only = "<key>CFBundleURLTypes</key><array><dict>\
            <key>CFBundleURLSchemes</key><array><string>https</string></array>\
            </dict></array>";
        assert!(!claims_web(&info(&format!("{https_only}{HTML_DOCUMENT}"))));
        assert!(!claims_web(&info("")));
    }

    fn candidate(id: &str, name: &str, claims_web: bool) -> Candidate {
        Candidate {
            browser: Browser {
                id: id.into(),
                name: name.into(),
                app: PathBuf::from(format!("/Applications/{name}.app")),
                icon: None,
            },
            claims_web,
        }
    }

    fn describe(path: &Path) -> Option<Candidate> {
        let name = path.file_stem()?.to_str()?;
        Some(match name {
            "Safari" => candidate("com.apple.Safari", name, true),
            "Firefox" => candidate("org.mozilla.firefox", name, true),
            "Firefox Copy" => candidate("org.mozilla.firefox", name, true),
            "iTerm" => candidate("com.googlecode.iterm2", name, true),
            "ChatGPT" => candidate("com.openai.chat", name, false),
            "ratelpaw" => candidate(OWN_BUNDLE_ID, name, true),
            "Odd Browser" => candidate("com.example.odd", name, false),
            "Chrome for Testing" => candidate("com.google.chrome.for.testing", name, true),
            _ => return None,
        })
    }

    fn app(name: &str) -> PathBuf {
        PathBuf::from(format!("/Applications/{name}.app"))
    }

    #[test]
    fn keeps_browsers_and_the_default_only() {
        let handlers: Vec<PathBuf> = [
            "Firefox Copy",
            "iTerm",
            "ChatGPT",
            "Safari",
            "ratelpaw",
            "Firefox",
            "Gone",
        ]
        .map(app)
        .to_vec();
        let mut handlers = handlers;
        handlers.push(PathBuf::from(
            "/Users/me/Library/Caches/ms-playwright/chromium/Chrome for Testing.app",
        ));
        handlers.push(PathBuf::from("/Users/me/.cache/Chrome for Testing.app"));
        let roots = test_roots();
        let found = select(&handlers, Some(&app("Safari")), &roots, describe);
        let names: Vec<&str> = found.browsers.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Safari", "Firefox Copy"]);
        assert_eq!(found.default.as_deref(), Some("com.apple.Safari"));
        // A default that fails the test is still kept: the user chose it.
        let found = select(&handlers, Some(&app("Odd Browser")), &roots, describe);
        assert_eq!(found.default.as_deref(), Some("com.example.odd"));
        assert_eq!(found.browsers[0].name, "Odd Browser");
        // No default known, or ratelpaw itself as the default.
        assert_eq!(select(&handlers, None, &roots, describe).default, None);
        let own = select(&handlers, Some(&app("ratelpaw")), &roots, describe);
        assert_eq!(own.default, None);
        assert!(own.browsers.iter().all(|b| b.id != OWN_BUNDLE_ID));
    }

    fn test_roots() -> Vec<PathBuf> {
        let mut roots = apps::macos::roots(Some(Path::new("/Users/me")));
        roots.push(PathBuf::from(CRYPTEX_APPLICATIONS));
        roots
    }

    #[test]
    fn only_browsers_installed_in_an_applications_folder_are_listed() {
        let roots = test_roots();
        for kept in [
            "/Applications/Firefox.app",
            "/Applications/Utilities/Firefox.app",
            "/System/Applications/Firefox.app",
            "/Users/me/Applications/Firefox.app",
            "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app",
        ] {
            assert!(installed(Path::new(kept), &roots), "{kept}");
        }
        for refused in [
            "/Volumes/Firefox/Firefox.app",
            "/Volumes/Macintosh HD/Applications/Firefox.app",
            "/Users/me/Downloads/Firefox.app",
            "/Users/me/Desktop/Firefox.app",
            "/Users/other/Applications/Firefox.app",
            "/ApplicationsX/Firefox.app",
            "/Applications/../Users/me/Downloads/Firefox.app",
            "/Applications/.hidden/Firefox.app",
            "Applications/Firefox.app",
        ] {
            assert!(!installed(Path::new(refused), &roots), "{refused}");
        }
        // The default is kept wherever it is: the user chose it.
        let downloads = PathBuf::from("/Users/me/Downloads/Firefox.app");
        let handlers = vec![PathBuf::from("/Volumes/Firefox/Firefox.app"), app("Safari")];
        let found = select(&handlers, Some(&downloads), &roots, |path| {
            Some(candidate(
                if path.ends_with("Safari.app") {
                    "com.apple.Safari"
                } else if path.starts_with("/Volumes") {
                    "org.mozilla.firefox.volume"
                } else {
                    "org.mozilla.firefox"
                },
                path.file_stem()?.to_str()?,
                true,
            ))
        });
        let ids: Vec<&str> = found.browsers.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["org.mozilla.firefox", "com.apple.Safari"]);
        assert_eq!(found.default.as_deref(), Some("org.mozilla.firefox"));
    }

    #[test]
    fn apps_in_caches_or_hidden_folders_are_tucked_away() {
        assert!(tucked_away(Path::new(
            "/Users/me/Library/Caches/ms-playwright/chromium-1/Google Chrome for Testing.app"
        )));
        assert!(tucked_away(Path::new("/Users/me/.local/Browser.app")));
        assert!(!tucked_away(Path::new("/Applications/Safari.app")));
        assert!(!tucked_away(Path::new(
            "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app"
        )));
        assert!(!tucked_away(Path::new("/Users/me/Applications/Caches.app")));
    }

    /// This Mac's browsers. Run with `cargo test -- --ignored this_macs`.
    #[test]
    #[ignore = "reads this Mac's Launch Services database"]
    fn this_macs_browsers() {
        let found = discover();
        eprintln!("default: {:?}", found.default);
        for browser in &found.browsers {
            eprintln!("{} {} {:?}", browser.id, browser.name, browser.app);
        }
        assert!(found.browsers.iter().any(|b| b.id == "com.apple.Safari"));
    }
}
