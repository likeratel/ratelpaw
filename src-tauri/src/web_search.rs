//! The web search setting (`Settings.webSearch` in `CONTRACT.md`): which
//! search engine the panel's web search items use, or none.
//!
//! The panel offers web search items for every typed query, but nothing is
//! sent anywhere until the user runs one: the URL is opened in a browser
//! then, and only then. A custom engine is a URL template held to the
//! quicklink rules (`quicklink::validate_template`: `{query}` can never
//! change where the link leads, and the query is encoded the same way),
//! limited to `http` and `https`, and it must contain `{query}`.

use serde::{Deserialize, Serialize};

use crate::quicklink::{self, QUERY_PLACEHOLDER};

pub const GOOGLE_TEMPLATE: &str = "https://www.google.com/search?q={query}";
pub const NAVER_TEMPLATE: &str = "https://search.naver.com/search.naver?query={query}";
pub const DUCKDUCKGO_TEMPLATE: &str = "https://duckduckgo.com/?q={query}";
pub const BING_TEMPLATE: &str = "https://www.bing.com/search?q={query}";
const WEB_PREFIXES: [&str; 2] = ["http://", "https://"];

/// Which engine the web search items use.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchEngine {
    #[default]
    Google,
    Naver,
    DuckDuckGo,
    Bing,
    /// `WebSearchSettings::custom_url`.
    Custom,
    /// No web search items.
    Off,
}

/// `Settings.webSearch`. Added after 0.1.0; a file without it, or without
/// one of its fields, gets the defaults (Google).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct WebSearchSettings {
    pub engine: SearchEngine,
    /// The custom engine's template. Kept while another engine is chosen,
    /// so switching back restores it; only checked as a template while
    /// `engine` is `custom`.
    pub custom_url: String,
}

impl WebSearchSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.custom_url.chars().count() > quicklink::MAX_URL_CHARS
            || self.custom_url.chars().any(char::is_control)
        {
            return Err(format!(
                "webSearch.customUrl must be at most {} characters without control characters.",
                quicklink::MAX_URL_CHARS
            ));
        }
        if self.engine == SearchEngine::Custom {
            validate_template(&self.custom_url)
                .map_err(|reason| format!("webSearch.customUrl: {reason}"))?;
        }
        Ok(())
    }

    /// The URL template in use, or None when web search is off.
    pub fn template(&self) -> Option<&str> {
        match self.engine {
            SearchEngine::Google => Some(GOOGLE_TEMPLATE),
            SearchEngine::Naver => Some(NAVER_TEMPLATE),
            SearchEngine::DuckDuckGo => Some(DUCKDUCKGO_TEMPLATE),
            SearchEngine::Bing => Some(BING_TEMPLATE),
            SearchEngine::Custom => Some(self.custom_url.as_str()),
            SearchEngine::Off => None,
        }
    }

    /// The engine's name as the panel shows it under an item: the
    /// engine's name, or a custom template's host.
    pub fn label(&self) -> Option<String> {
        let name = match self.engine {
            SearchEngine::Google => "Google",
            SearchEngine::Naver => "Naver",
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Bing => "Bing",
            SearchEngine::Custom => return template_host(&self.custom_url),
            SearchEngine::Off => return None,
        };
        Some(name.to_owned())
    }
}

/// A custom engine: a quicklink template that starts with `http://` or
/// `https://` and contains `{query}`.
pub fn validate_template(template: &str) -> Result<(), String> {
    let web = WEB_PREFIXES.iter().any(|prefix| {
        template
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    });
    if !web {
        return Err("A search engine URL must start with http:// or https://.".into());
    }
    if !template.contains(QUERY_PLACEHOLDER) {
        return Err("A search engine URL must contain {query}.".into());
    }
    quicklink::validate_template(template)
}

/// The host a template leads to, as the parser writes it.
fn template_host(template: &str) -> Option<String> {
    let filled = template.replace(QUERY_PLACEHOLDER, "q");
    url::Url::parse(&filled).ok()?.host_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(engine: SearchEngine, custom_url: &str) -> WebSearchSettings {
        WebSearchSettings {
            engine,
            custom_url: custom_url.into(),
        }
    }

    #[test]
    fn defaults_to_google_and_serializes_in_camel_case() {
        let defaults = WebSearchSettings::default();
        assert_eq!(defaults.engine, SearchEngine::Google);
        assert_eq!(
            serde_json::to_value(&defaults).unwrap(),
            serde_json::json!({ "engine": "google", "customUrl": "" })
        );
        for (engine, text) in [
            (SearchEngine::Naver, "naver"),
            (SearchEngine::DuckDuckGo, "duckDuckGo"),
            (SearchEngine::Bing, "bing"),
            (SearchEngine::Custom, "custom"),
            (SearchEngine::Off, "off"),
        ] {
            assert_eq!(serde_json::to_value(engine).unwrap(), text);
        }
        let partial: WebSearchSettings =
            serde_json::from_value(serde_json::json!({ "engine": "bing" })).unwrap();
        assert_eq!(partial, settings(SearchEngine::Bing, ""));
        assert!(serde_json::from_value::<WebSearchSettings>(
            serde_json::json!({ "engine": "yahoo" })
        )
        .is_err());
        assert!(serde_json::from_value::<WebSearchSettings>(
            serde_json::json!({ "engine": "google", "region": "kr" })
        )
        .is_err());
    }

    #[test]
    fn builds_each_engines_url_with_the_quicklink_encoder() {
        let cases = [
            (
                SearchEngine::Google,
                "https://www.google.com/search?q=%ED%95%9C%EA%B8%80%20rust",
            ),
            (
                SearchEngine::Naver,
                "https://search.naver.com/search.naver?query=%ED%95%9C%EA%B8%80%20rust",
            ),
            (
                SearchEngine::DuckDuckGo,
                "https://duckduckgo.com/?q=%ED%95%9C%EA%B8%80%20rust",
            ),
            (
                SearchEngine::Bing,
                "https://www.bing.com/search?q=%ED%95%9C%EA%B8%80%20rust",
            ),
        ];
        for (engine, expected) in cases {
            let template = settings(engine, "").template().unwrap().to_owned();
            assert_eq!(
                quicklink::build_url(&template, Some("한글 rust")).unwrap(),
                expected,
                "{engine:?}"
            );
        }
        let google = GOOGLE_TEMPLATE;
        for (query, encoded) in [
            ("a & b", "a%20%26%20b"),
            ("c#", "c%23"),
            ("a/b", "a%2Fb"),
            ("🦡 ratel", "%F0%9F%A6%A1%20ratel"),
            ("q=1&r=2", "q%3D1%26r%3D2"),
            ("50%", "50%25"),
        ] {
            assert_eq!(
                quicklink::build_url(google, Some(query)).unwrap(),
                format!("https://www.google.com/search?q={encoded}"),
                "{query}"
            );
        }
        assert_eq!(settings(SearchEngine::Off, "").template(), None);
        let custom = settings(SearchEngine::Custom, "https://example.com/find/{query}");
        assert_eq!(
            quicklink::build_url(custom.template().unwrap(), Some("a b")).unwrap(),
            "https://example.com/find/a%20b"
        );
    }

    #[test]
    fn labels_name_the_engine_or_the_custom_host() {
        assert_eq!(
            settings(SearchEngine::Google, "").label().as_deref(),
            Some("Google")
        );
        assert_eq!(
            settings(
                SearchEngine::Custom,
                "https://Search.Example.com/?q={query}"
            )
            .label()
            .as_deref(),
            Some("search.example.com")
        );
        assert_eq!(settings(SearchEngine::Off, "").label(), None);
    }

    #[test]
    fn a_custom_template_follows_the_quicklink_rules() {
        for ok in [
            "https://example.com/search?q={query}",
            "HTTP://example.com/{query}",
            "https://example.com/#{query}",
        ] {
            assert!(validate_template(ok).is_ok(), "{ok}");
            assert!(
                settings(SearchEngine::Custom, ok).validate().is_ok(),
                "{ok}"
            );
        }
        for refused in [
            "",
            "https://example.com/search",
            "mailto:{query}",
            "javascript:alert({query})",
            "file:///{query}",
            "https://{query}.example.com/",
            "https://example.com{query}",
            "https://user:{query}@example.com/",
            "https://example.com/?q={query} x",
            "//example.com/?q={query}",
        ] {
            assert!(validate_template(refused).is_err(), "{refused:?}");
            assert!(
                settings(SearchEngine::Custom, refused).validate().is_err(),
                "{refused:?}"
            );
        }
    }

    #[test]
    fn a_custom_url_is_kept_but_not_checked_while_another_engine_is_chosen() {
        assert!(settings(SearchEngine::Google, "half-typed")
            .validate()
            .is_ok());
        assert!(settings(SearchEngine::Off, "").validate().is_ok());
        assert!(settings(SearchEngine::Google, "a\nb").validate().is_err());
        let long = "x".repeat(quicklink::MAX_URL_CHARS + 1);
        assert!(settings(SearchEngine::Google, &long).validate().is_err());
    }
}
