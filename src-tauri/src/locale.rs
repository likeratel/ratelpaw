//! The language of text the core shows itself (the tray menu, the titles of
//! the settings window and the permission notices, and dialog titles), from `Settings.language`. For
//! "system" it is chosen like the web UI chooses its own: the first
//! preferred language that is Korean or English, else English.

use crate::launcher::Locale;

/// The locale for the user's preferred languages, most preferred first
/// (BCP 47 tags such as `ko-KR` or `en_US`).
pub fn resolve<'a>(languages: impl IntoIterator<Item = &'a str>) -> Locale {
    languages
        .into_iter()
        .find_map(|tag| {
            if is_language(tag, "ko") {
                Some(Locale::Ko)
            } else if is_language(tag, "en") {
                Some(Locale::En)
            } else {
                None
            }
        })
        .unwrap_or(Locale::En)
}

/// Whether `tag` is the language `code`: the code alone or followed by `-`
/// or `_` (`ko`, `ko-KR`, `ko_KR`), in any case; not `kok` (Konkani).
fn is_language(tag: &str, code: &str) -> bool {
    let tag = tag.as_bytes();
    tag.len() >= code.len()
        && tag[..code.len()].eq_ignore_ascii_case(code.as_bytes())
        && matches!(tag.get(code.len()), None | Some(b'-' | b'_'))
}

/// The locale of the system's preferred languages, read now.
pub fn system() -> Locale {
    let languages: Vec<String> = sys_locale::get_locales().collect();
    resolve(languages.iter().map(String::as_str))
}

/// Text the core shows in its own UI, in both languages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Text {
    OpenPanel,
    Settings,
    Quit,
    SettingsTitle,
    PermissionTitle,
    BookmarkAccessTitle,
    ChooseScriptFolder,
    ChooseApp,
}

impl Text {
    pub fn get(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::OpenPanel, Locale::En) => "Open RatelPaw",
            (Self::OpenPanel, Locale::Ko) => "RatelPaw 열기",
            (Self::Settings, Locale::En) => "Settings…",
            (Self::Settings, Locale::Ko) => "설정…",
            (Self::Quit, Locale::En) => "Quit RatelPaw",
            (Self::Quit, Locale::Ko) => "RatelPaw 종료",
            (Self::SettingsTitle, Locale::En) => "RatelPaw settings",
            (Self::SettingsTitle, Locale::Ko) => "RatelPaw 설정",
            (Self::PermissionTitle, Locale::En) => "Accessibility permission",
            (Self::PermissionTitle, Locale::Ko) => "손쉬운 사용 권한",
            (Self::BookmarkAccessTitle, Locale::En) => "Bookmark access",
            (Self::BookmarkAccessTitle, Locale::Ko) => "북마크 접근 권한",
            (Self::ChooseScriptFolder, Locale::En) => "Choose the script folder",
            (Self::ChooseScriptFolder, Locale::Ko) => "스크립트 폴더 선택",
            (Self::ChooseApp, Locale::En) => "Choose an app to exclude",
            (Self::ChooseApp, Locale::Ko) => "제외할 앱 선택",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_korean_or_english_language_wins() {
        assert_eq!(resolve(["ko-KR", "en-US"]), Locale::Ko);
        assert_eq!(resolve(["en-US", "ko-KR"]), Locale::En);
        assert_eq!(resolve(["ja-JP", "ko_KR"]), Locale::Ko);
        assert_eq!(resolve(["KO"]), Locale::Ko);
        assert_eq!(resolve(["ja-JP", "fr-FR"]), Locale::En);
        assert_eq!(resolve([]), Locale::En);
    }

    #[test]
    fn only_whole_language_codes_count() {
        // Konkani and Kosraean are not Korean; Enets is not English.
        assert_eq!(resolve(["kok-IN", "ko-KR"]), Locale::Ko);
        assert_eq!(resolve(["kos", "en"]), Locale::En);
        assert_eq!(resolve(["enf", "ko"]), Locale::Ko);
        assert_eq!(resolve(["kok"]), Locale::En);
        assert_eq!(resolve(["ko_KR"]), Locale::Ko);
        assert_eq!(resolve(["en-GB", "ko"]), Locale::En);
    }

    #[test]
    fn every_text_has_both_languages() {
        for text in [
            Text::OpenPanel,
            Text::Settings,
            Text::Quit,
            Text::SettingsTitle,
            Text::PermissionTitle,
            Text::BookmarkAccessTitle,
            Text::ChooseScriptFolder,
            Text::ChooseApp,
        ] {
            assert!(!text.get(Locale::En).is_empty());
            assert!(!text.get(Locale::Ko).is_empty());
            assert_ne!(text.get(Locale::En), text.get(Locale::Ko));
        }
    }
}
