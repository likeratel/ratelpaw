//! The `@ratelrun.*` header of a script command.
//!
//! A header is a run of comment lines near the top of the file:
//!
//! ```text
//! #!/bin/bash
//! # @ratelrun.title Say Hello
//! # @ratelrun.description Greets someone
//! # @ratelrun.mode output
//! # @ratelrun.argument Name
//! # @ratelrun.keywords greet, hello
//! # @ratelrun.timeout 10
//! ```
//!
//! Comment lines may start with `#`, `//`, `--`, `REM` or `::` (so shell,
//! Python, PowerShell, JavaScript, Lua/SQL and batch files can all carry
//! one). Only the first `MAX_HEADER_LINES` lines of the first
//! `MAX_HEADER_BYTES` bytes are read. A file without a title is not a
//! script command. `parse` is a pure function of the text.

use std::time::Duration;

/// Bytes read from the start of a file to find its header.
pub const MAX_HEADER_BYTES: usize = 8 * 1024;
/// Lines looked at for header fields.
pub const MAX_HEADER_LINES: usize = 40;
pub const MAX_TITLE_CHARS: usize = 100;
pub const MAX_DESCRIPTION_CHARS: usize = 200;
pub const MAX_PLACEHOLDER_CHARS: usize = 60;
pub const MAX_KEYWORDS: usize = 10;
pub const MAX_KEYWORD_CHARS: usize = 32;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_TIMEOUT: Duration = Duration::from_secs(300);
/// Used when `@ratelrun.argument` has no placeholder text.
pub const DEFAULT_PLACEHOLDER: &str = "Argument";

const FIELD_PREFIX: &str = "@ratelrun.";
const BYTE_ORDER_MARK: char = '\u{feff}';

/// How a script's result is shown.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    /// The panel shows the output and the exit code.
    #[default]
    Output,
    /// The panel hides on success; a failure is shown as a notice.
    Silent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Header {
    pub title: String,
    pub description: Option<String>,
    pub mode: Mode,
    /// The placeholder of the script's one optional argument, if it takes one.
    pub argument: Option<String>,
    pub keywords: Vec<String>,
    pub timeout: Duration,
}

/// The header of a script, or `None` if it has no `@ratelrun.title`.
/// Unknown fields are ignored; the first occurrence of a field wins; bad
/// values fall back to the defaults (an unknown mode is `output`, a
/// timeout that is not a whole number of seconds is 30 s, and one above
/// 300 s is 300 s).
pub fn parse(text: &str) -> Option<Header> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let mut title = None;
    let mut description = None;
    let mut mode = None;
    let mut argument = None;
    let mut keywords = None;
    let mut timeout = None;
    for line in text.lines().take(MAX_HEADER_LINES) {
        let Some((key, value)) = field(line) else {
            continue;
        };
        match key {
            "title" if title.is_none() => title = clean(value, MAX_TITLE_CHARS),
            "description" if description.is_none() => {
                description = clean(value, MAX_DESCRIPTION_CHARS)
            }
            "mode" if mode.is_none() => mode = Some(parse_mode(value)),
            "argument" if argument.is_none() => {
                argument = Some(
                    clean(value, MAX_PLACEHOLDER_CHARS)
                        .unwrap_or_else(|| DEFAULT_PLACEHOLDER.to_owned()),
                )
            }
            "keywords" if keywords.is_none() => keywords = Some(parse_keywords(value)),
            "timeout" if timeout.is_none() => timeout = Some(parse_timeout(value)),
            _ => {}
        }
    }
    Some(Header {
        title: title?,
        description,
        mode: mode.unwrap_or_default(),
        argument,
        keywords: keywords.unwrap_or_default(),
        timeout: timeout.unwrap_or(DEFAULT_TIMEOUT),
    })
}

/// `("title", "Say Hello")` for `# @ratelrun.title Say Hello`.
fn field(line: &str) -> Option<(&str, &str)> {
    let body = strip_comment(line.trim())?.trim_start();
    let rest = body.strip_prefix(FIELD_PREFIX)?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(rest.len());
    let (key, value) = rest.split_at(end);
    // `@ratelrun.titles` is not `title`: the key must end at a space.
    if key.is_empty() || !(value.is_empty() || value.starts_with(char::is_whitespace)) {
        return None;
    }
    Some((key, value.trim()))
}

/// The text after a comment marker, or `None` if the line is not a comment.
fn strip_comment(line: &str) -> Option<&str> {
    for marker in ["#", "//", "--", "::"] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest);
        }
    }
    // Batch `REM`, in any case, then a space or the end of the line; also
    // `@REM`, which does not echo.
    let line = line.strip_prefix('@').unwrap_or(line);
    let head = line.get(..3)?;
    if !head.eq_ignore_ascii_case("rem") {
        return None;
    }
    let rest = &line[3..];
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest)
}

/// Trimmed, without control characters, cut to `max` characters; `None`
/// when nothing is left.
fn clean(value: &str, max: usize) -> Option<String> {
    let cleaned: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect();
    let cleaned = cleaned.trim();
    (!cleaned.is_empty()).then(|| cleaned.to_owned())
}

fn parse_mode(value: &str) -> Mode {
    if value.eq_ignore_ascii_case("silent") {
        Mode::Silent
    } else {
        Mode::Output
    }
}

/// Comma or space separated, at most `MAX_KEYWORDS` of `MAX_KEYWORD_CHARS`.
fn parse_keywords(value: &str) -> Vec<String> {
    value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter_map(|word| clean(word, MAX_KEYWORD_CHARS))
        .take(MAX_KEYWORDS)
        .collect()
}

fn parse_timeout(value: &str) -> Duration {
    // A trailing "s" is allowed ("10s").
    let digits = value.strip_suffix(['s', 'S']).unwrap_or(value).trim();
    match digits.parse::<u64>() {
        Ok(0) | Err(_) => DEFAULT_TIMEOUT,
        Ok(seconds) => Duration::from_secs(seconds).min(MAX_TIMEOUT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_field() {
        let header = parse(
            "#!/bin/bash\n\
             # @ratelrun.title Say Hello\n\
             # @ratelrun.description Greets someone\n\
             # @ratelrun.mode silent\n\
             # @ratelrun.argument Name\n\
             # @ratelrun.keywords greet, hello  wave\n\
             # @ratelrun.timeout 10\n\
             echo \"Hello, $1\"\n",
        )
        .unwrap();
        assert_eq!(
            header,
            Header {
                title: "Say Hello".into(),
                description: Some("Greets someone".into()),
                mode: Mode::Silent,
                argument: Some("Name".into()),
                keywords: vec!["greet".into(), "hello".into(), "wave".into()],
                timeout: Duration::from_secs(10),
            }
        );
    }

    #[test]
    fn a_title_alone_gets_the_defaults() {
        let header = parse("# @ratelrun.title Minimal\n").unwrap();
        assert_eq!(header.mode, Mode::Output);
        assert_eq!(header.argument, None);
        assert!(header.keywords.is_empty());
        assert_eq!(header.timeout, DEFAULT_TIMEOUT);
        assert_eq!(header.description, None);
    }

    #[test]
    fn accepts_every_comment_style() {
        for line in [
            "# @ratelrun.title T",
            "#@ratelrun.title T",
            "// @ratelrun.title T",
            "-- @ratelrun.title T",
            ":: @ratelrun.title T",
            "REM @ratelrun.title T",
            "rem @ratelrun.title T",
            "@REM @ratelrun.title T",
            "   # @ratelrun.title T   ",
        ] {
            assert_eq!(parse(line).map(|h| h.title).as_deref(), Some("T"), "{line}");
        }
    }

    #[test]
    fn ignores_fields_outside_comments_and_lookalikes() {
        for text in [
            "",
            "echo hello",
            "@ratelrun.title Not a comment",
            "x = \"# @ratelrun.title In a string\"",
            "REMARK @ratelrun.title Not REM",
            "# @ratelrun.titles Wrong key",
            "# @ratelrun.title",
            "# @ratelrun.title    ",
            "# @ratelrun.description No title",
            "/ @ratelrun.title One slash",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn handles_bom_crlf_and_batch_files() {
        let header = parse(
            "\u{feff}@echo off\r\nREM @ratelrun.title Backup\r\nREM @ratelrun.mode SILENT\r\necho done\r\n",
        )
        .unwrap();
        assert_eq!(header.title, "Backup");
        assert_eq!(header.mode, Mode::Silent);
        let powershell = parse("\u{feff}# @ratelrun.title PS\r\nparam($name)\r\n").unwrap();
        assert_eq!(powershell.title, "PS");
    }

    #[test]
    fn only_the_top_of_the_file_counts() {
        let mut text = "echo\n".repeat(MAX_HEADER_LINES);
        text.push_str("# @ratelrun.title Too Late\n");
        assert_eq!(parse(&text), None);
        let mut text = "echo\n".repeat(MAX_HEADER_LINES - 1);
        text.push_str("# @ratelrun.title Just In Time\n");
        assert_eq!(parse(&text).unwrap().title, "Just In Time");
    }

    #[test]
    fn the_first_occurrence_of_a_field_wins() {
        let header = parse(
            "# @ratelrun.title First\n# @ratelrun.title Second\n# @ratelrun.mode silent\n# @ratelrun.mode output\n",
        )
        .unwrap();
        assert_eq!(header.title, "First");
        assert_eq!(header.mode, Mode::Silent);
    }

    #[test]
    fn bad_values_fall_back_to_defaults() {
        let header = parse(
            "# @ratelrun.title T\n# @ratelrun.mode fullscreen\n# @ratelrun.timeout soon\n# @ratelrun.argument\n# @ratelrun.unknown x\n",
        )
        .unwrap();
        assert_eq!(header.mode, Mode::Output);
        assert_eq!(header.timeout, DEFAULT_TIMEOUT);
        assert_eq!(header.argument.as_deref(), Some(DEFAULT_PLACEHOLDER));
        for (value, expected) in [
            ("0", DEFAULT_TIMEOUT),
            ("-5", DEFAULT_TIMEOUT),
            ("1.5", DEFAULT_TIMEOUT),
            ("99999999999999999999999", DEFAULT_TIMEOUT),
            ("10s", Duration::from_secs(10)),
            ("300", MAX_TIMEOUT),
            ("301", MAX_TIMEOUT),
            ("86400", MAX_TIMEOUT),
            ("1", Duration::from_secs(1)),
        ] {
            let text = format!("# @ratelrun.title T\n# @ratelrun.timeout {value}\n");
            assert_eq!(parse(&text).unwrap().timeout, expected, "{value}");
        }
    }

    #[test]
    fn long_lines_and_garbage_are_cut_not_fatal() {
        let long_title = format!("# @ratelrun.title {}\n", "가".repeat(10_000));
        let header = parse(&long_title).unwrap();
        assert_eq!(header.title.chars().count(), MAX_TITLE_CHARS);
        let keywords = format!(
            "# @ratelrun.title T\n# @ratelrun.keywords {} {}\n",
            (0..50)
                .map(|i| format!("k{i}"))
                .collect::<Vec<_>>()
                .join(","),
            "x".repeat(500)
        );
        let header = parse(&keywords).unwrap();
        assert_eq!(header.keywords.len(), MAX_KEYWORDS);
        // Control characters never reach a title.
        let header = parse("# @ratelrun.title A\u{7}B\u{1b}[31mC\n").unwrap();
        assert_eq!(header.title, "AB[31mC");
        // Arbitrary bytes, decoded lossily, never panic.
        let bytes: Vec<u8> = (0..=255u8).cycle().take(MAX_HEADER_BYTES).collect();
        let _ = parse(&String::from_utf8_lossy(&bytes));
        let _ = parse("\0\0\0# @ratelrun.title \0");
        assert_eq!(parse("# @ratelrun.title \0").map(|h| h.title), None);
        let _ = parse(&"\n".repeat(100_000));
        let _ = parse(&"#".repeat(100_000));
    }
}
