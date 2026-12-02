//! macOS apps: `.app` bundles in the standard folders, their names in the
//! user's language plus English and Korean, and their icons.

use std::{
    fs,
    path::{Path, PathBuf},
};

use objc2::{rc::autoreleasepool, AllocAnyThread};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace,
    NSGraphicsContext, NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSFileManager, NSPoint, NSRect, NSSize, NSString};
use unicode_normalization::UnicodeNormalization;

use super::{usable, AppEntry, APP_SCAN_DEPTH, MAX_APPS};
use crate::{
    bundle_plist,
    launcher::{files::spotlight, icons, scan},
};

const BUNDLE_EXTENSION: &str = ".app";
/// Localizations whose names are added as aliases, so an app is found by
/// its English and Korean names whatever the system language.
const ALIAS_LANGUAGES: [&str; 2] = ["en", "ko"];
/// Older bundles name their localization folders after the language.
const LEGACY_LANGUAGE_FOLDERS: [(&str, &str); 2] = [("en", "English"), ("ko", "Korean")];
const NAME_KEYS: [&str; 2] = ["CFBundleDisplayName", "CFBundleName"];
/// The system's own apps outside the Applications folders (Finder, Dock,
/// Installer, Archive Utility, ...). Indexed for search only: browsers are
/// still looked for in `roots` alone.
const CORE_SERVICES: &str = "/System/Library/CoreServices";

/// `/Applications` (with Utilities), `/System/Applications` and
/// `~/Applications`, a few folder levels deep.
pub fn roots(home: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = home {
        roots.push(home.join("Applications"));
    }
    roots
}

pub fn scan(home: Option<&Path>) -> Vec<AppEntry> {
    let limits = scan::Limits {
        max_depth: APP_SCAN_DEPTH,
        max_entries: MAX_APPS,
    };
    let bundles = scan::walk(&search_roots(home), limits, |entry| {
        if entry.is_dir && is_bundle_name(entry.name) {
            scan::Visit::Collect
        } else if entry.is_dir {
            scan::Visit::Descend
        } else {
            scan::Visit::Skip
        }
    });
    let entries = bundles
        .iter()
        .filter_map(|bundle| autoreleasepool(|_| describe(bundle)))
        .collect();
    usable(entries)
}

/// `roots` plus CoreServices: the folders whose apps search offers.
fn search_roots(home: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = roots(home);
    roots.push(PathBuf::from(CORE_SERVICES));
    roots
}

/// The name without its `.app` extension, if it has one (any case).
fn bundle_stem(name: &str) -> Option<&str> {
    let split = name.len().checked_sub(BUNDLE_EXTENSION.len())?;
    let (stem, extension) = (name.get(..split)?, name.get(split..)?);
    (!stem.is_empty() && extension.eq_ignore_ascii_case(BUNDLE_EXTENSION)).then_some(stem)
}

fn is_bundle_name(name: &str) -> bool {
    bundle_stem(name).is_some()
}

fn strip_bundle_extension(name: &str) -> &str {
    bundle_stem(name).unwrap_or(name)
}

fn nfc(text: &str) -> String {
    text.trim().nfc().collect()
}

pub(crate) fn describe(bundle: &Path) -> Option<AppEntry> {
    let file_name = bundle.file_name()?.to_str()?;
    let stem = nfc(strip_bundle_extension(file_name));
    let title = display_name(bundle)
        .map(|name| nfc(strip_bundle_extension(&name)))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| stem.clone());
    let mut aliases: Vec<String> = Vec::new();
    let mut add = |name: String| {
        let name = nfc(&name);
        if !name.is_empty() && name != title && !aliases.contains(&name) {
            aliases.push(name);
        }
    };
    add(stem);
    let contents = bundle.join("Contents");
    if let Some(info) = read_plist(&contents.join("Info.plist")) {
        bundle_names(&info).into_iter().for_each(&mut add);
    }
    localized_names(&contents.join("Resources"))
        .into_iter()
        .for_each(&mut add);
    let modified = fs::metadata(contents.join("Info.plist"))
        .or_else(|_| fs::metadata(bundle))
        .and_then(|metadata| metadata.modified())
        .ok();
    Some(AppEntry {
        path: bundle.to_path_buf(),
        title,
        aliases,
        icon: Some(icons::icon_id(bundle, modified)),
    })
}

/// The name Finder shows, localized for the user (계산기 for Calculator).
/// Spotlight's display name follows the user's language; the file manager's
/// follows this process's localizations, so it is only the fallback for
/// apps Spotlight has not indexed.
fn display_name(bundle: &Path) -> Option<String> {
    spotlight::display_name(bundle).or_else(|| {
        let path = NSString::from_str(bundle.to_str()?);
        let name = NSFileManager::defaultManager().displayNameAtPath(&path);
        Some(name.to_string())
    })
}

fn read_plist(path: &Path) -> Option<plist::Value> {
    bundle_plist::read(path)
}

fn bundle_names(dictionary: &plist::Value) -> Vec<String> {
    let Some(dictionary) = dictionary.as_dictionary() else {
        return Vec::new();
    };
    NAME_KEYS
        .iter()
        .filter_map(|key| dictionary.get(key)?.as_string())
        .map(str::to_owned)
        .collect()
}

/// English and Korean bundle names from `InfoPlist.loctable` (current
/// system apps) or `<language>.lproj/InfoPlist.strings`.
fn localized_names(resources: &Path) -> Vec<String> {
    if let Some(table) = read_plist(&resources.join("InfoPlist.loctable")) {
        let Some(table) = table.as_dictionary() else {
            return Vec::new();
        };
        return ALIAS_LANGUAGES
            .iter()
            .filter_map(|language| table.get(language))
            .flat_map(bundle_names)
            .collect();
    }
    let mut names = Vec::new();
    for (language, legacy) in LEGACY_LANGUAGE_FOLDERS {
        for folder in [language, legacy] {
            let path = resources.join(format!("{folder}.lproj/InfoPlist.strings"));
            if let Some(found) = read_strings(&path) {
                names.extend(found);
                break;
            }
        }
    }
    names
}

/// A `.strings` file is either a compiled property list or text
/// (`"key" = "value";`, usually UTF-16).
fn read_strings(path: &Path) -> Option<Vec<String>> {
    let bytes = bundle_plist::read_bounded(path)?;
    if let Ok(value) = plist::Value::from_reader(std::io::Cursor::new(&bytes)) {
        if value.as_dictionary().is_some() {
            return Some(bundle_names(&value));
        }
    }
    let text = decode_text(&bytes)?;
    let pairs = strings::parse(&text);
    Some(
        NAME_KEYS
            .iter()
            .filter_map(|key| {
                pairs
                    .iter()
                    .find(|(found, _)| found == key)
                    .map(|(_, value)| value.clone())
            })
            .collect(),
    )
}

/// UTF-16 with a byte order mark, or UTF-8.
fn decode_text(bytes: &[u8]) -> Option<String> {
    let units = |big_endian: bool| -> Vec<u16> {
        let (pairs, _odd) = bytes[2..].as_chunks::<2>();
        pairs
            .iter()
            .map(|&pair| {
                if big_endian {
                    u16::from_be_bytes(pair)
                } else {
                    u16::from_le_bytes(pair)
                }
            })
            .collect()
    };
    match bytes {
        [0xFF, 0xFE, ..] => String::from_utf16(&units(false)).ok(),
        [0xFE, 0xFF, ..] => String::from_utf16(&units(true)).ok(),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// Renders the icon Finder shows for `path` as a square PNG.
pub fn render_icon(path: &Path, pixels: u32) -> Option<Vec<u8>> {
    let path = NSString::from_str(path.to_str()?);
    let side = isize::try_from(pixels).ok()?;
    autoreleasepool(|_| {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&path);
        // SAFETY: null planes ask AppKit to allocate the pixel buffer; the
        // other arguments describe 8-bit RGBA, which AppKit supports.
        let bitmap = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                side,
                side,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                0,
                0,
            )
        }?;
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
        let size = f64::from(pixels);
        // The graphics state is per thread; this draws into the bitmap only.
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        image.drawInRect_fromRect_operation_fraction(
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size, size)),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
            NSCompositingOperation::SourceOver,
            1.0,
        );
        context.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        // SAFETY: an empty dictionary is a valid set of PNG properties.
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        Some(png.to_vec())
    })
}

/// A reader for text `.strings` files: `"key" = "value";` pairs with
/// C-style comments. Unquoted words are accepted as keys or values.
mod strings {
    pub fn parse(text: &str) -> Vec<(String, String)> {
        let mut tokens = Tokens {
            chars: text.chars().peekable(),
        };
        let mut pairs = Vec::new();
        while let Some(key) = tokens.next_token() {
            let Some(Token::Equals) = tokens.next_token() else {
                break;
            };
            let Some(Token::Text(value)) = tokens.next_token() else {
                break;
            };
            if let Token::Text(key) = key {
                pairs.push((key, value));
            }
            if !matches!(tokens.next_token(), Some(Token::Semicolon)) {
                break;
            }
        }
        pairs
    }

    #[derive(Debug, PartialEq)]
    enum Token {
        Text(String),
        Equals,
        Semicolon,
    }

    struct Tokens<'a> {
        chars: std::iter::Peekable<std::str::Chars<'a>>,
    }

    impl Tokens<'_> {
        fn skip_space_and_comments(&mut self) {
            loop {
                while self.chars.next_if(|c| c.is_whitespace()).is_some() {}
                let mut lookahead = self.chars.clone();
                match (lookahead.next(), lookahead.next()) {
                    (Some('/'), Some('*')) => {
                        self.chars.nth(1);
                        let mut previous = '\0';
                        for character in self.chars.by_ref() {
                            if previous == '*' && character == '/' {
                                break;
                            }
                            previous = character;
                        }
                    }
                    (Some('/'), Some('/')) => {
                        for character in self.chars.by_ref() {
                            if character == '\n' {
                                break;
                            }
                        }
                    }
                    _ => return,
                }
            }
        }

        fn next_token(&mut self) -> Option<Token> {
            self.skip_space_and_comments();
            match self.chars.next()? {
                '=' => Some(Token::Equals),
                ';' => Some(Token::Semicolon),
                '"' => self.quoted().map(Token::Text),
                first => {
                    let mut word = String::from(first);
                    while let Some(character) = self
                        .chars
                        .next_if(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
                    {
                        word.push(character);
                    }
                    Some(Token::Text(word))
                }
            }
        }

        fn quoted(&mut self) -> Option<String> {
            let mut text = String::new();
            loop {
                match self.chars.next()? {
                    '"' => return Some(text),
                    '\\' => match self.chars.next()? {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'U' | 'u' => {
                            let digits: String = (0..4).filter_map(|_| self.chars.next()).collect();
                            let code = u32::from_str_radix(&digits, 16).ok()?;
                            text.push(char::from_u32(code)?);
                        }
                        other => text.push(other),
                    },
                    character => text.push(character),
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_pairs_comments_and_escapes() {
            let text = r#"
                /* Localized versions of Info.plist keys */
                CFBundleName = "카카오톡";
                // A line comment
                "CFBundleDisplayName" = "Say \"hi\"\U0021";
            "#;
            assert_eq!(
                parse(text),
                [
                    ("CFBundleName".to_owned(), "카카오톡".to_owned()),
                    ("CFBundleDisplayName".to_owned(), "Say \"hi\"!".to_owned()),
                ]
            );
        }

        #[test]
        fn stops_at_malformed_input() {
            assert_eq!(parse(r#""a" = "b"; "c" "d";"#), [("a".into(), "b".into())]);
            assert!(parse("\"unterminated").is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_also_scans_core_services() {
        let home = Path::new("/Users/me");
        let search = search_roots(Some(home));
        assert_eq!(search[..search.len() - 1], roots(Some(home))[..]);
        assert_eq!(search.last(), Some(&PathBuf::from(CORE_SERVICES)));
        assert!(!roots(Some(home)).contains(&PathBuf::from(CORE_SERVICES)));
    }

    #[test]
    fn recognises_bundle_names() {
        assert!(is_bundle_name("Safari.app"));
        assert!(is_bundle_name("Odd.APP"));
        assert!(!is_bundle_name(".app"));
        assert!(!is_bundle_name("notes.txt"));
        assert_eq!(strip_bundle_extension("계산기.app"), "계산기");
        // Decomposed names: the byte before ".app" may be inside a character.
        let decomposed: String = "보기".nfd().collect();
        assert!(!is_bundle_name(&decomposed));
        assert_eq!(strip_bundle_extension(&decomposed), decomposed);
        assert!(!is_bundle_name("가.ap"));
    }

    #[test]
    fn decodes_utf16_strings_files() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "CFBundleName = \"카카오톡\";".encode_utf16() {
            bytes.extend(unit.to_le_bytes());
        }
        let text = decode_text(&bytes).unwrap();
        assert_eq!(
            strings::parse(&text),
            [("CFBundleName".to_owned(), "카카오톡".to_owned())]
        );
    }

    #[test]
    fn describes_a_bundle_from_its_plists() {
        let root = tempfile::tempdir().unwrap();
        let bundle = root.path().join("Talk.app");
        let resources = bundle.join("Contents/Resources");
        fs::create_dir_all(resources.join("ko.lproj")).unwrap();
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleName".into(), "Talk".into());
        plist::Value::Dictionary(info)
            .to_file_xml(bundle.join("Contents/Info.plist"))
            .unwrap();
        fs::write(
            resources.join("ko.lproj/InfoPlist.strings"),
            "CFBundleDisplayName = \"토크\";",
        )
        .unwrap();
        let entry = describe(&bundle).unwrap();
        assert_eq!(entry.path, bundle);
        assert!(entry.names().any(|name| name == "토크"));
        assert!(entry.names().any(|name| name == "Talk"));
        assert_eq!(entry.icon.as_deref().map(str::len), Some(16));
    }

    #[test]
    fn reads_names_from_a_loctable() {
        let root = tempfile::tempdir().unwrap();
        let mut korean = plist::Dictionary::new();
        korean.insert("CFBundleDisplayName".into(), "계산기".into());
        let mut french = plist::Dictionary::new();
        french.insert("CFBundleDisplayName".into(), "Calculette".into());
        let mut table = plist::Dictionary::new();
        table.insert("ko".into(), korean.into());
        table.insert("fr".into(), french.into());
        plist::Value::Dictionary(table)
            .to_file_binary(root.path().join("InfoPlist.loctable"))
            .unwrap();
        assert_eq!(localized_names(root.path()), ["계산기"]);
    }

    /// Reads the real `/Applications` folders. Run with
    /// `cargo test -- --ignored real_apps`.
    #[test]
    #[ignore = "reads the apps installed on this Mac"]
    fn real_apps_include_safari_and_calculator() {
        let started = std::time::Instant::now();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let apps = scan(home.as_deref());
        eprintln!("{} apps in {:?}", apps.len(), started.elapsed());
        let find = |path: &str| apps.iter().find(|entry| entry.path == Path::new(path));
        let safari = find("/Applications/Safari.app").expect("Safari is indexed");
        assert_eq!(safari.title, "Safari");
        let calculator =
            find("/System/Applications/Calculator.app").expect("Calculator is indexed");
        eprintln!("Calculator: {} {:?}", calculator.title, calculator.aliases);
        let korean_system = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("ko"));
        if korean_system {
            assert_eq!(calculator.title, "계산기");
        }
        assert!(calculator.names().any(|name| name == "계산기"));
        assert!(calculator.names().any(|name| name == "Calculator"));
        assert!(apps
            .iter()
            .any(|entry| entry.path.starts_with("/System/Applications/Utilities")));
        let finder = find("/System/Library/CoreServices/Finder.app").expect("Finder is indexed");
        assert!(apps.iter().any(|entry| entry
            .path
            .starts_with("/System/Library/CoreServices/Applications")));
        eprintln!("Finder: {} {:?}", finder.title, finder.aliases);
        assert!(finder.names().any(|name| name == "Finder"));
    }

    #[test]
    #[ignore = "renders an icon with AppKit"]
    fn real_icon_renders_as_png() {
        let png =
            render_icon(Path::new("/System/Applications/Calculator.app"), 64).expect("an icon");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        eprintln!("Calculator icon: {} bytes", png.len());
    }
}
