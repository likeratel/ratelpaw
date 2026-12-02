//! Window management commands (left half, quarters, thirds, maximize, …)
//! as a provider.

use super::{action::Action, matcher, Candidate, Locale, Provider, Query, ResultKind};
use crate::window::WindowCommand;

pub const PROVIDER_ID: &str = "window";

struct Entry {
    key: &'static str,
    command: WindowCommand,
    title_en: &'static str,
    title_ko: &'static str,
    /// Extra words that find the command in either language.
    keywords: &'static [&'static str],
}

/// Words every window command answers to.
const SHARED_KEYWORDS: &[&str] = &["window", "창", "창 관리"];

const ENTRIES: &[Entry] = &[
    Entry {
        key: "left-half",
        command: WindowCommand::LeftHalf,
        title_en: "Left Half",
        title_ko: "왼쪽 절반",
        keywords: &["left", "snap", "왼쪽", "좌측"],
    },
    Entry {
        key: "right-half",
        command: WindowCommand::RightHalf,
        title_en: "Right Half",
        title_ko: "오른쪽 절반",
        keywords: &["right", "snap", "오른쪽", "우측"],
    },
    Entry {
        key: "top-half",
        command: WindowCommand::TopHalf,
        title_en: "Top Half",
        title_ko: "위쪽 절반",
        keywords: &["top", "upper", "위쪽", "상단"],
    },
    Entry {
        key: "bottom-half",
        command: WindowCommand::BottomHalf,
        title_en: "Bottom Half",
        title_ko: "아래쪽 절반",
        keywords: &["bottom", "lower", "아래쪽", "하단"],
    },
    Entry {
        key: "maximize",
        command: WindowCommand::Maximize,
        title_en: "Maximize Window",
        title_ko: "창 최대화",
        keywords: &["maximize", "fill", "full", "최대화", "전체"],
    },
    Entry {
        key: "center",
        command: WindowCommand::Center,
        title_en: "Center Window",
        title_ko: "창 가운데로",
        keywords: &["center", "centre", "middle", "가운데", "중앙"],
    },
    Entry {
        key: "next-display",
        command: WindowCommand::NextDisplay,
        title_en: "Move to Next Display",
        title_ko: "다음 디스플레이로 이동",
        keywords: &[
            "display",
            "monitor",
            "screen",
            "디스플레이",
            "모니터",
            "화면",
        ],
    },
    Entry {
        key: "previous-display",
        command: WindowCommand::PreviousDisplay,
        title_en: "Move to Previous Display",
        title_ko: "이전 디스플레이로 이동",
        keywords: &[
            "display",
            "monitor",
            "screen",
            "previous",
            "디스플레이",
            "모니터",
            "화면",
            "이전",
        ],
    },
    Entry {
        key: "top-left-quarter",
        command: WindowCommand::TopLeftQuarter,
        title_en: "Top Left Quarter",
        title_ko: "왼쪽 위 1/4",
        keywords: QUARTER_KEYWORDS,
    },
    Entry {
        key: "top-right-quarter",
        command: WindowCommand::TopRightQuarter,
        title_en: "Top Right Quarter",
        title_ko: "오른쪽 위 1/4",
        keywords: QUARTER_KEYWORDS,
    },
    Entry {
        key: "bottom-left-quarter",
        command: WindowCommand::BottomLeftQuarter,
        title_en: "Bottom Left Quarter",
        title_ko: "왼쪽 아래 1/4",
        keywords: QUARTER_KEYWORDS,
    },
    Entry {
        key: "bottom-right-quarter",
        command: WindowCommand::BottomRightQuarter,
        title_en: "Bottom Right Quarter",
        title_ko: "오른쪽 아래 1/4",
        keywords: QUARTER_KEYWORDS,
    },
    Entry {
        key: "first-third",
        command: WindowCommand::FirstThird,
        title_en: "First Third",
        title_ko: "첫 1/3",
        keywords: THIRD_KEYWORDS,
    },
    Entry {
        key: "center-third",
        command: WindowCommand::CenterThird,
        title_en: "Center Third",
        title_ko: "가운데 1/3",
        keywords: THIRD_KEYWORDS,
    },
    Entry {
        key: "last-third",
        command: WindowCommand::LastThird,
        title_en: "Last Third",
        title_ko: "마지막 1/3",
        keywords: THIRD_KEYWORDS,
    },
    Entry {
        key: "first-two-thirds",
        command: WindowCommand::FirstTwoThirds,
        title_en: "First Two Thirds",
        title_ko: "첫 2/3",
        keywords: TWO_THIRDS_KEYWORDS,
    },
    Entry {
        key: "last-two-thirds",
        command: WindowCommand::LastTwoThirds,
        title_en: "Last Two Thirds",
        title_ko: "마지막 2/3",
        keywords: TWO_THIRDS_KEYWORDS,
    },
];

const QUARTER_KEYWORDS: &[&str] = &["quarter", "corner", "1/4", "모서리", "4분할"];
const THIRD_KEYWORDS: &[&str] = &["third", "1/3", "3분할"];
const TWO_THIRDS_KEYWORDS: &[&str] = &["two thirds", "2/3", "3분할"];

const SUBTITLE_EN: &str = "Window management";
const SUBTITLE_KO: &str = "창 관리";

pub struct WindowCommands;

impl Entry {
    fn title(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::En => self.title_en,
            Locale::Ko => self.title_ko,
        }
    }

    /// Only found by typing: an empty query lists the built-in commands
    /// alone.
    fn score(&self, query: &Query) -> Option<matcher::Score> {
        if query.text.is_empty() {
            return None;
        }
        let names = [self.title_en, self.title_ko];
        query.pattern.best_score(
            names
                .into_iter()
                .chain(self.keywords.iter().copied())
                .chain(SHARED_KEYWORDS.iter().copied()),
        )
    }
}

fn subtitle(locale: Locale) -> &'static str {
    match locale {
        Locale::En => SUBTITLE_EN,
        Locale::Ko => SUBTITLE_KO,
    }
}

impl Provider for WindowCommands {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        ENTRIES
            .iter()
            .filter_map(|entry| {
                entry.score(query).map(|score| Candidate {
                    key: entry.key.into(),
                    title: entry.title(query.locale).into(),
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
        ENTRIES
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| Action::Window(entry.command))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(query: &str, locale: Locale) -> Vec<String> {
        WindowCommands
            .search(&Query::new(query, locale))
            .into_iter()
            .map(|candidate| candidate.key)
            .collect()
    }

    fn best(query: &str, locale: Locale) -> Option<String> {
        let mut found = WindowCommands.search(&Query::new(query, locale));
        found.sort_by_key(|candidate| std::cmp::Reverse(candidate.score));
        found.into_iter().next().map(|candidate| candidate.key)
    }

    #[test]
    fn found_by_english_and_korean_names() {
        for (query, locale, expected) in [
            ("Left Half", Locale::En, "left-half"),
            ("왼쪽 절반", Locale::En, "left-half"),
            ("오른쪽", Locale::Ko, "right-half"),
            ("bottom half", Locale::En, "bottom-half"),
            ("위쪽", Locale::Ko, "top-half"),
            ("maximize", Locale::Ko, "maximize"),
            ("최대화", Locale::En, "maximize"),
            ("가운데", Locale::Ko, "center"),
            ("next display", Locale::En, "next-display"),
            ("모니터", Locale::Ko, "next-display"),
            ("previous display", Locale::En, "previous-display"),
            ("이전 디스플레이", Locale::Ko, "previous-display"),
            ("이전", Locale::Ko, "previous-display"),
            // Initial consonants, as for apps: ㅇㅉ → 왼쪽.
            ("ㅇㅉ", Locale::Ko, "left-half"),
            // Typed with the other keyboard layout: dhlsWHr → 왼쪽.
            ("dhlsWhr", Locale::Ko, "left-half"),
        ] {
            assert_eq!(best(query, locale).as_deref(), Some(expected), "{query}");
        }
        for (query, locale, expected) in [
            ("top left", Locale::En, "top-left-quarter"),
            ("bottom right quarter", Locale::En, "bottom-right-quarter"),
            ("오른쪽 위", Locale::Ko, "top-right-quarter"),
            ("왼쪽 아래 1/4", Locale::Ko, "bottom-left-quarter"),
            ("first third", Locale::En, "first-third"),
            ("center third", Locale::En, "center-third"),
            ("가운데 1/3", Locale::Ko, "center-third"),
            ("마지막 1/3", Locale::Ko, "last-third"),
            ("first two thirds", Locale::En, "first-two-thirds"),
            ("last two", Locale::En, "last-two-thirds"),
            ("첫 2/3", Locale::Ko, "first-two-thirds"),
        ] {
            assert_eq!(best(query, locale).as_deref(), Some(expected), "{query}");
        }
        assert_eq!(keys("quarter", Locale::En).len(), 4);
        assert_eq!(keys("1/3", Locale::En).len(), 3);
        assert_eq!(keys("2/3", Locale::En).len(), 2);
        assert_eq!(keys("최대화", Locale::En), ["maximize"]);
        assert!(keys("zzz", Locale::En).is_empty());
    }

    #[test]
    fn every_command_answers_to_window() {
        assert_eq!(keys("window", Locale::En).len(), ENTRIES.len());
        assert_eq!(keys("창", Locale::Ko).len(), ENTRIES.len());
    }

    #[test]
    fn an_empty_query_lists_none() {
        assert!(keys("", Locale::En).is_empty());
    }

    #[test]
    fn titles_and_subtitles_follow_the_locale() {
        let found = WindowCommands.search(&Query::new("left half", Locale::Ko));
        assert_eq!(found[0].title, "왼쪽 절반");
        assert_eq!(found[0].subtitle.as_deref(), Some(SUBTITLE_KO));
        assert_eq!(found[0].kind, ResultKind::Command);
        assert!(!found[0].revealable);
        let found = WindowCommands.search(&Query::new("왼쪽 절반", Locale::En));
        assert_eq!(found[0].title, "Left Half");
    }

    #[test]
    fn resolves_every_command_once() {
        for command in WindowCommand::ALL {
            let entries: Vec<&Entry> = ENTRIES
                .iter()
                .filter(|entry| entry.command == command)
                .collect();
            assert_eq!(entries.len(), 1, "{command:?}");
            assert_eq!(
                WindowCommands.resolve(entries[0].key),
                Some(Action::Window(command))
            );
        }
        assert_eq!(WindowCommands.resolve("close-all"), None);
    }
}
