//! ratelpaw's own commands (settings, quit, restart, clipboard history, file
//! search) and
//! system commands (screen saver) as a provider.

use super::{action::Action, matcher, Candidate, Locale, Provider, Query, ResultKind};

pub const PROVIDER_ID: &str = "builtin";

struct BuiltinCommand {
    key: &'static str,
    action: Action,
    title_en: &'static str,
    title_ko: &'static str,
    /// What the command does, under its title.
    subtitle_en: &'static str,
    subtitle_ko: &'static str,
    /// Extra words that find the command in either language.
    keywords: &'static [&'static str],
}

const COMMANDS: &[BuiltinCommand] = &[
    BuiltinCommand {
        key: "open-settings",
        action: Action::OpenSettings,
        title_en: "Open RatelPaw settings",
        title_ko: "RatelPaw 설정 열기",
        subtitle_en: "Change shortcuts, clipboard, scripts and more",
        subtitle_ko: "단축키, 클립보드, 스크립트 등 설정 바꾸기",
        keywords: &[
            "settings",
            "preferences",
            "shortcut",
            "설정",
            "환경설정",
            "단축키",
        ],
    },
    BuiltinCommand {
        key: "restart",
        action: Action::Restart,
        title_en: "Restart RatelPaw",
        title_ko: "RatelPaw 다시 시작",
        subtitle_en: "Quit and start again",
        subtitle_ko: "종료한 뒤 다시 실행",
        keywords: &["restart", "reload", "재시작", "다시 시작"],
    },
    BuiltinCommand {
        key: "quit",
        action: Action::Quit,
        title_en: "Quit RatelPaw",
        title_ko: "RatelPaw 종료",
        subtitle_en: "Stop RatelPaw until you open it again",
        subtitle_ko: "다시 열 때까지 RatelPaw 끄기",
        keywords: &["quit", "exit", "종료", "끝내기"],
    },
    BuiltinCommand {
        key: "clipboard-history",
        action: Action::ShowClipboardHistory,
        title_en: "Clipboard history",
        title_ko: "클립보드 기록",
        subtitle_en: "Search what you copied",
        subtitle_ko: "복사한 내용 검색",
        keywords: &[
            "clipboard",
            "paste",
            "copy",
            "history",
            "클립보드",
            "붙여넣기",
            "복사",
            "기록",
        ],
    },
    // The way into file mode without its shortcut (left empty, or held by
    // another app).
    BuiltinCommand {
        key: "file-search",
        action: Action::ShowFileSearch,
        title_en: "Search files",
        title_ko: "파일 검색",
        subtitle_en: "Find files by name",
        subtitle_ko: "이름으로 파일 찾기",
        keywords: &["files", "find", "documents", "파일", "찾기", "문서"],
    },
    BuiltinCommand {
        key: "screen-saver",
        action: Action::StartScreenSaver,
        title_en: "Start screen saver",
        title_ko: "화면 보호기 시작",
        subtitle_en: "Show the screen saver now",
        subtitle_ko: "지금 화면 보호기 켜기",
        keywords: &["screen saver", "screensaver", "화면 보호기", "화면보호기"],
    },
];

/// Built-in commands are suggestions, not the main thing people look for, so
/// an empty query lists them with the lowest score.
const SUGGESTION_SCORE: matcher::Score = 0;

pub struct BuiltinCommands;

impl BuiltinCommand {
    fn title(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::En => self.title_en,
            Locale::Ko => self.title_ko,
        }
    }

    fn subtitle(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::En => self.subtitle_en,
            Locale::Ko => self.subtitle_ko,
        }
    }

    fn score(&self, query: &Query) -> Option<matcher::Score> {
        if query.text.is_empty() {
            return Some(SUGGESTION_SCORE);
        }
        let names = [self.title_en, self.title_ko];
        query
            .pattern
            .best_score(names.into_iter().chain(self.keywords.iter().copied()))
    }
}

impl Provider for BuiltinCommands {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        COMMANDS
            .iter()
            .filter_map(|command| {
                command.score(query).map(|score| Candidate {
                    key: command.key.into(),
                    title: command.title(query.locale).into(),
                    subtitle: Some(command.subtitle(query.locale).into()),
                    kind: ResultKind::Command,
                    icon: None,
                    revealable: false,
                    argument: None,
                    score,
                })
            })
            .collect()
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        COMMANDS
            .iter()
            .find(|command| command.key == key)
            .map(|command| command.action.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(query: &str, locale: Locale) -> Vec<String> {
        BuiltinCommands
            .search(&Query::new(query, locale))
            .into_iter()
            .map(|candidate| candidate.key)
            .collect()
    }

    #[test]
    fn an_empty_query_lists_every_command() {
        assert_eq!(
            keys("", Locale::En),
            [
                "open-settings",
                "restart",
                "quit",
                "clipboard-history",
                "file-search",
                "screen-saver"
            ]
        );
    }

    #[test]
    fn finds_commands_in_either_language() {
        assert_eq!(keys("settings", Locale::En), ["open-settings"]);
        assert_eq!(keys("설정", Locale::En), ["open-settings"]);
        assert_eq!(keys("종료", Locale::Ko), ["quit"]);
        assert_eq!(keys("quit", Locale::Ko), ["quit"]);
        assert_eq!(keys("clipboard", Locale::En), ["clipboard-history"]);
        assert_eq!(keys("클립보드", Locale::En), ["clipboard-history"]);
        assert_eq!(keys("ㅋㄹㅂㄷ", Locale::Ko), ["clipboard-history"]);
        assert!(keys("files", Locale::En).contains(&"file-search".to_owned()));
        assert!(keys("파일", Locale::En).contains(&"file-search".to_owned()));
        assert!(keys("ㅍㅇ", Locale::Ko).contains(&"file-search".to_owned()));
        assert!(keys("zzz", Locale::En).is_empty());
    }

    #[test]
    fn finds_the_screen_saver_by_its_keywords() {
        for query in ["sc", "screen", "screensaver", "saver"] {
            assert!(
                keys(query, Locale::En).contains(&"screen-saver".to_owned()),
                "{query}"
            );
        }
        for query in ["화면", "화면 보호기", "화면보호기", "보호기", "ㅎㅁ"] {
            assert!(
                keys(query, Locale::Ko).contains(&"screen-saver".to_owned()),
                "{query}"
            );
        }
    }

    #[test]
    fn titles_follow_the_locale() {
        let found = BuiltinCommands.search(&Query::new("quit", Locale::Ko));
        assert_eq!(found[0].title, "RatelPaw 종료");
        assert_eq!(
            found[0].subtitle.as_deref(),
            Some("다시 열 때까지 RatelPaw 끄기")
        );
        let found = BuiltinCommands.search(&Query::new("quit", Locale::En));
        assert_eq!(found[0].title, "Quit RatelPaw");
        assert_eq!(
            found[0].subtitle.as_deref(),
            Some("Stop RatelPaw until you open it again")
        );
    }

    #[test]
    fn resolves_each_key_to_its_action() {
        assert_eq!(
            BuiltinCommands.resolve("open-settings"),
            Some(Action::OpenSettings)
        );
        assert_eq!(BuiltinCommands.resolve("quit"), Some(Action::Quit));
        assert_eq!(BuiltinCommands.resolve("restart"), Some(Action::Restart));
        assert_eq!(
            BuiltinCommands.resolve("clipboard-history"),
            Some(Action::ShowClipboardHistory)
        );
        assert_eq!(
            BuiltinCommands.resolve("file-search"),
            Some(Action::ShowFileSearch)
        );
        assert_eq!(
            BuiltinCommands.resolve("screen-saver"),
            Some(Action::StartScreenSaver)
        );
        assert_eq!(BuiltinCommands.resolve("rm -rf"), None);
    }

    #[test]
    fn keys_are_unique() {
        for (index, command) in COMMANDS.iter().enumerate() {
            assert!(
                COMMANDS[..index]
                    .iter()
                    .all(|other| other.key != command.key),
                "{}",
                command.key
            );
        }
    }
}
