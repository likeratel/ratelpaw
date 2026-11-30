//! ratelrun's own commands (settings, quit, restart, clipboard history) as
//! a provider.

use super::{action::Action, matcher, Candidate, Locale, Provider, Query, ResultKind};

pub const PROVIDER_ID: &str = "builtin";

struct BuiltinCommand {
    key: &'static str,
    action: Action,
    title_en: &'static str,
    title_ko: &'static str,
    /// Extra words that find the command in either language.
    keywords: &'static [&'static str],
}

const COMMANDS: &[BuiltinCommand] = &[
    BuiltinCommand {
        key: "open-settings",
        action: Action::OpenSettings,
        title_en: "Open ratelrun Settings",
        title_ko: "ratelrun 설정 열기",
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
        title_en: "Restart ratelrun",
        title_ko: "ratelrun 다시 시작",
        keywords: &["restart", "reload", "재시작", "다시 시작"],
    },
    BuiltinCommand {
        key: "quit",
        action: Action::Quit,
        title_en: "Quit ratelrun",
        title_ko: "ratelrun 종료",
        keywords: &["quit", "exit", "종료", "끝내기"],
    },
    BuiltinCommand {
        key: "clipboard-history",
        action: Action::ShowClipboardHistory,
        title_en: "Clipboard History",
        title_ko: "클립보드 기록",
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
];

const SUBTITLE_EN: &str = "ratelrun command";
const SUBTITLE_KO: &str = "ratelrun 명령";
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

fn subtitle(locale: Locale) -> &'static str {
    match locale {
        Locale::En => SUBTITLE_EN,
        Locale::Ko => SUBTITLE_KO,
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
                    subtitle: Some(subtitle(query.locale).into()),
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
            ["open-settings", "restart", "quit", "clipboard-history"]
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
        assert!(keys("zzz", Locale::En).is_empty());
    }

    #[test]
    fn titles_follow_the_locale() {
        let found = BuiltinCommands.search(&Query::new("quit", Locale::Ko));
        assert_eq!(found[0].title, "ratelrun 종료");
        assert_eq!(found[0].subtitle.as_deref(), Some(SUBTITLE_KO));
        let found = BuiltinCommands.search(&Query::new("quit", Locale::En));
        assert_eq!(found[0].title, "Quit ratelrun");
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
