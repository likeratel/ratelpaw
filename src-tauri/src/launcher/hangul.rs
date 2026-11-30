//! Hangul helpers for matching: initial consonants (초성) and the 2-set
//! (두벌식) keyboard layout, so a query typed with the wrong input source
//! still finds what the user meant.
//!
//! Everything works on Hangul Compatibility Jamo (ㄱ, ㅏ, …), which is what
//! an IME produces for a lone letter. Text is expected in NFC.

const SYLLABLE_FIRST: u32 = 0xAC00;
const SYLLABLE_LAST: u32 = 0xD7A3;
const MEDIAL_COUNT: u32 = 21;
const FINAL_COUNT: u32 = 28;

/// Initial consonants in syllable order.
const INITIALS: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];
/// Vowels in syllable order.
const MEDIALS: [char; 21] = [
    'ㅏ', 'ㅐ', 'ㅑ', 'ㅒ', 'ㅓ', 'ㅔ', 'ㅕ', 'ㅖ', 'ㅗ', 'ㅘ', 'ㅙ', 'ㅚ', 'ㅛ', 'ㅜ', 'ㅝ', 'ㅞ',
    'ㅟ', 'ㅠ', 'ㅡ', 'ㅢ', 'ㅣ',
];
/// Final consonants in syllable order; index 0 is "no final".
const FINALS: [Option<char>; 28] = [
    None,
    Some('ㄱ'),
    Some('ㄲ'),
    Some('ㄳ'),
    Some('ㄴ'),
    Some('ㄵ'),
    Some('ㄶ'),
    Some('ㄷ'),
    Some('ㄹ'),
    Some('ㄺ'),
    Some('ㄻ'),
    Some('ㄼ'),
    Some('ㄽ'),
    Some('ㄾ'),
    Some('ㄿ'),
    Some('ㅀ'),
    Some('ㅁ'),
    Some('ㅂ'),
    Some('ㅄ'),
    Some('ㅅ'),
    Some('ㅆ'),
    Some('ㅇ'),
    Some('ㅈ'),
    Some('ㅊ'),
    Some('ㅋ'),
    Some('ㅌ'),
    Some('ㅍ'),
    Some('ㅎ'),
];

/// Vowels typed as two keys.
const COMPOUND_MEDIALS: [(char, char, char); 7] = [
    ('ㅗ', 'ㅏ', 'ㅘ'),
    ('ㅗ', 'ㅐ', 'ㅙ'),
    ('ㅗ', 'ㅣ', 'ㅚ'),
    ('ㅜ', 'ㅓ', 'ㅝ'),
    ('ㅜ', 'ㅔ', 'ㅞ'),
    ('ㅜ', 'ㅣ', 'ㅟ'),
    ('ㅡ', 'ㅣ', 'ㅢ'),
];
/// Final consonant clusters typed as two keys.
const COMPOUND_FINALS: [(char, char, char); 11] = [
    ('ㄱ', 'ㅅ', 'ㄳ'),
    ('ㄴ', 'ㅈ', 'ㄵ'),
    ('ㄴ', 'ㅎ', 'ㄶ'),
    ('ㄹ', 'ㄱ', 'ㄺ'),
    ('ㄹ', 'ㅁ', 'ㄻ'),
    ('ㄹ', 'ㅂ', 'ㄼ'),
    ('ㄹ', 'ㅅ', 'ㄽ'),
    ('ㄹ', 'ㅌ', 'ㄾ'),
    ('ㄹ', 'ㅍ', 'ㄿ'),
    ('ㄹ', 'ㅎ', 'ㅀ'),
    ('ㅂ', 'ㅅ', 'ㅄ'),
];

/// The 2-set layout: QWERTY key → jamo. Shift only changes the keys listed
/// in `SHIFTED_KEYS`; other capitals type the same jamo as lower case.
const KEYS: [(char, char); 26] = [
    ('q', 'ㅂ'),
    ('w', 'ㅈ'),
    ('e', 'ㄷ'),
    ('r', 'ㄱ'),
    ('t', 'ㅅ'),
    ('y', 'ㅛ'),
    ('u', 'ㅕ'),
    ('i', 'ㅑ'),
    ('o', 'ㅐ'),
    ('p', 'ㅔ'),
    ('a', 'ㅁ'),
    ('s', 'ㄴ'),
    ('d', 'ㅇ'),
    ('f', 'ㄹ'),
    ('g', 'ㅎ'),
    ('h', 'ㅗ'),
    ('j', 'ㅓ'),
    ('k', 'ㅏ'),
    ('l', 'ㅣ'),
    ('z', 'ㅋ'),
    ('x', 'ㅌ'),
    ('c', 'ㅊ'),
    ('v', 'ㅍ'),
    ('b', 'ㅠ'),
    ('n', 'ㅜ'),
    ('m', 'ㅡ'),
];
const SHIFTED_KEYS: [(char, char); 7] = [
    ('Q', 'ㅃ'),
    ('W', 'ㅉ'),
    ('E', 'ㄸ'),
    ('R', 'ㄲ'),
    ('T', 'ㅆ'),
    ('O', 'ㅒ'),
    ('P', 'ㅖ'),
];

/// A precomposed syllable split into initial, medial and final indices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Syllable {
    initial: usize,
    medial: usize,
    final_: usize,
}

impl Syllable {
    pub fn of(character: char) -> Option<Self> {
        let code = u32::from(character);
        if !(SYLLABLE_FIRST..=SYLLABLE_LAST).contains(&code) {
            return None;
        }
        let offset = code - SYLLABLE_FIRST;
        Some(Self {
            initial: (offset / (MEDIAL_COUNT * FINAL_COUNT)) as usize,
            medial: ((offset % (MEDIAL_COUNT * FINAL_COUNT)) / FINAL_COUNT) as usize,
            final_: (offset % FINAL_COUNT) as usize,
        })
    }

    fn compose(initial: usize, medial: usize, final_: usize) -> char {
        let code = SYLLABLE_FIRST
            + (initial as u32 * MEDIAL_COUNT + medial as u32) * FINAL_COUNT
            + final_ as u32;
        char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
    }

    pub fn initial_jamo(self) -> char {
        INITIALS[self.initial]
    }

    pub fn has_final(self) -> bool {
        self.final_ != 0
    }

    /// The syllable with its last final consonant taken off, and that
    /// consonant as an initial: 삭 → (사, ㄱ), 닭 → (달, ㄱ). `None` without
    /// a final, or when the final cannot start a syllable.
    pub fn without_final(self) -> Option<(char, char)> {
        let final_ = FINALS[self.final_]?;
        let (kept, moved) = match split(&COMPOUND_FINALS, final_) {
            Some((kept, moved)) => (final_index(kept).unwrap_or(0), moved),
            None => (0, final_),
        };
        is_initial_jamo(moved).then(|| (Self::compose(self.initial, self.medial, kept), moved))
    }

    /// Same initial and vowel, ignoring the final consonant.
    pub fn same_opening(self, other: Self) -> bool {
        self.initial == other.initial && self.medial == other.medial
    }
}

/// The initial consonant of a syllable, as a compatibility jamo.
pub fn initial_consonant(character: char) -> Option<char> {
    Syllable::of(character).map(Syllable::initial_jamo)
}

/// A consonant that can start a syllable (ㄱ…ㅎ, including doubled ones).
pub fn is_initial_jamo(character: char) -> bool {
    INITIALS.contains(&character)
}

fn is_vowel_jamo(character: char) -> bool {
    MEDIALS.contains(&character)
}

fn is_consonant_jamo(character: char) -> bool {
    is_initial_jamo(character) || final_index(character).is_some()
}

pub fn is_hangul(character: char) -> bool {
    Syllable::of(character).is_some() || is_consonant_jamo(character) || is_vowel_jamo(character)
}

pub fn contains_hangul(text: &str) -> bool {
    text.chars().any(is_hangul)
}

fn initial_index(character: char) -> Option<usize> {
    INITIALS.iter().position(|&jamo| jamo == character)
}

fn medial_index(character: char) -> Option<usize> {
    MEDIALS.iter().position(|&jamo| jamo == character)
}

fn final_index(character: char) -> Option<usize> {
    FINALS.iter().position(|&jamo| jamo == Some(character))
}

fn join(table: &[(char, char, char)], first: char, second: char) -> Option<char> {
    table
        .iter()
        .find(|(a, b, _)| *a == first && *b == second)
        .map(|(_, _, joined)| *joined)
}

fn split(table: &[(char, char, char)], joined: char) -> Option<(char, char)> {
    table
        .iter()
        .find(|(_, _, candidate)| *candidate == joined)
        .map(|(a, b, _)| (*a, *b))
}

fn key_of(jamo: char) -> Option<char> {
    KEYS.iter()
        .find(|(_, candidate)| *candidate == jamo)
        .or_else(|| {
            SHIFTED_KEYS
                .iter()
                .find(|(_, candidate)| *candidate == jamo)
        })
        .map(|(key, _)| *key)
}

fn jamo_of(key: char) -> Option<char> {
    SHIFTED_KEYS
        .iter()
        .find(|(candidate, _)| *candidate == key)
        .or_else(|| {
            let lower = key.to_ascii_lowercase();
            KEYS.iter().find(|(candidate, _)| *candidate == lower)
        })
        .map(|(_, jamo)| *jamo)
}

/// Pushes the keys that type `jamo`, splitting compound vowels and clusters.
fn push_keys(jamo: char, out: &mut String) {
    if let Some((first, second)) =
        split(&COMPOUND_MEDIALS, jamo).or_else(|| split(&COMPOUND_FINALS, jamo))
    {
        push_keys(first, out);
        push_keys(second, out);
    } else if let Some(key) = key_of(jamo) {
        out.push(key);
    } else {
        out.push(jamo);
    }
}

/// What the keys would have typed with a US layout: Hangul typed while the
/// English layout was meant (`초개ㅡㄷ` → `chrome`). Other characters pass
/// through unchanged.
pub fn to_qwerty(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match Syllable::of(character) {
            Some(syllable) => {
                push_keys(INITIALS[syllable.initial], &mut out);
                push_keys(MEDIALS[syllable.medial], &mut out);
                if let Some(final_) = FINALS[syllable.final_] {
                    push_keys(final_, &mut out);
                }
            }
            None => push_keys(character, &mut out),
        }
    }
    out
}

/// What the keys would have typed with the 2-set Korean layout: English
/// letters typed while Korean was meant (`rPtksrl` → `계산기`). Letters
/// are composed into syllables the way a 두벌식 IME does; other characters
/// pass through unchanged.
pub fn from_qwerty(text: &str) -> String {
    let mut composer = Composer::default();
    for character in text.chars() {
        match jamo_of(character).filter(|_| character.is_ascii_alphabetic()) {
            Some(jamo) => composer.push(jamo),
            None => composer.push_other(character),
        }
    }
    composer.finish()
}

/// A 두벌식 automaton: one syllable in progress plus the output so far.
#[derive(Default)]
struct Composer {
    out: String,
    initial: Option<char>,
    medial: Option<char>,
    final_: Option<char>,
}

impl Composer {
    fn push(&mut self, jamo: char) {
        if is_vowel_jamo(jamo) {
            self.push_vowel(jamo);
        } else {
            self.push_consonant(jamo);
        }
    }

    fn push_consonant(&mut self, jamo: char) {
        match (self.initial, self.medial, self.final_) {
            (Some(_), Some(_), None) if final_index(jamo).is_some() => self.final_ = Some(jamo),
            (Some(_), Some(_), Some(final_)) => match join(&COMPOUND_FINALS, final_, jamo) {
                Some(cluster) => self.final_ = Some(cluster),
                None => self.restart_with(jamo),
            },
            _ => self.restart_with(jamo),
        }
    }

    fn push_vowel(&mut self, jamo: char) {
        match (self.initial, self.medial, self.final_) {
            (Some(_), None, _) => self.medial = Some(jamo),
            (Some(_), Some(final_vowel), None) | (None, Some(final_vowel), None) => {
                match join(&COMPOUND_MEDIALS, final_vowel, jamo) {
                    Some(compound) => self.medial = Some(compound),
                    None => {
                        self.flush();
                        self.medial = Some(jamo);
                    }
                }
            }
            (Some(_), Some(_), Some(final_)) => {
                // The final consonant moves to the next syllable: 각+ㅏ → 가가.
                let (kept, moved) = match split(&COMPOUND_FINALS, final_) {
                    Some((kept, moved)) => (Some(kept), moved),
                    None => (None, final_),
                };
                self.final_ = kept;
                self.flush();
                self.initial = Some(moved);
                self.medial = Some(jamo);
            }
            _ => {
                self.flush();
                self.medial = Some(jamo);
            }
        }
    }

    fn restart_with(&mut self, initial: char) {
        self.flush();
        self.initial = Some(initial);
    }

    fn push_other(&mut self, character: char) {
        self.flush();
        self.out.push(character);
    }

    fn flush(&mut self) {
        let initial = self.initial.take();
        let medial = self.medial.take();
        let final_ = self.final_.take();
        let composed = match (
            initial.and_then(initial_index),
            medial.and_then(medial_index),
        ) {
            (Some(initial), Some(medial)) => {
                let final_ = final_.and_then(final_index).unwrap_or(0);
                Some(Syllable::compose(initial, medial, final_))
            }
            _ => None,
        };
        match composed {
            Some(syllable) => self.out.push(syllable),
            None => self
                .out
                .extend([initial, medial, final_].into_iter().flatten()),
        }
    }

    fn finish(mut self) -> String {
        self.flush();
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_syllables() {
        assert_eq!(initial_consonant('계'), Some('ㄱ'));
        assert_eq!(initial_consonant('산'), Some('ㅅ'));
        assert_eq!(initial_consonant('a'), None);
        assert!(Syllable::of('산').unwrap().has_final());
        assert!(!Syllable::of('사').unwrap().has_final());
        assert!(Syllable::of('사')
            .unwrap()
            .same_opening(Syllable::of('산').unwrap()));
    }

    #[test]
    fn hangul_typed_on_the_english_layout_becomes_keys() {
        assert_eq!(to_qwerty("초개ㅡㄷ"), "chrome");
        assert_eq!(to_qwerty("ㅊㅗㄱㅐㅡㄷ"), "chrome");
        assert_eq!(to_qwerty("ㄴㅁㄹㅁ갸"), "safari");
        // Compound vowels and final clusters take two keys.
        assert_eq!(to_qwerty("왃"), "dhkrt");
        // Shifted jamo give capitals; the matcher lower-cases them.
        assert_eq!(to_qwerty("ㅖ"), "P");
        assert_eq!(to_qwerty("ab 1"), "ab 1");
    }

    #[test]
    fn english_letters_typed_on_the_korean_layout_compose_syllables() {
        assert_eq!(from_qwerty("rPtksrl"), "계산기");
        assert_eq!(from_qwerty("dkssudgktpdy"), "안녕하세요");
        assert_eq!(from_qwerty("zkzkdhxhr"), "카카오톡");
        // A final cluster splits when a vowel follows: 닭+ㅏ → 달가.
        assert_eq!(from_qwerty("ekfrk"), "달가");
        assert_eq!(from_qwerty("ekfr"), "닭");
        // Compound vowels.
        assert_eq!(from_qwerty("dhk"), "와");
        assert_eq!(from_qwerty("dml"), "의");
        // Lone jamo and other characters pass through.
        assert_eq!(from_qwerty("r"), "ㄱ");
        assert_eq!(from_qwerty("k"), "ㅏ");
        assert_eq!(from_qwerty("rr"), "ㄱㄱ");
        assert_eq!(from_qwerty("tm 1"), "스 1");
        // ㄸ cannot end a syllable.
        assert_eq!(from_qwerty("dkE"), "아ㄸ");
    }

    #[test]
    fn round_trips_between_layouts() {
        for word in ["계산기", "카카오톡", "시스템 설정", "닭갈비", "왜"] {
            assert_eq!(from_qwerty(&to_qwerty(word)), word);
        }
    }

    #[test]
    fn recognises_hangul() {
        assert!(contains_hangul("ㅋㄹ"));
        assert!(contains_hangul("a계"));
        assert!(!contains_hangul("chrome"));
        assert!(is_initial_jamo('ㄲ'));
        assert!(!is_initial_jamo('ㄳ'));
    }
}
