//! Installed web browsers, for the panel's web search items.
//!
//! `discover` asks the platform which apps can open `https` links and
//! which one is the default (see the platform modules for how). The list
//! is cached by the web search provider and refreshed with the app index;
//! opening a URL in one of them is `platform::open_url_in`. Everything here
//! besides the platform calls is pure, so it is unit tested.

#[cfg(target_os = "macos")]
mod macos;
pub mod start_menu;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::read_string as read_registry_string;

use std::path::PathBuf;

use crate::scripts::is_deceptive;

/// More browsers than anyone installs; the rest are left out.
pub const MAX_BROWSERS: usize = 16;
/// Longest browser name shown, in characters.
const MAX_NAME_CHARS: usize = 64;
/// Longest browser id kept, in bytes (macOS bundle ids, Windows key names).
const MAX_ID_BYTES: usize = 255;

/// One installed browser.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Browser {
    /// macOS: the bundle id. Windows: the `StartMenuInternet` key name.
    /// Stable across launches; what ratelpaw remembers the use of.
    pub id: String,
    /// The name shown in the panel ("Safari").
    pub name: String,
    /// macOS: the app bundle. Windows: the browser's executable.
    pub app: PathBuf,
    /// Id of the app's icon (`icons::icon_id`), where the platform has icons.
    pub icon: Option<String>,
}

/// The browsers found, and which of them is the default.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Discovery {
    pub browsers: Vec<Browser>,
    /// `id` of the default browser; None when it could not be determined
    /// (or is not among `browsers`).
    pub default: Option<String>,
}

impl Discovery {
    /// Drops browsers without a usable id or name and repeated ids (the
    /// first stays), shortens long names, keeps at most `MAX_BROWSERS`
    /// (the default always among them), and forgets a default that is not
    /// in the list.
    pub fn tidy(browsers: Vec<Browser>, default: Option<String>) -> Self {
        let mut kept: Vec<Browser> = Vec::new();
        for browser in browsers {
            let name = clean_name(&browser.name);
            let usable = !browser.id.is_empty()
                && browser.id.len() <= MAX_ID_BYTES
                && !browser.id.chars().any(is_deceptive)
                && !name.is_empty();
            if usable && !kept.iter().any(|other| other.id == browser.id) {
                kept.push(Browser { name, ..browser });
            }
        }
        let default = default.filter(|id| kept.iter().any(|browser| &browser.id == id));
        if kept.len() > MAX_BROWSERS {
            if let Some(position) = default
                .as_ref()
                .and_then(|id| kept.iter().position(|browser| &browser.id == id))
            {
                let chosen = kept.remove(position);
                kept.insert(0, chosen);
            }
            kept.truncate(MAX_BROWSERS);
        }
        Self {
            browsers: kept,
            default,
        }
    }

    /// The default browser, if known.
    pub fn default_browser(&self) -> Option<&Browser> {
        let id = self.default.as_deref()?;
        self.browsers.iter().find(|browser| browser.id == id)
    }

    /// The browsers other than the default, most recently used through web
    /// search first (`last_used` answers in seconds, or None if never),
    /// then the never-used ones by name.
    pub fn others_by_use(&self, last_used: impl Fn(&str) -> Option<u64>) -> Vec<&Browser> {
        let mut others: Vec<(&Browser, Option<u64>)> = self
            .browsers
            .iter()
            .filter(|browser| self.default.as_deref() != Some(browser.id.as_str()))
            .map(|browser| (browser, last_used(&browser.id)))
            .collect();
        others.sort_by(|(left, left_used), (right, right_used)| {
            right_used
                .cmp(left_used)
                .then_with(|| name_order(&left.name, &right.name))
                .then_with(|| left.id.cmp(&right.id))
        });
        others.into_iter().map(|(browser, _)| browser).collect()
    }
}

/// Alphabetical, ignoring case.
fn name_order(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

/// Characters that could disguise the name (`scripts::is_deceptive`:
/// control and format characters such as bidi overrides, and line and
/// paragraph separators) dropped, surrounding spaces trimmed, at most
/// `MAX_NAME_CHARS` characters.
fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|&c| !is_deceptive(c))
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME_CHARS)
        .collect()
}

/// Whether the system can open a URL with its default handler
/// (`platform::open_url`), for a web search whose default browser is
/// unknown.
pub const SYSTEM_DEFAULT_AVAILABLE: bool = cfg!(any(target_os = "macos", windows));

// `discover()`: the browsers installed now. Blocking: reads Launch Services
// (macOS) or the registry (Windows). Other platforms have none.
#[cfg(target_os = "macos")]
pub use macos::discover;
#[cfg(windows)]
pub use windows::discover;

#[cfg(not(any(target_os = "macos", windows)))]
pub fn discover() -> Discovery {
    Discovery::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(id: &str, name: &str) -> Browser {
        Browser {
            id: id.into(),
            name: name.into(),
            app: PathBuf::from(format!("/Applications/{name}.app")),
            icon: None,
        }
    }

    fn sample() -> Discovery {
        Discovery::tidy(
            vec![
                browser("org.mozilla.firefox", "Firefox"),
                browser("com.apple.Safari", "Safari"),
                browser("com.google.Chrome", "Google Chrome"),
                browser("company.thebrowser.dia", "dia"),
                browser("com.brave.Browser", "Brave Browser"),
            ],
            Some("com.apple.Safari".into()),
        )
    }

    fn names(browsers: &[&Browser]) -> Vec<String> {
        browsers
            .iter()
            .map(|browser| browser.name.clone())
            .collect()
    }

    #[test]
    fn the_default_comes_first_then_recent_use_then_names() {
        let found = sample();
        assert_eq!(found.default_browser().unwrap().name, "Safari");
        // Never used: by name, ignoring case.
        assert_eq!(
            names(&found.others_by_use(|_| None)),
            ["Brave Browser", "dia", "Firefox", "Google Chrome"]
        );
        // Used ones first, most recent first; the rest by name.
        let used = |id: &str| match id {
            "org.mozilla.firefox" => Some(100),
            "com.google.Chrome" => Some(200),
            // The default's own use does not move it.
            "com.apple.Safari" => Some(900),
            _ => None,
        };
        assert_eq!(
            names(&found.others_by_use(used)),
            ["Google Chrome", "Firefox", "Brave Browser", "dia"]
        );
        // Equal use times fall back to the name.
        assert_eq!(
            names(&found.others_by_use(|_| Some(5))),
            ["Brave Browser", "dia", "Firefox", "Google Chrome"]
        );
    }

    #[test]
    fn without_a_known_default_every_browser_is_ordered_by_use() {
        let found = Discovery::tidy(sample().browsers, Some("com.example.gone".into()));
        assert_eq!(found.default, None, "a default not in the list is dropped");
        assert!(found.default_browser().is_none());
        assert_eq!(found.others_by_use(|_| None).len(), 5);
        assert_eq!(found.others_by_use(|_| None)[0].name, "Brave Browser");
    }

    #[test]
    fn tidy_drops_unusable_and_repeated_entries() {
        let found = Discovery::tidy(
            vec![
                browser("com.apple.Safari", "Safari"),
                browser("com.apple.Safari", "Safari copy"),
                browser("", "No id"),
                browser("com.example.blank", "  "),
                browser("com.example.ctl", "Bad\u{7}Name"),
                browser("com.example.bidi", "\u{202e}Evil\u{200b} Browser\u{2028}"),
                browser("com.example.only-marks", "\u{202e}\u{200f}"),
                browser("com.example.\u{202e}id", "Hidden id"),
                browser("com.example.long", &"x".repeat(MAX_NAME_CHARS + 10)),
            ],
            None,
        );
        let ids: Vec<&str> = found.browsers.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "com.apple.Safari",
                "com.example.ctl",
                "com.example.bidi",
                "com.example.long"
            ]
        );
        assert_eq!(found.browsers[0].name, "Safari");
        assert_eq!(found.browsers[1].name, "BadName");
        assert_eq!(found.browsers[2].name, "Evil Browser");
        assert_eq!(found.browsers[3].name.chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn tidy_keeps_the_default_when_there_are_too_many() {
        let mut many: Vec<Browser> = (0..MAX_BROWSERS + 4)
            .map(|index| browser(&format!("com.example.b{index}"), &format!("B{index}")))
            .collect();
        many.push(browser("com.apple.Safari", "Safari"));
        let found = Discovery::tidy(many, Some("com.apple.Safari".into()));
        assert_eq!(found.browsers.len(), MAX_BROWSERS);
        assert_eq!(found.default_browser().unwrap().name, "Safari");
    }
}
