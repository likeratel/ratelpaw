//! The translation setting (`Settings.translator` in `CONTRACT.md`) and the
//! translation sites' URLs.
//!
//! Typing `tr <text>` or `번역 <text>` in the launcher offers to open the
//! text on a translation website. Nothing is sent while the user types; the
//! URL is opened in the default browser only when the row is run. The
//! direction is guessed from the text: Hangul is translated into English,
//! anything else into Korean.

use serde::{Deserialize, Serialize};

use crate::{
    launcher::{hangul, Locale},
    quicklink,
};

/// Which website translates. Added after 0.1.0; files without it get Google.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Translator {
    #[default]
    Google,
    Papago,
    Deepl,
}

/// A language the sites are asked to translate from or into.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Language {
    /// The site detects the language itself.
    Detect,
    English,
    Korean,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::Detect => "auto",
            Self::English => "en",
            Self::Korean => "ko",
        }
    }

    fn name(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Detect, Locale::En) => "Detect language",
            (Self::Detect, Locale::Ko) => "언어 감지",
            (Self::English, Locale::En) => "English",
            (Self::English, Locale::Ko) => "영어",
            (Self::Korean, Locale::En) => "Korean",
            (Self::Korean, Locale::Ko) => "한국어",
        }
    }
}

/// From what into what a text is translated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Direction {
    pub source: Language,
    pub target: Language,
}

impl Translator {
    /// The direction for `text` on this site: Hangul into English, anything
    /// else into Korean. Google and Papago detect the source language; the
    /// DeepL link names one, so it is guessed (Korean for Hangul, English
    /// otherwise).
    pub fn direction(self, text: &str) -> Direction {
        let korean = hangul::contains_hangul(text);
        let target = if korean {
            Language::English
        } else {
            Language::Korean
        };
        let source = match (self, korean) {
            (Self::Deepl, true) => Language::Korean,
            (Self::Deepl, false) => Language::English,
            _ => Language::Detect,
        };
        Direction { source, target }
    }

    /// The page that translates `text`, checked like a quicklink's URL. The
    /// text is percent-encoded as a URL component, so `/`, `#`, `&` and
    /// spaces stay part of the text (DeepL's text sits in the fragment,
    /// after `#<from>/<to>/`).
    pub fn url(self, text: &str) -> Result<String, String> {
        let Direction { source, target } = self.direction(text);
        let text = quicklink::encode_component(text);
        let url = match self {
            Self::Google => format!(
                "https://translate.google.com/?sl={}&tl={}&text={text}&op=translate",
                source.code(),
                target.code()
            ),
            Self::Papago => format!(
                "https://papago.naver.com/?sk={}&tk={}&st={text}",
                source.code(),
                target.code()
            ),
            Self::Deepl => format!(
                "https://www.deepl.com/translator#{}/{}/{text}",
                source.code(),
                target.code()
            ),
        };
        if url.len() > quicklink::MAX_OPENED_URL_BYTES {
            return Err("The text is too long to translate.".into());
        }
        quicklink::checked_url(&url)
    }

    /// The site's name as the panel shows it.
    pub fn name(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Google, Locale::En) => "Google Translate",
            (Self::Google, Locale::Ko) => "Google 번역",
            (Self::Papago, _) => "Papago",
            (Self::Deepl, _) => "DeepL",
        }
    }

    /// "Google 번역 · 한국어 → 영어": the site and the direction for `text`.
    /// Hangul is named as the source even where the site detects it.
    pub fn subtitle(self, text: &str, locale: Locale) -> String {
        let Direction { source, target } = self.direction(text);
        let source = if source == Language::Detect && hangul::contains_hangul(text) {
            Language::Korean
        } else {
            source
        };
        format!(
            "{} · {} → {}",
            self.name(locale),
            source.name(locale),
            target.name(locale)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hangul_goes_into_english_and_anything_else_into_korean() {
        for translator in [Translator::Google, Translator::Papago] {
            assert_eq!(
                translator.direction("안녕하세요"),
                Direction {
                    source: Language::Detect,
                    target: Language::English
                }
            );
            assert_eq!(
                translator.direction("hello"),
                Direction {
                    source: Language::Detect,
                    target: Language::Korean
                }
            );
        }
        assert_eq!(
            Translator::Deepl.direction("good 아침"),
            Direction {
                source: Language::Korean,
                target: Language::English
            }
        );
        assert_eq!(
            Translator::Deepl.direction("bonjour"),
            Direction {
                source: Language::English,
                target: Language::Korean
            }
        );
    }

    #[test]
    fn builds_each_sites_url() {
        assert_eq!(
            Translator::Google.url("hello world").unwrap(),
            "https://translate.google.com/?sl=auto&tl=ko&text=hello%20world&op=translate"
        );
        assert_eq!(
            Translator::Papago.url("안녕").unwrap(),
            "https://papago.naver.com/?sk=auto&tk=en&st=%EC%95%88%EB%85%95"
        );
        assert_eq!(
            Translator::Deepl.url("hello").unwrap(),
            "https://www.deepl.com/translator#en/ko/hello"
        );
        assert_eq!(
            Translator::Deepl.url("안녕").unwrap(),
            "https://www.deepl.com/translator#ko/en/%EC%95%88%EB%85%95"
        );
    }

    #[test]
    fn special_characters_stay_part_of_the_text() {
        let text = "a/b #c &d=e ?f";
        let encoded = "a%2Fb%20%23c%20%26d%3De%20%3Ff";
        assert_eq!(
            Translator::Google.url(text).unwrap(),
            format!("https://translate.google.com/?sl=auto&tl=ko&text={encoded}&op=translate")
        );
        assert_eq!(
            Translator::Papago.url(text).unwrap(),
            format!("https://papago.naver.com/?sk=auto&tk=ko&st={encoded}")
        );
        // In DeepL's fragment a `/` would end the text: it is encoded too.
        assert_eq!(
            Translator::Deepl.url(text).unwrap(),
            format!("https://www.deepl.com/translator#en/ko/{encoded}")
        );
        for translator in [Translator::Google, Translator::Papago, Translator::Deepl] {
            let url = url::Url::parse(&translator.url(text).unwrap()).unwrap();
            assert!(
                ["translate.google.com", "papago.naver.com", "www.deepl.com"]
                    .contains(&url.host_str().unwrap()),
                "{url}"
            );
        }
    }

    #[test]
    fn subtitles_name_the_site_and_the_direction() {
        assert_eq!(
            Translator::Google.subtitle("안녕", Locale::Ko),
            "Google 번역 · 한국어 → 영어"
        );
        assert_eq!(
            Translator::Google.subtitle("hello", Locale::En),
            "Google Translate · Detect language → Korean"
        );
        assert_eq!(
            Translator::Deepl.subtitle("안녕", Locale::Ko),
            "DeepL · 한국어 → 영어"
        );
        assert_eq!(
            Translator::Papago.subtitle("hi", Locale::En),
            "Papago · Detect language → Korean"
        );
    }

    #[test]
    fn serializes_by_name() {
        for (translator, name) in [
            (Translator::Google, "google"),
            (Translator::Papago, "papago"),
            (Translator::Deepl, "deepl"),
        ] {
            assert_eq!(serde_json::to_value(translator).unwrap(), name);
            assert_eq!(
                serde_json::from_value::<Translator>(serde_json::json!(name)).unwrap(),
                translator
            );
        }
        assert!(serde_json::from_value::<Translator>(serde_json::json!("bing")).is_err());
    }
}
