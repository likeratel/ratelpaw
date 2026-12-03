//! Scores how well a query matches a piece of text.
//!
//! Matching is case-insensitive, works on Unicode characters and compares
//! text in NFC, so a decomposed (NFD) macOS file name matches a composed
//! query. On top of plain matching it understands Korean input:
//!
//! - Initial consonants: `ㅋㄹ` matches 크롬, `ㄱㅅㄱ` matches 계산기.
//! - A syllable still being composed: `계사` matches 계산, `계삭` matches 계사기.
//! - The wrong input source: `초개ㅡㄷ` matches chrome, `rPtksrl` matches 계산기
//!   (2-set layout ↔ QWERTY, see `hangul`).
//!
//! Providers build one `Pattern` per query and score their texts with it.

use unicode_normalization::UnicodeNormalization;

use super::hangul::{self, Syllable};

/// A higher score is a better match. `None` means no match.
pub type Score = u32;

pub const EXACT: Score = 1000;
pub const PREFIX: Score = 800;
pub const WORD_PREFIX: Score = 600;
pub const SUBSTRING: Score = 400;
pub const SUBSEQUENCE: Score = 100;
/// A query read as if typed with the other keyboard layout ranks a little
/// below the same match of what was literally typed.
pub const LAYOUT_PENALTY: Score = 50;

/// NFC, trimmed and lower-cased; queries and text are compared in this form.
pub fn normalize(text: &str) -> String {
    let composed: String = text.nfc().collect();
    composed.trim().to_lowercase()
}

/// One reading of the query.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Variant {
    chars: Vec<char>,
    penalty: Score,
    /// Scattered-letter matches of a converted query are mostly noise.
    allow_subsequence: bool,
}

/// A query prepared for matching: what was typed plus its other readings.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Pattern {
    variants: Vec<Variant>,
}

impl Pattern {
    pub fn new(raw: &str) -> Self {
        let composed: String = raw.nfc().collect();
        let trimmed = composed.trim();
        let literal = trimmed.to_lowercase();
        let mut pattern = Self::default();
        if literal.is_empty() {
            return pattern;
        }
        pattern.add(&literal, 0, true);
        if let Some(split) = split_last_final(&literal) {
            pattern.add(&split, 0, true);
        }
        if hangul::contains_hangul(&literal) {
            pattern.add(
                &hangul::to_qwerty(&literal).to_lowercase(),
                LAYOUT_PENALTY,
                false,
            );
        }
        if trimmed
            .chars()
            .any(|character| character.is_ascii_alphabetic())
        {
            // Case matters here: Shift+P types ㅖ, p types ㅔ.
            let korean = normalize(&hangul::from_qwerty(trimmed));
            pattern.add(&korean, LAYOUT_PENALTY, false);
            if let Some(split) = split_last_final(&korean) {
                pattern.add(&split, LAYOUT_PENALTY, false);
            }
        }
        pattern
    }

    fn add(&mut self, text: &str, penalty: Score, allow_subsequence: bool) {
        let chars: Vec<char> = text.chars().collect();
        if chars.is_empty() || self.variants.iter().any(|variant| variant.chars == chars) {
            return;
        }
        self.variants.push(Variant {
            chars,
            penalty,
            allow_subsequence,
        });
    }

    pub fn is_empty(&self) -> bool {
        self.variants.is_empty()
    }

    /// The best score of any reading of the query against `text`.
    pub fn score(&self, text: &str) -> Option<Score> {
        if self.variants.is_empty() {
            return None;
        }
        self.score_prepared(&Prepared::new(text))
    }

    /// `score` against a text prepared once, for a provider that scores the
    /// same texts for every query.
    pub fn score_prepared(&self, text: &Prepared) -> Option<Score> {
        self.variants
            .iter()
            .filter_map(|variant| {
                score_chars(&variant.chars, text, variant.allow_subsequence)
                    .map(|score| score.saturating_sub(variant.penalty))
            })
            .max()
    }

    /// The best score against any of `texts`.
    pub fn best_score<'a>(&self, texts: impl IntoIterator<Item = &'a str>) -> Option<Score> {
        texts.into_iter().filter_map(|text| self.score(text)).max()
    }
}

/// A text normalized (`normalize`) and split into characters once, so it
/// can be scored against many queries (`Pattern::score_prepared`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Prepared {
    chars: Vec<char>,
    /// Where a capital follows a lower-case letter (`Git` in RatelGit): a
    /// word starts there although lower-casing hides it.
    case_starts: Vec<bool>,
}

impl Prepared {
    pub fn new(text: &str) -> Self {
        let chars: Vec<char> = normalize(text).chars().collect();
        let case_starts = case_word_starts(text, chars.len());
        Self { chars, case_starts }
    }

    /// Like `new`, but a capital does not start a word: for text whose
    /// case means nothing, such as the random ids in a URL (`dQw4w9WgXcQ`).
    pub fn ignoring_case_starts(text: &str) -> Self {
        Self {
            chars: normalize(text).chars().collect(),
            case_starts: Vec::new(),
        }
    }
}

/// For each character of `normalize(text)`, whether it starts a word only
/// by its case: an upper-case letter right after a lower-case one. Each
/// character's lower case is counted, so one that lower-cases to several
/// (İ) keeps the rest aligned. Should whole-text lower-casing still differ
/// in length, there are no such starts rather than misplaced ones.
fn case_word_starts(text: &str, length: usize) -> Vec<bool> {
    let composed: String = text.nfc().collect();
    let mut starts = Vec::with_capacity(length);
    let mut previous: Option<char> = None;
    for character in composed.trim().chars() {
        let starts_word = character.is_uppercase() && previous.is_some_and(char::is_lowercase);
        for (index, _) in character.to_lowercase().enumerate() {
            starts.push(starts_word && index == 0);
        }
        previous = Some(character);
    }
    if starts.len() == length {
        starts
    } else {
        Vec::new()
    }
}

/// `계삭` while typing 계사기: the IME shows the next initial as a final
/// until the vowel arrives, so also try `계사ㄱ`.
fn split_last_final(text: &str) -> Option<String> {
    let mut chars: Vec<char> = text.chars().collect();
    let last = *chars.last()?;
    let syllable = Syllable::of(last)?;
    let (open, moved) = syllable.without_final()?;
    chars.pop();
    chars.push(open);
    chars.push(moved);
    Some(chars.into_iter().collect())
}

/// Whether query character `wanted` matches text character `found`.
/// `last` marks the query's last character, which may be an unfinished
/// syllable.
fn char_matches(wanted: char, found: char, last: bool) -> bool {
    if wanted == found {
        return true;
    }
    if hangul::is_initial_jamo(wanted) {
        return hangul::initial_consonant(found) == Some(wanted);
    }
    if last {
        if let (Some(wanted), Some(found)) = (Syllable::of(wanted), Syllable::of(found)) {
            return !wanted.has_final() && wanted.same_opening(found);
        }
    }
    false
}

fn matches_at(query: &[char], text: &[char], start: usize) -> bool {
    start + query.len() <= text.len()
        && query.iter().enumerate().all(|(offset, &wanted)| {
            char_matches(wanted, text[start + offset], offset + 1 == query.len())
        })
}

fn is_word_start(text: &Prepared, index: usize) -> bool {
    let chars = &text.chars;
    index == 0
        || (!chars[index - 1].is_alphanumeric() && chars[index].is_alphanumeric())
        || text.case_starts.get(index).copied().unwrap_or(false)
}

fn score_chars(query: &[char], prepared: &Prepared, allow_subsequence: bool) -> Option<Score> {
    let text = prepared.chars.as_slice();
    if query.is_empty() || text.is_empty() {
        return None;
    }
    if matches_at(query, text, 0) {
        return Some(if text.len() == query.len() {
            EXACT
        } else {
            PREFIX
        });
    }
    if query.len() > text.len() {
        return allow_subsequence
            .then(|| is_subsequence(query, text))
            .and_then(|found| found.then_some(SUBSEQUENCE));
    }
    let starts = 0..=text.len() - query.len();
    if starts
        .clone()
        .any(|start| is_word_start(prepared, start) && matches_at(query, text, start))
    {
        return Some(WORD_PREFIX);
    }
    if starts
        .into_iter()
        .any(|start| matches_at(query, text, start))
    {
        return Some(SUBSTRING);
    }
    (allow_subsequence && is_subsequence(query, text)).then_some(SUBSEQUENCE)
}

fn is_subsequence(query: &[char], text: &[char]) -> bool {
    let mut remaining = text.iter();
    query
        .iter()
        .filter(|character| !character.is_whitespace())
        .all(|&wanted| remaining.any(|&found| char_matches(wanted, found, false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(query: &str, text: &str) -> Option<Score> {
        Pattern::new(query).score(text)
    }

    fn nfd(text: &str) -> String {
        text.nfd().collect()
    }

    #[test]
    fn ranks_exact_prefix_word_substring_and_subsequence() {
        assert_eq!(score("quit ratelpaw", "Quit ratelpaw"), Some(EXACT));
        assert_eq!(score("qui", "Quit ratelpaw"), Some(PREFIX));
        assert_eq!(score("rat", "Quit ratelpaw"), Some(WORD_PREFIX));
        assert_eq!(score("elp", "Quit ratelpaw"), Some(SUBSTRING));
        assert_eq!(score("qrp", "Quit ratelpaw"), Some(SUBSEQUENCE));
        assert_eq!(score("xyz", "Quit ratelpaw"), None);
    }

    #[test]
    fn a_capital_inside_a_name_starts_a_word() {
        assert_eq!(score("git", "RatelGit"), Some(WORD_PREFIX));
        assert_eq!(score("hub", "GitHub Desktop"), Some(WORD_PREFIX));
        assert_eq!(score("pal", "PayPal"), Some(WORD_PREFIX));
        assert_eq!(score("elg", "RatelGit"), Some(SUBSTRING));
        assert_eq!(score("git", "ratelgit"), Some(SUBSTRING));
        assert_eq!(score("ml", "HTML"), Some(SUBSTRING));
        // İ lower-cases to two characters; the start after it stays aligned.
        assert_eq!(score("b", "İaB"), Some(WORD_PREFIX));
        assert_eq!(
            Pattern::new("xc").score_prepared(&Prepared::ignoring_case_starts("v=dQw4w9WgXcQ")),
            Some(SUBSTRING)
        );
    }

    #[test]
    fn matches_korean_text() {
        assert_eq!(score("설정", "ratelpaw 설정 열기"), Some(WORD_PREFIX));
        assert_eq!(score("설", "설정"), Some(PREFIX));
        assert_eq!(score("종료", "ratelpaw 종료"), Some(WORD_PREFIX));
        assert_eq!(score("열기", "ratelpaw 설정 열기"), Some(WORD_PREFIX));
        assert_eq!(score("정열", "ratelpaw 설정 열기"), Some(SUBSEQUENCE));
    }

    #[test]
    fn matches_initial_consonants() {
        assert_eq!(score("ㅋㄹ", "크롬"), Some(EXACT));
        assert_eq!(score("ㄱㅅㄱ", "계산기"), Some(EXACT));
        assert_eq!(score("ㄱㅅ", "계산기"), Some(PREFIX));
        assert_eq!(score("ㅅㅈ", "시스템 설정"), Some(WORD_PREFIX));
        assert_eq!(score("ㅅㅌㅈ", "시스템 설정"), Some(SUBSEQUENCE));
        assert_eq!(score("ㅅㅅ", "시스템 설정"), Some(PREFIX));
        assert_eq!(score("ㅅㅈ", "설정"), Some(EXACT));
        // Initials mix with whole syllables.
        assert_eq!(score("계ㅅㄱ", "계산기"), Some(EXACT));
        assert_eq!(score("ㅋㄹ", "카카오톡"), None);
    }

    #[test]
    fn matches_a_syllable_still_being_composed() {
        assert_eq!(score("계사", "계산기"), Some(PREFIX));
        assert_eq!(score("계삭", "계사기"), Some(EXACT));
        assert_eq!(score("계삭", "계사기 앱"), Some(PREFIX));
        assert_eq!(score("계산", "계산기"), Some(PREFIX));
        // Only the last syllable may be unfinished.
        assert_eq!(score("사기", "산기"), None);
    }

    #[test]
    fn matches_hangul_typed_on_the_wrong_layout() {
        let chrome = Some(WORD_PREFIX - LAYOUT_PENALTY);
        assert_eq!(score("ㅊㅗㄱㅐㅡㄷ", "Google Chrome"), chrome);
        assert_eq!(score("초개ㅡㄷ", "Google Chrome"), chrome);
        assert_eq!(score("초개ㅡㄷ", "chrome"), Some(EXACT - LAYOUT_PENALTY));
        assert_eq!(score("ㄴㅁㄹ", "Safari"), Some(PREFIX - LAYOUT_PENALTY));
    }

    #[test]
    fn matches_english_letters_typed_for_korean() {
        assert_eq!(score("rPtksrl", "계산기"), Some(EXACT - LAYOUT_PENALTY));
        assert_eq!(score("rPtks", "계산기"), Some(PREFIX - LAYOUT_PENALTY));
        // Halfway through the last syllable: rPt reads as 곗, i.e. 계ㅅ.
        assert_eq!(score("rPt", "계산기"), Some(PREFIX - LAYOUT_PENALTY));
        assert_eq!(score("zkzkdhxhr", "카카오톡"), Some(EXACT - LAYOUT_PENALTY));
    }

    #[test]
    fn literal_matches_beat_converted_ones() {
        let pattern = Pattern::new("chrome");
        assert_eq!(pattern.score("Chrome"), Some(EXACT));
        // A converted reading never matches scattered letters.
        assert_eq!(score("rk", "가나다"), Some(PREFIX - LAYOUT_PENALTY));
        assert_eq!(score("rkek", "가나다"), None);
    }

    #[test]
    fn compares_decomposed_and_composed_text() {
        assert_eq!(score("계산기", &nfd("계산기")), Some(EXACT));
        assert_eq!(score(&nfd("계산"), "계산기.txt"), Some(PREFIX));
        assert_eq!(score("ㄱㅅㄱ", &nfd("계산기")), Some(EXACT));
        assert_eq!(score("café", &nfd("Café Menu")), Some(PREFIX));
    }

    #[test]
    fn an_empty_query_matches_nothing() {
        assert_eq!(score("", "anything"), None);
        assert_eq!(score("   ", "anything"), None);
        assert!(Pattern::new(" ").is_empty());
    }

    #[test]
    fn normalizes_case_space_and_composition() {
        assert_eq!(normalize("  Open SETTINGS "), "open settings");
        assert_eq!(normalize(&nfd("계산기")), "계산기");
    }

    #[test]
    fn a_prepared_text_scores_like_the_text() {
        let texts = [
            "Quit ratelpaw",
            "계산기",
            &nfd("계산기"),
            "Google Chrome",
            "RatelGit",
            "  Café Menu ",
            "İstanbulΣΣ",
            "시스템 설정",
            "",
        ];
        let queries = [
            "quit ratelpaw",
            "rat",
            "elp",
            "qrp",
            "ㄱㅅㄱ",
            "계삭",
            "ㅊㅗㄱㅐㅡㄷ",
            "rPtksrl",
            "café",
            "git",
            "",
            "xyz",
        ];
        for query in queries {
            let pattern = Pattern::new(query);
            for text in texts {
                assert_eq!(
                    pattern.score_prepared(&Prepared::new(text)),
                    pattern.score(text),
                    "{query:?} in {text:?}"
                );
            }
        }
    }

    #[test]
    fn best_score_takes_the_strongest_alias() {
        let pattern = Pattern::new("pref");
        let texts = ["Open ratelpaw settings", "preferences"];
        assert_eq!(pattern.best_score(texts), Some(PREFIX));
        assert_eq!(Pattern::new("nothing").best_score(texts), None);
    }
}
