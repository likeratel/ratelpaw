//! Windows input source ids (see _Input source_ in `CONTRACT.md`).
//!
//! A keyboard layout is `hkl:<8 lower-case hex digits>`, the low 32 bits
//! of its `HKL` as `GetKeyboardLayoutList` gives it (`hkl:04090409` for US
//! English). A Korean layout (language 0x0412) is an IME with two modes,
//! listed instead of the layout itself: `hkl:<hex>:hangul` (Hangul input,
//! `IME_CMODE_NATIVE` on) and `hkl:<hex>:alpha` (Latin letters, off).
//! Pure text handling, so it is tested on every platform.

/// The primary language id of Korean (`LANG_KOREAN`).
const LANG_KOREAN: u32 = 0x12;
const PREFIX: &str = "hkl:";
const HANGUL: &str = "hangul";
const ALPHA: &str = "alpha";
const HKL_HEX_DIGITS: usize = 8;

/// A Korean IME's mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KoreanMode {
    Hangul,
    Alpha,
}

/// What an id names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowsSource {
    /// The low 32 bits of the `HKL`.
    pub layout: u32,
    /// Set for a Korean IME's mode, `None` for a plain layout.
    pub mode: Option<KoreanMode>,
}

/// Whether the layout's language (the low word's primary language) is
/// Korean, so it is listed as two IME modes.
pub fn is_korean(layout: u32) -> bool {
    layout & 0x3ff == LANG_KOREAN
}

pub fn format(source: WindowsSource) -> String {
    let base = format!("{PREFIX}{:08x}", source.layout);
    match source.mode {
        None => base,
        Some(KoreanMode::Hangul) => format!("{base}:{HANGUL}"),
        Some(KoreanMode::Alpha) => format!("{base}:{ALPHA}"),
    }
}

/// The source an id names, or `None` for an id that is not of this form
/// (another platform's, or made up). A mode is accepted only on a Korean
/// layout, and a Korean layout only with a mode.
pub fn parse(id: &str) -> Option<WindowsSource> {
    let rest = id.strip_prefix(PREFIX)?;
    let (hex, mode) = match rest.split_once(':') {
        Some((hex, HANGUL)) => (hex, Some(KoreanMode::Hangul)),
        Some((hex, ALPHA)) => (hex, Some(KoreanMode::Alpha)),
        Some(_) => return None,
        None => (rest, None),
    };
    let well_formed = hex.len() == HKL_HEX_DIGITS
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !well_formed {
        return None;
    }
    let layout = u32::from_str_radix(hex, 16).ok()?;
    (mode.is_some() == is_korean(layout)).then_some(WindowsSource { layout, mode })
}

/// The ids listed for one installed layout: the layout itself, or a Korean
/// IME's two modes.
pub fn ids_of(layout: u32) -> Vec<WindowsSource> {
    if is_korean(layout) {
        [KoreanMode::Hangul, KoreanMode::Alpha]
            .into_iter()
            .map(|mode| WindowsSource {
                layout,
                mode: Some(mode),
            })
            .collect()
    } else {
        vec![WindowsSource { layout, mode: None }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_and_korean_modes_round_trip() {
        let us = WindowsSource {
            layout: 0x0409_0409,
            mode: None,
        };
        assert_eq!(format(us), "hkl:04090409");
        assert_eq!(parse("hkl:04090409"), Some(us));
        let dvorak = WindowsSource {
            layout: 0xf002_0409,
            mode: None,
        };
        assert_eq!(parse(&format(dvorak)), Some(dvorak));
        let hangul = WindowsSource {
            layout: 0x0412_0412,
            mode: Some(KoreanMode::Hangul),
        };
        assert_eq!(format(hangul), "hkl:04120412:hangul");
        assert_eq!(parse("hkl:04120412:hangul"), Some(hangul));
        assert_eq!(
            parse("hkl:04120412:alpha").and_then(|source| source.mode),
            Some(KoreanMode::Alpha)
        );
    }

    #[test]
    fn other_ids_are_refused() {
        for id in [
            "",
            "hkl:",
            "hkl:0409",
            "hkl:004090409",
            "hkl:0409040G",
            "hkl:04090409:hangul",
            "hkl:04120412",
            "hkl:04120412:latin",
            "hkl:04120412:hangul:x",
            "HKL:04090409",
            "hkl:04090409 ",
            "com.apple.keylayout.ABC",
        ] {
            assert_eq!(parse(id), None, "{id}");
        }
    }

    #[test]
    fn a_korean_layout_is_listed_as_its_two_modes() {
        let ids: Vec<String> = ids_of(0x0412_0412).into_iter().map(format).collect();
        assert_eq!(ids, ["hkl:04120412:hangul", "hkl:04120412:alpha"]);
        let ids: Vec<String> = ids_of(0x0409_0409).into_iter().map(format).collect();
        assert_eq!(ids, ["hkl:04090409"]);
        assert!(is_korean(0xe001_0412));
        assert!(!is_korean(0x0412_0409));
    }
}
