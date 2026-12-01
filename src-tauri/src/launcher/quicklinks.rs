//! Quicklinks as a provider (`quicklink:<id>`).
//!
//! Found by name or keyword like other commands. Typing a link's keyword,
//! a space and a query (`g rust`) offers that link with the query already
//! filled in: Enter opens it at once. Only links with `{query}` work this
//! way; the keyword alone (`g`) finds the link like any other word.
//!
//! The filled-in link ranks just below an exact title match, so a keyword
//! never pushes aside a command, app or file named exactly what was typed
//! (usage still lifts what the user runs often). A query holding a control
//! character (a tab) has no filled-in form: the core would refuse it as an
//! argument anyway.

use std::sync::{Arc, RwLock};

use super::{
    action::Action, matcher, Candidate, Locale, Provider, Query, ResultArgument, ResultKind,
};
use crate::quicklink::Quicklink;

pub const PROVIDER_ID: &str = "quicklink";

const PLACEHOLDER_EN: &str = "Query";
const PLACEHOLDER_KO: &str = "검색어";
/// The score of a link filled in by its keyword: below an exact title.
const KEYWORD_SCORE: matcher::Score = matcher::EXACT - 1;
const _: () = assert!(KEYWORD_SCORE < matcher::EXACT && KEYWORD_SCORE > matcher::PREFIX);

#[derive(Default)]
pub struct Quicklinks {
    links: RwLock<Arc<Vec<Quicklink>>>,
}

impl Quicklinks {
    pub fn new(links: Vec<Quicklink>) -> Self {
        Self {
            links: RwLock::new(Arc::new(links)),
        }
    }

    /// The settings changed.
    pub fn replace(&self, links: Vec<Quicklink>) {
        *self
            .links
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(links);
    }

    /// Whether a link with `{query}` answers to `keyword` (compared like
    /// the typed keyword: `matcher::normalize`), so `keyword <text>` fills
    /// it in.
    pub fn claims_keyword(&self, keyword: &str) -> bool {
        let keyword = matcher::normalize(keyword);
        self.snapshot().iter().any(|link| {
            link.needs_query()
                && link
                    .keyword
                    .as_deref()
                    .is_some_and(|own| matcher::normalize(own) == keyword)
        })
    }

    fn snapshot(&self) -> Arc<Vec<Quicklink>> {
        Arc::clone(
            &self
                .links
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

fn placeholder(locale: Locale) -> String {
    match locale {
        Locale::En => PLACEHOLDER_EN,
        Locale::Ko => PLACEHOLDER_KO,
    }
    .to_owned()
}

/// `("g", "rust lang")` for `g rust lang`: a first word, a space, and more.
fn keyword_and_query(raw: &str) -> Option<(&str, &str)> {
    let (head, rest) = raw.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let usable = !head.is_empty() && !rest.is_empty() && !rest.chars().any(char::is_control);
    usable.then_some((head, rest))
}

fn candidate(
    link: &Quicklink,
    locale: Locale,
    value: Option<&str>,
    score: matcher::Score,
) -> Candidate {
    Candidate {
        key: link.id.clone(),
        title: link.name.clone(),
        subtitle: Some(link.url.clone()),
        kind: ResultKind::Quicklink,
        icon: None,
        revealable: false,
        argument: link.needs_query().then(|| ResultArgument {
            placeholder: placeholder(locale),
            required: true,
            value: value.map(str::to_owned),
        }),
        score,
    }
}

impl Provider for Quicklinks {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.text.is_empty() {
            return Vec::new();
        }
        let links = self.snapshot();
        let prefixed = keyword_and_query(&query.raw).and_then(|(head, rest)| {
            let head = matcher::normalize(head);
            links
                .iter()
                .find(|link| {
                    link.needs_query()
                        && link
                            .keyword
                            .as_deref()
                            .is_some_and(|keyword| matcher::normalize(keyword) == head)
                })
                .map(|link| (link, rest))
        });
        let mut found: Vec<Candidate> = prefixed
            .iter()
            .map(|(link, rest)| candidate(link, query.locale, Some(rest), KEYWORD_SCORE))
            .collect();
        found.extend(links.iter().filter_map(|link| {
            if prefixed.is_some_and(|(chosen, _)| chosen.id == link.id) {
                return None;
            }
            let names = std::iter::once(link.name.as_str()).chain(link.keyword.as_deref());
            let score = query.pattern.best_score(names)?;
            Some(candidate(link, query.locale, None, score))
        }));
        found
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        self.snapshot()
            .iter()
            .find(|link| link.id == key)
            .map(|link| Action::Quicklink {
                name: link.name.clone(),
                template: link.url.clone(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links() -> Quicklinks {
        Quicklinks::new(vec![
            Quicklink {
                id: "google".into(),
                name: "Google Search".into(),
                url: "https://www.google.com/search?q={query}".into(),
                keyword: Some("g".into()),
            },
            Quicklink {
                id: "gh".into(),
                name: "GitHub".into(),
                url: "https://github.com".into(),
                keyword: Some("gh".into()),
            },
        ])
    }

    fn search(query: &str) -> Vec<Candidate> {
        links().search(&Query::new(query, Locale::En))
    }

    #[test]
    fn found_by_name_or_keyword() {
        let found = search("google");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key, "google");
        assert_eq!(found[0].kind, ResultKind::Quicklink);
        assert_eq!(
            found[0].argument,
            Some(ResultArgument {
                placeholder: PLACEHOLDER_EN.into(),
                required: true,
                value: None
            })
        );
        let github = search("github");
        assert_eq!(github.len(), 1);
        assert_eq!(github[0].key, "gh");
        assert_eq!(github[0].argument, None, "no {{query}}: opens as it is");
        let by_keyword = search("gh");
        let best = by_keyword.iter().max_by_key(|c| c.score).unwrap();
        assert_eq!(best.key, "gh");
        assert!(search("").is_empty());
    }

    #[test]
    fn a_keyword_and_a_query_fill_in_the_argument() {
        let found = search("g Rust Lang");
        assert_eq!(found[0].key, "google");
        assert_eq!(found[0].score, KEYWORD_SCORE);
        let argument = found[0].argument.as_ref().unwrap();
        // As typed, not lower-cased.
        assert_eq!(argument.value.as_deref(), Some("Rust Lang"));
        assert_eq!(found.iter().filter(|c| c.key == "google").count(), 1);
        // The keyword matches in any case; a link without {query} has no
        // prefix form.
        assert_eq!(
            search("G x")[0].argument.as_ref().unwrap().value.as_deref(),
            Some("x")
        );
        assert!(search("gh rust")
            .iter()
            .all(|c| c.argument.as_ref().is_none_or(|a| a.value.is_none())));
        // A query with a control character has no filled-in form.
        assert!(search("g a\tb")
            .iter()
            .all(|c| c.argument.as_ref().is_none_or(|a| a.value.is_none())));
        // A keyword alone is not a prefix form.
        assert!(search("g")
            .iter()
            .all(|c| c.argument.as_ref().is_none_or(|a| a.value.is_none())));
    }

    #[test]
    fn resolves_known_ids_after_a_change() {
        let links = links();
        assert_eq!(
            links.resolve("google"),
            Some(Action::Quicklink {
                name: "Google Search".into(),
                template: "https://www.google.com/search?q={query}".into(),
            })
        );
        links.replace(Vec::new());
        assert_eq!(links.resolve("google"), None);
        assert!(links.search(&Query::new("google", Locale::En)).is_empty());
    }
}
