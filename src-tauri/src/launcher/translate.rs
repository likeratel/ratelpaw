//! Translation on a website (`translate:<key>`).
//!
//! `tr <text>` or `번역 <text>` (also `ㅅㄱ <text>`, `tr` typed with the
//! Korean layout on) offers one row that opens the text on the translation
//! site chosen in Settings (`translator`). Nothing is sent while the user
//! types; the site is opened in the default browser only when the row runs.
//!
//! A user's quicklink with `{query}` and the keyword `tr` or `번역` wins:
//! the user chose that keyword, so the translation row is not offered for
//! it. `ㅅㄱ` stays translation's: quicklink keywords are matched without
//! layout conversion, so a link named `tr` does not answer it.
//!
//! As with web search, the URL is built when the row is shown and bound to
//! its key (a hash of the URL), so running it opens exactly that page and
//! the UI never sends a URL. A run is not counted for ranking: the key is
//! derived from the text, which must not end up in `usage.json`.

use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use sha2::{Digest, Sha256};

use super::{
    action::Action, hangul, matcher, quicklinks::Quicklinks, web::Targets, Candidate, Locale,
    Provider, Query, ResultKind,
};
use crate::translator::Translator;

pub const PROVIDER_ID: &str = "translate";
/// The keywords before the text, compared after `matcher::normalize`.
const KEYWORDS: [&str; 2] = ["tr", "번역"];
/// The row's score: like a quicklink filled in by its keyword, just below
/// an exact title.
const KEYWORD_SCORE: matcher::Score = matcher::EXACT - 1;
/// Hex digits of the key: 64 bits of the hash.
const KEY_HEX_DIGITS: usize = 16;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Translate {
    translator: RwLock<Translator>,
    targets: Mutex<Targets<String>>,
    /// The user's quicklinks, whose keywords win over the translation's.
    quicklinks: Option<Arc<Quicklinks>>,
}

impl Translate {
    pub fn new(translator: Translator) -> Self {
        Self {
            translator: RwLock::new(translator),
            targets: Mutex::new(Targets::new()),
            quicklinks: None,
        }
    }

    /// Leaves the keywords that `quicklinks` claim to them.
    pub fn yielding_to(self, quicklinks: Arc<Quicklinks>) -> Self {
        Self {
            quicklinks: Some(quicklinks),
            ..self
        }
    }

    /// Whether a user's quicklink takes the keyword as typed. Only that
    /// keyword: quicklinks match keywords without layout conversion, so a
    /// link named `tr` does not answer `ㅅㄱ`, and translation still does.
    fn taken(&self, request: &Request<'_>) -> bool {
        self.quicklinks
            .as_ref()
            .is_some_and(|links| links.claims_keyword(request.typed))
    }

    /// The settings changed.
    pub fn set_translator(&self, translator: Translator) {
        *self
            .translator
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = translator;
    }

    fn translator(&self) -> Translator {
        *self
            .translator
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A query that asks for a translation.
struct Request<'a> {
    /// The keyword as typed (`tr`, `번역` or `ㅅㄱ`).
    typed: &'a str,
    text: &'a str,
}

/// The keyword and the text after it (`tr hello` → `hello`), or None when
/// the query does not start with a keyword or has no text after it.
fn request(raw: &str) -> Option<Request<'_>> {
    let (head, rest) = raw.split_once(char::is_whitespace)?;
    let rest = rest.trim();
    if rest.is_empty() || rest.chars().any(char::is_control) {
        return None;
    }
    let normalized = matcher::normalize(head);
    let is_keyword =
        KEYWORDS.contains(&normalized.as_str()) || hangul::to_qwerty(&normalized) == KEYWORDS[0];
    is_keyword.then_some(Request {
        typed: head,
        text: rest,
    })
}

fn title(text: &str, locale: Locale) -> String {
    match locale {
        Locale::En => format!("Translate: {text}"),
        Locale::Ko => format!("번역: {text}"),
    }
}

fn key(url: &str) -> String {
    Sha256::digest(url.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()[..KEY_HEX_DIGITS]
        .to_owned()
}

impl Provider for Translate {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        let Some(request) = request(&query.raw).filter(|request| !self.taken(request)) else {
            return Vec::new();
        };
        let text = request.text;
        let translator = self.translator();
        let url = match translator.url(text) {
            Ok(url) => url,
            Err(reason) => {
                log::warn!("No translation row: {reason}");
                return Vec::new();
            }
        };
        let key = key(&url);
        lock(&self.targets).bind(&key, url);
        vec![Candidate {
            key,
            title: title(text, query.locale),
            subtitle: Some(translator.subtitle(text, query.locale)),
            kind: ResultKind::Translate,
            icon: None,
            revealable: false,
            argument: None,
            score: KEYWORD_SCORE,
        }]
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        lock(&self.targets).get(key).cloned().map(Action::OpenUrl)
    }

    fn counts_use(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_to_translate(raw: &str) -> Option<&str> {
        request(raw).map(|request| request.text)
    }

    #[test]
    fn the_keyword_comes_first_and_text_follows() {
        assert_eq!(text_to_translate("tr hello world"), Some("hello world"));
        assert_eq!(text_to_translate("TR  hello "), Some("hello"));
        assert_eq!(text_to_translate("번역 안녕하세요"), Some("안녕하세요"));
        // `tr` typed with the Korean layout on.
        assert_eq!(text_to_translate("ㅅㄱ hello"), Some("hello"));
        for nothing in [
            "tr",
            "tr ",
            "번역",
            "translate hello",
            "trx hello",
            "hello tr",
            "tr a\tb",
        ] {
            assert_eq!(text_to_translate(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn offers_one_row_that_opens_the_site() {
        let translate = Translate::new(Translator::Google);
        let found = translate.search(&Query::new("tr good morning", Locale::Ko));
        assert_eq!(found.len(), 1);
        let row = &found[0];
        assert_eq!(row.title, "번역: good morning");
        assert_eq!(
            row.subtitle.as_deref(),
            Some("Google 번역 · 언어 감지 → 한국어")
        );
        assert_eq!(row.kind, ResultKind::Translate);
        assert_eq!(row.score, KEYWORD_SCORE);
        assert_eq!(
            translate.resolve(&row.key),
            Some(Action::OpenUrl(
                "https://translate.google.com/?sl=auto&tl=ko&text=good%20morning&op=translate"
                    .into()
            ))
        );
        assert!(translate
            .search(&Query::new("good morning", Locale::Ko))
            .is_empty());
        assert!(translate.search(&Query::new("tr", Locale::En)).is_empty());
        assert_eq!(translate.resolve("0123456789abcdef"), None);
    }

    #[test]
    fn follows_the_site_chosen_in_settings() {
        let translate = Translate::new(Translator::Google);
        translate.set_translator(Translator::Papago);
        let found = translate.search(&Query::new("번역 안녕", Locale::En));
        assert_eq!(found[0].title, "Translate: 안녕");
        assert_eq!(
            found[0].subtitle.as_deref(),
            Some("Papago · Korean → English")
        );
        assert_eq!(
            translate.resolve(&found[0].key),
            Some(Action::OpenUrl(
                "https://papago.naver.com/?sk=auto&tk=en&st=%EC%95%88%EB%85%95".into()
            ))
        );
        // A row shown earlier keeps opening what it showed.
        translate.set_translator(Translator::Deepl);
        let deepl = translate.search(&Query::new("번역 안녕", Locale::En));
        assert_ne!(deepl[0].key, found[0].key);
        assert_eq!(
            translate.resolve(&deepl[0].key),
            Some(Action::OpenUrl(
                "https://www.deepl.com/translator#ko/en/%EC%95%88%EB%85%95".into()
            ))
        );
    }

    #[test]
    fn a_users_quicklink_with_the_keyword_wins() {
        let link = |id: &str, keyword: &str, url: &str| crate::quicklink::Quicklink {
            id: id.into(),
            name: format!("Link {id}"),
            url: url.into(),
            keyword: Some(keyword.into()),
        };
        let quicklinks = Arc::new(Quicklinks::new(vec![
            link("mine", "TR", "https://example.com/t?q={query}"),
            // Without {query} the keyword fills nothing in: no conflict.
            link("plain", "번역", "https://example.com/plain"),
        ]));
        let translate = Translate::new(Translator::Google).yielding_to(Arc::clone(&quicklinks));
        for taken in ["tr hello", "Tr hello"] {
            assert!(
                translate.search(&Query::new(taken, Locale::En)).is_empty(),
                "{taken}"
            );
        }
        assert_eq!(
            translate
                .search(&Query::new("번역 hello", Locale::En))
                .len(),
            1
        );
        // The quicklink does not answer `ㅅㄱ`, so translation still does.
        assert_eq!(
            translate
                .search(&Query::new("ㅅㄱ hello", Locale::En))
                .len(),
            1
        );
        quicklinks.replace(Vec::new());
        assert_eq!(
            translate.search(&Query::new("tr hello", Locale::En)).len(),
            1
        );
    }

    #[test]
    fn a_run_is_not_counted() {
        assert!(!Translate::new(Translator::Google).counts_use());
    }
}
