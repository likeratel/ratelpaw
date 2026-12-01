//! Web search items (`web:<key>`), after every other result.
//!
//! For a non-empty query the provider offers to search the web for it:
//! first with the default browser, then with each other installed browser,
//! most recently used (through these items) first, never-used ones by
//! name. Nothing is sent while the user types; a URL is opened only when
//! an item is run.
//!
//! The URL is built here, when the item is shown, from the query and the
//! engine in use, and bound to the item's key: running the item opens
//! exactly that URL in that browser, whatever the settings or the query
//! are by then, and the UI never sends a URL or a query. The key is a hash
//! of the browser and the URL, so searching the same text again gives the
//! same keys (the panel keeps the selected row when late results arrive)
//! and a different text never reuses one.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, RwLock},
};

use sha2::{Digest, Sha256};

use super::{
    action::Action, icons::IconSource, issued, usage::Usage, Candidate, Locale, Provider, Query,
    ResultKind,
};
use crate::{
    browsers::{self, Browser, Discovery},
    quicklink,
    web_search::WebSearchSettings,
};

pub const PROVIDER_ID: &str = "web";
/// Items shown at most: the default browser and a few others.
pub const MAX_ITEMS: usize = 9;
/// Hex digits of the key: 64 bits of the hash.
const KEY_HEX_DIGITS: usize = 16;
/// Usage ids of browsers (`web:browser/<id>`); never a result key, which is
/// hex only.
const BROWSER_USAGE_PREFIX: &str = "browser/";

type Discover = Box<dyn Fn() -> Discovery + Send + Sync>;

/// What running an item does, fixed when it was shown.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Target {
    url: String,
    browser: Option<Browser>,
}

/// Targets of recently shown items, by key. Bounded like the issued ids,
/// so every key `run_result` can still accept has its target. Also used by
/// the translation provider.
pub(super) struct Targets<T> {
    by_key: HashMap<String, T>,
    order: VecDeque<String>,
}

impl<T> Targets<T> {
    pub(super) fn new() -> Self {
        Self {
            by_key: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// Binds `key`, as the newest (a key shown again is kept longest, as
    /// its issued id is).
    pub(super) fn bind(&mut self, key: &str, target: T) {
        if self.by_key.insert(key.to_owned(), target).is_some() {
            self.order.retain(|other| other != key);
        }
        self.order.push_back(key.to_owned());
        while self.by_key.len() > issued::CAPACITY {
            match self.order.pop_front() {
                Some(oldest) => {
                    self.by_key.remove(&oldest);
                }
                None => break,
            }
        }
    }

    pub(super) fn get(&self, key: &str) -> Option<&T> {
        self.by_key.get(key)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct WebSearch {
    settings: RwLock<WebSearchSettings>,
    found: RwLock<Arc<Discovery>>,
    discover: Discover,
    targets: Mutex<Targets<Target>>,
    usage: Arc<Usage>,
    /// Whether a URL can be opened with the system's default handler, for
    /// the item shown when the default browser is unknown.
    system_default: bool,
}

impl WebSearch {
    pub fn new(
        settings: WebSearchSettings,
        usage: Arc<Usage>,
        discover: Discover,
        system_default: bool,
    ) -> Self {
        Self {
            settings: RwLock::new(settings),
            found: RwLock::new(Arc::new(Discovery::default())),
            discover,
            targets: Mutex::new(Targets::new()),
            usage,
            system_default,
        }
    }

    /// The platform's browsers, found on the index thread (`refresh`).
    pub fn for_platform(settings: WebSearchSettings, usage: Arc<Usage>) -> Self {
        Self::new(
            settings,
            usage,
            Box::new(browsers::discover),
            browsers::SYSTEM_DEFAULT_AVAILABLE,
        )
    }

    /// The settings changed.
    pub fn set_settings(&self, settings: WebSearchSettings) {
        *self
            .settings
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = settings;
    }

    fn settings(&self) -> WebSearchSettings {
        self.settings
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn found(&self) -> Arc<Discovery> {
        Arc::clone(
            &self
                .found
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    /// The browsers to offer, in order. None stands for "the default
    /// browser" when it is not known which one that is.
    fn choices(&self, found: &Discovery) -> Vec<Option<Browser>> {
        let first = match found.default_browser() {
            Some(browser) => Some(Some(browser.clone())),
            None => self.system_default.then_some(None),
        };
        let last_used = |id: &str| self.usage.last_used(&browser_usage_id(id));
        first
            .into_iter()
            .chain(
                found
                    .others_by_use(last_used)
                    .into_iter()
                    .map(|browser| Some(browser.clone())),
            )
            .take(MAX_ITEMS)
            .collect()
    }
}

/// The usage id a browser's use is counted under.
fn browser_usage_id(browser_id: &str) -> String {
    format!("{PROVIDER_ID}:{BROWSER_USAGE_PREFIX}{browser_id}")
}

/// The key of an item: a hash of what it opens.
fn key(target: &Target) -> String {
    let mut hash = Sha256::new();
    hash.update(target.url.as_bytes());
    hash.update([0]);
    if let Some(browser) = &target.browser {
        hash.update(browser.id.as_bytes());
        hash.update([0]);
        hash.update(browser.app.to_string_lossy().as_bytes());
    }
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()[..KEY_HEX_DIGITS]
        .to_owned()
}

fn title(locale: Locale, query: &str, browser: Option<&Browser>) -> String {
    match (locale, browser) {
        (Locale::En, Some(browser)) => format!("Search “{query}” · {}", browser.name),
        (Locale::En, None) => format!("Search “{query}” · Default browser"),
        (Locale::Ko, Some(browser)) => format!("“{query}” 검색 · {}", browser.name),
        (Locale::Ko, None) => format!("“{query}” 검색 · 기본 브라우저"),
    }
}

impl Provider for WebSearch {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.raw.is_empty() {
            return Vec::new();
        }
        let settings = self.settings();
        let (Some(template), Some(label)) = (settings.template(), settings.label()) else {
            return Vec::new();
        };
        let Ok(url) = quicklink::build_url(template, Some(&query.raw)) else {
            return Vec::new();
        };
        let found = self.found();
        let choices = self.choices(&found);
        let mut targets = lock(&self.targets);
        choices
            .into_iter()
            .map(|browser| {
                let target = Target {
                    url: url.clone(),
                    browser,
                };
                let key = key(&target);
                let candidate = Candidate {
                    title: title(query.locale, &query.raw, target.browser.as_ref()),
                    subtitle: Some(label.clone()),
                    kind: ResultKind::Web,
                    icon: target
                        .browser
                        .as_ref()
                        .and_then(|browser| browser.icon.as_deref())
                        .map(super::icons::url),
                    revealable: false,
                    argument: None,
                    score: 0,
                    key: key.clone(),
                };
                targets.bind(&key, target);
                candidate
            })
            .collect()
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        lock(&self.targets)
            .get(key)
            .map(|target| Action::WebSearch {
                url: target.url.clone(),
                browser: target.browser.clone(),
            })
    }

    fn refresh(&self) {
        let found = (self.discover)();
        log::info!(
            "Found {} browsers (default known: {}).",
            found.browsers.len(),
            found.default.is_some()
        );
        *self
            .found
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(found);
    }

    fn trailing(&self) -> bool {
        true
    }

    /// A run counts toward the browser it opened, which orders the items;
    /// a search with the unknown default browser counts nothing.
    fn usage_id(&self, key: &str) -> Option<String> {
        let targets = lock(&self.targets);
        let browser = targets.get(key)?.browser.as_ref()?;
        Some(browser_usage_id(&browser.id))
    }
}

impl IconSource for WebSearch {
    fn path_for_icon(&self, icon: &str) -> Option<PathBuf> {
        self.found()
            .browsers
            .iter()
            .find(|browser| browser.icon.as_deref() == Some(icon))
            .map(|browser| browser.app.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        launcher::{Locale, Registry, SearchScope},
        web_search::SearchEngine,
    };

    fn browser(id: &str, name: &str) -> Browser {
        Browser {
            id: id.into(),
            name: name.into(),
            app: PathBuf::from(format!("/Applications/{name}.app")),
            icon: Some(format!("{:016x}", name.len())),
        }
    }

    fn discovery(default: Option<&str>) -> Discovery {
        Discovery::tidy(
            vec![
                browser("org.mozilla.firefox", "Firefox"),
                browser("com.apple.Safari", "Safari"),
                browser("com.google.Chrome", "Google Chrome"),
            ],
            default.map(Into::into),
        )
    }

    fn web(engine: SearchEngine, found: Discovery, usage: Arc<Usage>) -> Arc<WebSearch> {
        let web = Arc::new(WebSearch::new(
            WebSearchSettings {
                engine,
                custom_url: String::new(),
            },
            usage,
            Box::new(move || found.clone()),
            true,
        ));
        web.refresh();
        web
    }

    fn safari_default() -> Arc<WebSearch> {
        web(
            SearchEngine::Google,
            discovery(Some("com.apple.Safari")),
            Arc::new(Usage::in_memory()),
        )
    }

    fn titles(found: &[Candidate]) -> Vec<String> {
        found.iter().map(|c| c.title.clone()).collect()
    }

    #[test]
    fn offers_the_default_browser_first_then_the_others() {
        let web = safari_default();
        let found = web.search(&Query::new("  Rust 한글 ", Locale::En));
        assert_eq!(
            titles(&found),
            [
                "Search “Rust 한글” · Safari",
                "Search “Rust 한글” · Firefox",
                "Search “Rust 한글” · Google Chrome",
            ]
        );
        assert!(found.iter().all(|c| c.kind == ResultKind::Web));
        assert!(found
            .iter()
            .all(|c| c.subtitle.as_deref() == Some("Google")));
        assert!(found.iter().all(|c| !c.revealable && c.argument.is_none()));
        assert_eq!(
            found[0].icon,
            Some(super::super::icons::url("0000000000000006"))
        );
        let korean = web.search(&Query::new("라텔", Locale::Ko));
        assert_eq!(korean[0].title, "“라텔” 검색 · Safari");
    }

    #[test]
    fn nothing_for_an_empty_query_or_with_web_search_off() {
        let web = safari_default();
        assert!(web.search(&Query::new("", Locale::En)).is_empty());
        assert!(web.search(&Query::new("   ", Locale::En)).is_empty());
        web.set_settings(WebSearchSettings {
            engine: SearchEngine::Off,
            custom_url: String::new(),
        });
        assert!(web.search(&Query::new("rust", Locale::En)).is_empty());
    }

    #[test]
    fn an_unknown_default_is_searched_with_the_system_default() {
        let web = web(
            SearchEngine::Google,
            discovery(None),
            Arc::new(Usage::in_memory()),
        );
        let found = web.search(&Query::new("rust", Locale::En));
        assert_eq!(found[0].title, "Search “rust” · Default browser");
        assert_eq!(found[0].icon, None);
        assert_eq!(found.len(), 4);
        assert_eq!(
            web.resolve(&found[0].key),
            Some(Action::WebSearch {
                url: "https://www.google.com/search?q=rust".into(),
                browser: None,
            })
        );
        assert_eq!(web.usage_id(&found[0].key), None, "no browser to count");
        // Without a system opener (an unsupported platform) and no
        // browsers, there is nothing to offer.
        let none = WebSearch::new(
            WebSearchSettings::default(),
            Arc::new(Usage::in_memory()),
            Box::new(Discovery::default),
            false,
        );
        none.refresh();
        assert!(none.search(&Query::new("rust", Locale::En)).is_empty());
    }

    #[test]
    fn keys_bind_the_query_shown_and_stay_the_same_for_the_same_text() {
        let web = safari_default();
        let first = web.search(&Query::new("rust lang", Locale::En));
        let again = web.search(&Query::new("rust lang", Locale::Ko));
        assert_eq!(first[0].key, again[0].key, "same text, same key");
        let other = web.search(&Query::new("rust", Locale::En));
        assert_ne!(first[0].key, other[0].key);
        assert!(first[0].key.len() == KEY_HEX_DIGITS);
        // The engine changes after the item was shown: the item still
        // opens what it showed.
        web.set_settings(WebSearchSettings {
            engine: SearchEngine::Naver,
            custom_url: String::new(),
        });
        assert_eq!(
            web.resolve(&first[0].key),
            Some(Action::WebSearch {
                url: "https://www.google.com/search?q=rust%20lang".into(),
                browser: Some(browser("com.apple.Safari", "Safari")),
            })
        );
        assert_eq!(
            web.resolve(&first[1].key),
            Some(Action::WebSearch {
                url: "https://www.google.com/search?q=rust%20lang".into(),
                browser: Some(browser("org.mozilla.firefox", "Firefox")),
            })
        );
        assert_eq!(web.resolve("0123456789abcdef"), None);
    }

    #[tokio::test]
    async fn web_items_follow_every_ranked_row_and_count_toward_the_browser() {
        let usage = Arc::new(Usage::in_memory());
        let web = web(
            SearchEngine::Google,
            discovery(Some("com.apple.Safari")),
            Arc::clone(&usage),
        );
        let registry = Registry::with_usage(
            vec![
                Arc::clone(&web) as Arc<dyn Provider>,
                Arc::new(super::super::builtin::BuiltinCommands),
            ],
            Arc::clone(&usage),
        )
        .unwrap();
        let outcome = registry
            .search("quit", Locale::En, 1, SearchScope::Apps)
            .await;
        let kinds: Vec<ResultKind> = outcome.results.iter().map(|r| r.kind).collect();
        assert_eq!(kinds[0], ResultKind::Command, "ranked rows first");
        assert!(kinds[1..].iter().all(|kind| *kind == ResultKind::Web));
        assert_eq!(kinds.len(), 4);
        // Nothing else matches: the web items are the only rows.
        let only = registry
            .search("zzqx", Locale::En, 2, SearchScope::Apps)
            .await
            .results;
        assert_eq!(only.len(), 3);
        assert!(only[0].title.ends_with("· Safari"));
        // An empty query lists the commands only.
        let empty = registry
            .search("", Locale::En, 3, SearchScope::Apps)
            .await
            .results;
        assert!(empty.iter().all(|r| r.kind != ResultKind::Web));
        // Running the Chrome item counts toward Chrome, not the item, and
        // moves Chrome ahead of Firefox.
        let chrome = only
            .iter()
            .find(|r| r.title.ends_with("Google Chrome"))
            .unwrap();
        assert!(matches!(
            registry.resolve(&chrome.id),
            Ok(Action::WebSearch { .. })
        ));
        assert!(registry.record_use(&chrome.id));
        assert!(usage.get(&chrome.id).is_none());
        assert!(usage.last_used("web:browser/com.google.Chrome").is_some());
        let reordered = registry
            .search("zzqx", Locale::En, 4, SearchScope::Apps)
            .await
            .results;
        assert_eq!(
            reordered
                .iter()
                .map(|r| r.title.as_str())
                .collect::<Vec<_>>(),
            [
                "Search “zzqx” · Safari",
                "Search “zzqx” · Google Chrome",
                "Search “zzqx” · Firefox",
            ]
        );
        // A made-up web id is not run.
        assert!(registry.resolve("web:0123456789abcdef").is_err());
    }

    #[test]
    fn serves_icons_of_found_browsers_only() {
        let web = safari_default();
        assert_eq!(
            web.path_for_icon("0000000000000006"),
            Some(PathBuf::from("/Applications/Safari.app"))
        );
        assert_eq!(web.path_for_icon("ffffffffffffffff"), None);
    }

    #[test]
    fn targets_stay_bounded() {
        let mut targets = Targets::new();
        for index in 0..issued::CAPACITY + 5 {
            targets.bind(
                &format!("{index:016x}"),
                Target {
                    url: format!("https://example.com/?q={index}"),
                    browser: None,
                },
            );
        }
        assert_eq!(targets.by_key.len(), issued::CAPACITY);
        assert!(targets.get(&format!("{:016x}", 0)).is_none());
        assert!(targets
            .get(&format!("{:016x}", issued::CAPACITY + 4))
            .is_some());
    }
}
