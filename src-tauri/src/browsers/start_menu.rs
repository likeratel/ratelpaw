//! The pure part of reading browsers from the Windows registry, compiled
//! everywhere so it is tested on every platform.
//!
//! Browsers register under `SOFTWARE\Clients\StartMenuInternet\<key>` (in
//! `HKEY_CURRENT_USER` or `HKEY_LOCAL_MACHINE`): the key's default value is
//! the name, `shell\open\command` the command line that starts it, and
//! `Capabilities\URLAssociations` the ProgId it uses for `https`. The
//! user's default for `https` is a ProgId under
//! `Shell\Associations\UrlAssociations\https\UserChoiceLatest` (newer
//! Windows 11 builds) or else `...\https\UserChoice`.

#![cfg_attr(not(windows), allow(dead_code))]

/// One `StartMenuInternet` entry as read from the registry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    /// The key name ("Google Chrome", "FIREFOX.EXE").
    pub key: String,
    /// The default value, or None.
    pub name: Option<String>,
    /// `shell\open\command`.
    pub command: Option<String>,
    /// `Capabilities\URLAssociations` → `https`.
    pub https_prog_id: Option<String>,
}

/// The executable a `shell\open\command` line starts: the quoted path
/// (`"C:\…\chrome.exe" --flag`) or, unquoted, everything up to the first
/// `.exe` that ends a word, followed by whitespace or the end
/// (`C:\Program Files\…\iexplore.exe`; `C:\a.exec\b.exe` is not cut
/// at `a.exe`). Only `.exe` paths on a
/// drive (`C:\…`) are accepted: a `\\server` share (UNC, including
/// `\\?\` and `\\.\` device paths) is refused, since starting a program
/// from the network on each web search is never what a registration means.
pub fn executable(command: &str) -> Option<String> {
    let command = command.trim();
    let path = if let Some(rest) = command.strip_prefix('"') {
        &rest[..rest.find('"')?]
    } else {
        &command[..unquoted_exe_end(command)?]
    };
    let lower = path.to_ascii_lowercase();
    let bytes = path.as_bytes();
    let drive =
        bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    let usable = drive
        && lower.ends_with(".exe")
        && !path.contains('"')
        && !path.chars().any(char::is_control);
    usable.then(|| path.to_owned())
}

/// Where the first `.exe` followed by whitespace or the end of `command`
/// ends.
fn unquoted_exe_end(command: &str) -> Option<usize> {
    const EXE: &str = ".exe";
    let lower = command.to_ascii_lowercase();
    lower.match_indices(EXE).find_map(|(start, _)| {
        let end = start + EXE.len();
        let ends_word = command[end..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace);
        ends_word.then_some(end)
    })
}

/// Where the user's default for `https` may be, in the order read:
/// `(path under HKEY_CURRENT_USER, value name)`. Newer Windows 11 builds
/// keep it in `UserChoiceLatest`, either as its `ProgId` value or in its
/// `ProgId` subkey's `ProgId` value; older ones (and many current ones) in
/// `UserChoice`. The first that has a ProgId wins.
pub const USER_CHOICES: [(&str, &str); 3] = [
    (
        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoiceLatest",
        "ProgId",
    ),
    (
        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoiceLatest\ProgId",
        "ProgId",
    ),
    (
        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
        "ProgId",
    ),
];

/// The first ProgId found at `USER_CHOICES`, read by `read`.
pub fn user_choice(read: impl Fn(&str, &str) -> Option<String>) -> Option<String> {
    USER_CHOICES.iter().find_map(|(path, value)| {
        read(path, value)
            .map(|prog_id| prog_id.trim().to_owned())
            .filter(|prog_id| !prog_id.is_empty())
    })
}

/// The key of the default browser: the entry whose `https` ProgId is the
/// user's choice, else the one whose executable is what that ProgId's own
/// `shell\open\command` starts (`prog_id_command`), compared ignoring case.
pub fn default_key(
    entries: &[Entry],
    user_choice: Option<&str>,
    prog_id_command: Option<&str>,
) -> Option<String> {
    let choice = user_choice?.trim();
    if choice.is_empty() {
        return None;
    }
    if let Some(entry) = entries.iter().find(|entry| {
        entry
            .https_prog_id
            .as_deref()
            .is_some_and(|prog_id| prog_id.trim().eq_ignore_ascii_case(choice))
    }) {
        return Some(entry.key.clone());
    }
    let wanted = executable(prog_id_command?)?;
    entries
        .iter()
        .find(|entry| {
            entry
                .command
                .as_deref()
                .and_then(executable)
                .is_some_and(|exe| exe.eq_ignore_ascii_case(&wanted))
        })
        .map(|entry| entry.key.clone())
}

/// Entries of the current user's list first, then the machine's; a key in
/// both is listed once, from the user's. Entries without a usable
/// executable are left out.
pub fn merge(user: Vec<Entry>, machine: Vec<Entry>) -> Vec<(Entry, String)> {
    let mut merged: Vec<(Entry, String)> = Vec::new();
    for entry in user.into_iter().chain(machine) {
        let Some(exe) = entry.command.as_deref().and_then(executable) else {
            continue;
        };
        if merged
            .iter()
            .any(|(other, _)| other.key.eq_ignore_ascii_case(&entry.key))
        {
            continue;
        }
        merged.push((entry, exe));
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, command: &str, prog_id: Option<&str>) -> Entry {
        Entry {
            key: key.into(),
            name: Some(key.into()),
            command: Some(command.into()),
            https_prog_id: prog_id.map(Into::into),
        }
    }

    #[test]
    fn reads_the_executable_from_a_command_line() {
        assert_eq!(
            executable(r#""C:\Program Files\Google\Chrome\Application\chrome.exe""#).as_deref(),
            Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
        );
        assert_eq!(
            executable(r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint -url "%1""#)
                .as_deref(),
            Some(r"C:\Program Files\Mozilla Firefox\firefox.exe")
        );
        assert_eq!(
            executable(r"C:\Program Files\Internet Explorer\iexplore.exe").as_deref(),
            Some(r"C:\Program Files\Internet Explorer\iexplore.exe")
        );
        assert_eq!(
            executable(r"C:\Tools\Browser.EXE --new-window").as_deref(),
            Some(r"C:\Tools\Browser.EXE")
        );
        // Only an `.exe` that ends a word ends the path.
        assert_eq!(
            executable(r"C:\a.exec\b.exe -url %1").as_deref(),
            Some(r"C:\a.exec\b.exe")
        );
        assert_eq!(
            executable(r"C:\Tools.exe\Browser.exe").as_deref(),
            Some(r"C:\Tools.exe\Browser.exe")
        );
        for refused in [
            r#""\\server\share\browser.exe""#,
            r"\\server\share\browser.exe",
            r#""\\?\C:\Browser\browser.exe""#,
            r#""\\.\C:\Browser\browser.exe""#,
            "",
            "chrome.exe",
            r#""chrome.exe" %1"#,
            r#""C:\Program Files\Browser\browser.bat""#,
            r#""C:\unterminated.exe"#,
            r"C:\no-extension",
            r"C:\a.exec\b.exes",
            "rundll32.exe url.dll,FileProtocolHandler %1",
        ] {
            assert_eq!(executable(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn finds_the_default_by_prog_id_or_executable() {
        let entries = vec![
            entry(
                "Google Chrome",
                r#""C:\Program Files\Google\Chrome\Application\chrome.exe""#,
                Some("ChromeHTML"),
            ),
            entry(
                "Microsoft Edge",
                r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe""#,
                Some("MSEdgeHTM"),
            ),
            entry(
                "FIREFOX.EXE",
                r#""C:\Program Files\Mozilla Firefox\firefox.exe""#,
                None,
            ),
        ];
        assert_eq!(
            default_key(&entries, Some("chromehtml"), None).as_deref(),
            Some("Google Chrome")
        );
        // Firefox registers its ProgId elsewhere: matched by executable.
        assert_eq!(
            default_key(
                &entries,
                Some("FirefoxURL-308046B0AF4A39CB"),
                Some(r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint -url "%1""#)
            )
            .as_deref(),
            Some("FIREFOX.EXE")
        );
        assert_eq!(default_key(&entries, Some("Unknown"), None), None);
        assert_eq!(default_key(&entries, None, None), None);
        assert_eq!(default_key(&entries, Some("  "), None), None);
    }

    #[test]
    fn reads_the_user_choice_from_the_newest_place_first() {
        let latest = USER_CHOICES[0].0;
        let latest_key = USER_CHOICES[1].0;
        let older = USER_CHOICES[2].0;
        assert!(latest.ends_with(r"\https\UserChoiceLatest"));
        assert!(latest_key.ends_with(r"\https\UserChoiceLatest\ProgId"));
        assert!(older.ends_with(r"\https\UserChoice"));
        let registry = |entries: &'static [(&'static str, &'static str)]| {
            move |path: &str, value: &str| {
                assert_eq!(value, "ProgId");
                entries
                    .iter()
                    .find(|(at, _)| *at == path)
                    .map(|(_, prog_id)| (*prog_id).to_owned())
            }
        };
        let all: &'static [(&str, &str)] = &[
            (USER_CHOICES[0].0, "ChromeHTML"),
            (USER_CHOICES[1].0, "FirefoxURL"),
            (USER_CHOICES[2].0, "MSEdgeHTM"),
        ];
        assert_eq!(user_choice(registry(all)).as_deref(), Some("ChromeHTML"));
        let subkey: &'static [(&str, &str)] = &[
            (USER_CHOICES[0].0, "  "),
            (USER_CHOICES[1].0, "FirefoxURL"),
            (USER_CHOICES[2].0, "MSEdgeHTM"),
        ];
        assert_eq!(user_choice(registry(subkey)).as_deref(), Some("FirefoxURL"));
        let old: &'static [(&str, &str)] = &[(USER_CHOICES[2].0, "MSEdgeHTM")];
        assert_eq!(user_choice(registry(old)).as_deref(), Some("MSEdgeHTM"));
        assert_eq!(user_choice(registry(&[])), None);
    }

    #[test]
    fn the_users_entries_come_first_and_once() {
        let user = vec![entry(
            "Firefox",
            r#""C:\Users\me\AppData\Local\Firefox\firefox.exe""#,
            None,
        )];
        let machine = vec![
            entry(
                "FIREFOX",
                r#""C:\Program Files\Mozilla Firefox\firefox.exe""#,
                None,
            ),
            entry("Broken", "not a command", None),
            entry(
                "Google Chrome",
                r#""C:\Program Files\Google\Chrome\Application\chrome.exe""#,
                None,
            ),
        ];
        let merged = merge(user, machine);
        let found: Vec<(&str, &str)> = merged
            .iter()
            .map(|(entry, exe)| (entry.key.as_str(), exe.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("Firefox", r"C:\Users\me\AppData\Local\Firefox\firefox.exe"),
                (
                    "Google Chrome",
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe"
                ),
            ]
        );
    }
}
