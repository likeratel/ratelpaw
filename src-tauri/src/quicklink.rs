//! Quicklinks: named URL templates the user opens from the panel
//! (`Settings.quicklinks` in `CONTRACT.md`).
//!
//! Only `http`, `https` and `mailto` links are accepted. Other schemes
//! (`file:`, `javascript:`, app schemes such as `x-apple…:` or `ms-…:`) are
//! refused when the settings are validated, not merely when a link is
//! opened: a custom scheme hands the text to whatever app registered it,
//! which can start local actions, and nothing in ratelrun can tell a safe
//! one from a dangerous one. Opening one of them is left for an explicit
//! allowlist in a later version.
//!
//! The scheme must be written out at the start of the template, before any
//! `{query}`, so the text a user types can never choose it. The query is
//! encoded as a URL component (as `encodeURIComponent` does) before it
//! replaces `{query}`, and the result is parsed and checked once more just
//! before it is opened.
//!
//! The query can never choose where a link goes: `{query}` may not appear
//! in a web link's authority (`https://{query}.example.com` is refused), a
//! template must lead to the same scheme, host, port and user for two
//! different queries, and the opened URL must lead to the same place as
//! the template does. A query of `.` or `..` is refused where it would be
//! a path segment, since the parser would resolve it away.

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::settings::{has_surrounding_space, is_space};

/// Replaced by the encoded query when a quicklink is opened.
pub const QUERY_PLACEHOLDER: &str = "{query}";
/// Schemes a quicklink may use, written as the template must start.
pub const ALLOWED_PREFIXES: [&str; 3] = ["http://", "https://", "mailto:"];
const ALLOWED_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

pub const MAX_QUICKLINKS: usize = 100;
pub const MAX_ID_CHARS: usize = 64;
pub const MAX_NAME_CHARS: usize = 100;
pub const MAX_URL_CHARS: usize = 2048;
pub const MAX_KEYWORD_CHARS: usize = 32;
/// The longest URL handed to the OS, after the query is substituted.
pub const MAX_OPENED_URL_BYTES: usize = 16 * 1024;
/// Stand in for the query when a template is checked: two different
/// queries must lead to the same place.
const SAMPLE_QUERIES: [&str; 2] = ["ratelrunsamplea", "ratelrunsampleb"];
/// Queries the URL parser would resolve away as path segments.
const DOT_SEGMENTS: [&str; 2] = [".", ".."];

/// One quicklink as stored in `settings.json`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Quicklink {
    /// Letters, digits, `-` and `_`; unique. Part of the result id.
    pub id: String,
    pub name: String,
    /// The URL template; `{query}` marks where the query goes.
    pub url: String,
    /// Typing it followed by a space and a query opens the link at once
    /// (`g rust`). Unique, without spaces, compared case-insensitively.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}

impl Quicklink {
    /// Whether opening it needs a query.
    pub fn needs_query(&self) -> bool {
        self.url.contains(QUERY_PLACEHOLDER)
    }
}

/// The stored quicklinks that can be used, and the positions of the ones
/// dropped: malformed, invalid, a repeated id or keyword, or past
/// `MAX_QUICKLINKS`. Loading uses this so one bad link does not cost the
/// whole settings file; saving stays strict (`validate_all`).
pub fn keep_valid(stored: Vec<serde_json::Value>) -> (Vec<Quicklink>, Vec<usize>) {
    let mut kept: Vec<Quicklink> = Vec::new();
    let mut dropped = Vec::new();
    for (index, value) in stored.into_iter().enumerate() {
        let usable = serde_json::from_value::<Quicklink>(value)
            .ok()
            .filter(|link| kept.len() < MAX_QUICKLINKS && validate(link).is_ok())
            .filter(|link| !clashes(link, &kept));
        match usable {
            Some(link) => kept.push(link),
            None => dropped.push(index),
        }
    }
    (kept, dropped)
}

/// Whether `link` repeats the id or keyword of one of `others`.
fn clashes(link: &Quicklink, others: &[Quicklink]) -> bool {
    let keyword = link.keyword.as_deref().map(fold_keyword);
    others.iter().any(|other| {
        other.id == link.id
            || keyword.is_some() && other.keyword.as_deref().map(fold_keyword) == keyword
    })
}

/// Checks a list of quicklinks as `Settings::validate` does.
pub fn validate_all(quicklinks: &[Quicklink]) -> Result<(), String> {
    if quicklinks.len() > MAX_QUICKLINKS {
        return Err(format!(
            "quicklinks can hold at most {MAX_QUICKLINKS} links."
        ));
    }
    for (index, link) in quicklinks.iter().enumerate() {
        validate(link)?;
        if clashes(link, &quicklinks[..index]) {
            return Err(format!(
                "The quicklink \"{}\" repeats the id or keyword of another.",
                link.name
            ));
        }
    }
    Ok(())
}

/// How keywords are compared: NFC, then lower case. The settings form
/// compares with `normalize("NFC").toLowerCase()`.
pub fn fold_keyword(keyword: &str) -> String {
    keyword.nfc().collect::<String>().to_lowercase()
}

/// Checks one quicklink on its own (not against the others).
pub fn validate(link: &Quicklink) -> Result<(), String> {
    let id_ok = (1..=MAX_ID_CHARS).contains(&link.id.chars().count())
        && link
            .id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    if !id_ok {
        return Err(format!(
            "A quicklink id must be 1 to {MAX_ID_CHARS} letters, digits, - or _."
        ));
    }
    let name_ok = !link.name.is_empty()
        && !has_surrounding_space(&link.name)
        && link.name.chars().count() <= MAX_NAME_CHARS
        && !link.name.chars().any(char::is_control);
    if !name_ok {
        return Err(format!(
            "A quicklink name must be 1 to {MAX_NAME_CHARS} characters without surrounding spaces."
        ));
    }
    if let Some(keyword) = &link.keyword {
        let keyword_ok = !keyword.is_empty()
            && keyword.chars().count() <= MAX_KEYWORD_CHARS
            && !keyword.chars().any(|c| is_space(c) || c.is_control());
        if !keyword_ok {
            return Err(format!(
                "A quicklink keyword must be 1 to {MAX_KEYWORD_CHARS} characters without spaces."
            ));
        }
    }
    validate_template(&link.url)
}

/// A template must start with an allowed scheme, hold no spaces or control
/// characters, and be a valid URL once the query is filled in.
pub fn validate_template(template: &str) -> Result<(), String> {
    if template.is_empty() || template.chars().count() > MAX_URL_CHARS {
        return Err(format!(
            "A quicklink URL must be 1 to {MAX_URL_CHARS} characters."
        ));
    }
    if template.chars().any(|c| is_space(c) || c.is_control()) {
        return Err("A quicklink URL may not contain spaces.".into());
    }
    if !has_allowed_prefix(template) {
        return Err("A quicklink URL must start with http://, https:// or mailto:.".into());
    }
    if authority(template).is_some_and(|authority| authority.contains(QUERY_PLACEHOLDER)) {
        return Err("{query} may not be part of a quicklink's host.".into());
    }
    let [first, second] = SAMPLE_QUERIES.map(|sample| parse_checked(&fill(template, sample)));
    if destination(&first?) != destination(&second?) {
        return Err("{query} may not change where a quicklink leads.".into());
    }
    Ok(())
}

/// The authority of a web template (`user@host:port`), as written: what
/// follows `//` up to the first `/`, `?`, `#` or `\` (which the parser
/// reads as `/` in web links). None for `mailto:`.
fn authority(template: &str) -> Option<&str> {
    let rest = ["http://", "https://"].iter().find_map(|prefix| {
        let start = template.get(..prefix.len())?;
        start
            .eq_ignore_ascii_case(prefix)
            .then(|| &template[prefix.len()..])
    })?;
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// Where a URL leads: scheme, user, password, host and port.
fn destination(url: &url::Url) -> (String, String, Option<String>, Option<String>, Option<u16>) {
    (
        url.scheme().to_owned(),
        url.username().to_owned(),
        url.password().map(str::to_owned),
        url.host_str().map(str::to_owned),
        url.port_or_known_default(),
    )
}

/// Whether `{query}` sits in a web link's path, before any `?` or `#`.
/// (A `mailto:` address is not a path; the parser leaves dots alone there.)
fn query_in_path(template: &str) -> bool {
    if authority(template).is_none() {
        return false;
    }
    let end = template.find(['?', '#']).unwrap_or(template.len());
    template[..end].contains(QUERY_PLACEHOLDER)
}

fn has_allowed_prefix(text: &str) -> bool {
    ALLOWED_PREFIXES.iter().any(|prefix| {
        text.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    })
}

/// The URL to open: the template with `{query}` replaced by the encoded
/// query, parsed and checked again. A template without `{query}` is opened
/// as it is.
pub fn build_url(template: &str, query: Option<&str>) -> Result<String, String> {
    if !has_allowed_prefix(template) {
        return Err("The link does not use an allowed scheme.".into());
    }
    let filled = match query {
        Some(query) => {
            if DOT_SEGMENTS.contains(&query) && query_in_path(template) {
                return Err("That query cannot be opened with this link.".into());
            }
            fill(template, &encode_component(query))
        }
        None => template.to_owned(),
    };
    if filled.len() > MAX_OPENED_URL_BYTES {
        return Err("The link is too long to open.".into());
    }
    let opened = parse_checked(&filled)?;
    let expected = parse_checked(&fill(template, SAMPLE_QUERIES[0]))?;
    if destination(&opened) != destination(&expected) {
        return Err("The query would change where the link leads.".into());
    }
    Ok(opened.into())
}

/// Parses `text` and accepts only the allowed schemes, with a host for
/// web links. Returns the URL as the parser writes it.
pub fn checked_url(text: &str) -> Result<String, String> {
    parse_checked(text).map(Into::into)
}

fn parse_checked(text: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(text).map_err(|_| "The link is not a valid URL.".to_owned())?;
    if !ALLOWED_SCHEMES.contains(&url.scheme()) {
        return Err("The link does not use an allowed scheme.".into());
    }
    let web = url.scheme() != "mailto";
    if web && url.host_str().is_none_or(str::is_empty) {
        return Err("The link has no host.".into());
    }
    Ok(url)
}

fn fill(template: &str, encoded: &str) -> String {
    template.replace(QUERY_PLACEHOLDER, encoded)
}

/// Percent-encodes `text` as a URL component, exactly like JavaScript's
/// `encodeURIComponent`: letters, digits and `-_.!~*'()` stay, every other
/// byte of the UTF-8 text becomes `%XX` (a space is `%20`, never `+`).
pub fn encode_component(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if keep {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: &str, url: &str, keyword: Option<&str>) -> Quicklink {
        Quicklink {
            id: id.into(),
            name: format!("Link {id}"),
            url: url.into(),
            keyword: keyword.map(Into::into),
        }
    }

    #[test]
    fn encodes_like_encode_uri_component() {
        assert_eq!(encode_component("rust lang"), "rust%20lang");
        assert_eq!(
            encode_component("a+b&c=d/e?f#g"),
            "a%2Bb%26c%3Dd%2Fe%3Ff%23g"
        );
        assert_eq!(encode_component("-_.!~*'()"), "-_.!~*'()");
        assert_eq!(encode_component("한글"), "%ED%95%9C%EA%B8%80");
        assert_eq!(encode_component("%20"), "%2520");
        assert_eq!(encode_component("{query}"), "%7Bquery%7D");
        assert_eq!(encode_component(""), "");
    }

    #[test]
    fn fills_the_template_with_the_encoded_query() {
        let template = "https://www.google.com/search?q={query}";
        assert_eq!(
            build_url(template, Some("rust & 한글")).unwrap(),
            "https://www.google.com/search?q=rust%20%26%20%ED%95%9C%EA%B8%80"
        );
        // Every placeholder is replaced; one in the path too.
        assert_eq!(
            build_url("https://example.com/{query}/x?q={query}", Some("a/b")).unwrap(),
            "https://example.com/a%2Fb/x?q=a%2Fb"
        );
        // A query that looks like another URL stays inside its component.
        assert_eq!(
            build_url(template, Some("javascript:alert(1)")).unwrap(),
            "https://www.google.com/search?q=javascript%3Aalert(1)"
        );
        assert_eq!(
            build_url("mailto:{query}", Some("me@example.com")).unwrap(),
            "mailto:me%40example.com"
        );
    }

    #[test]
    fn a_template_without_a_placeholder_opens_as_it_is() {
        assert_eq!(
            build_url("https://github.com/notifications", None).unwrap(),
            "https://github.com/notifications"
        );
        assert!(!link("a", "https://github.com", None).needs_query());
        assert!(link("a", "https://x.com/?q={query}", None).needs_query());
    }

    #[test]
    fn only_web_and_mail_schemes_are_allowed() {
        for ok in [
            "https://www.google.com/search?q={query}",
            "HTTP://example.com",
            "mailto:someone@example.com?subject={query}",
        ] {
            assert!(validate_template(ok).is_ok(), "{ok}");
        }
        for refused in [
            "javascript:alert({query})",
            "file:///etc/passwd",
            "x-apple.systempreferences:com.apple.preference",
            "ms-settings:privacy",
            "ftp://example.com",
            "data:text/html,<script>",
            "vscode://file/{query}",
            "{query}",
            "//example.com",
            "https:example.com",
            "https://",
            "https://exa mple.com",
            "https://example.com/\n",
            "",
        ] {
            assert!(validate_template(refused).is_err(), "{refused:?}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        assert!(validate_template(&long).is_err());
    }

    #[test]
    fn the_final_url_is_checked_again() {
        assert!(build_url("javascript:alert(1)", None).is_err());
        assert!(build_url("https://", None).is_err());
        assert!(checked_url("file:///tmp/x").is_err());
        assert!(checked_url("https://example.com").is_ok());
        let huge = "가".repeat(2000);
        assert!(build_url("https://example.com/?q={query}", Some(&huge)).is_err());
    }

    #[test]
    fn validates_ids_names_keywords_and_uniqueness() {
        let ok = vec![
            link(
                "google",
                "https://www.google.com/search?q={query}",
                Some("g"),
            ),
            link("gh", "https://github.com", None),
        ];
        assert!(validate_all(&ok).is_ok());
        assert!(validate_all(&[]).is_ok());
        for bad_id in [
            "",
            "with space",
            "slash/",
            "콜론",
            &"a".repeat(MAX_ID_CHARS + 1),
        ] {
            assert!(
                validate_all(&[link(bad_id, "https://a.com", None)]).is_err(),
                "{bad_id}"
            );
        }
        for bad_keyword in ["", "g g", "\t", &"k".repeat(MAX_KEYWORD_CHARS + 1)] {
            assert!(
                validate_all(&[link("a", "https://a.com", Some(bad_keyword))]).is_err(),
                "{bad_keyword:?}"
            );
        }
        let mut named = link("a", "https://a.com", None);
        named.name = " padded".into();
        assert!(validate_all(&[named]).is_err());
        let duplicate_id = vec![
            link("a", "https://a.com", None),
            link("a", "https://b.com", None),
        ];
        assert!(validate_all(&duplicate_id).is_err());
        let duplicate_keyword = vec![
            link("a", "https://a.com", Some("G")),
            link("b", "https://b.com", Some("g")),
        ];
        assert!(validate_all(&duplicate_keyword).is_err());
        let many: Vec<Quicklink> = (0..=MAX_QUICKLINKS)
            .map(|index| link(&format!("l{index}"), "https://a.com", None))
            .collect();
        assert!(validate_all(&many).is_err());
    }

    #[test]
    fn the_query_cannot_choose_the_host() {
        for refused in [
            "https://{query}.example.com",
            "https://{query}",
            "https://example.com{query}",
            "https://example.com:{query}/",
            "https://{query}@example.com/",
            "https://user:{query}@example.com/",
            "HTTPS://EXAMPLE.COM{query}",
        ] {
            assert!(validate_template(refused).is_err(), "{refused}");
        }
        for ok in [
            "https://example.com/{query}",
            "https://example.com?{query}",
            "https://example.com#{query}",
            // The parser reads a backslash as `/`: the query is in the path.
            "https://example.com\\{query}",
            "https://example.com/a/{query}/b?q={query}",
            "mailto:{query}",
            "mailto:me@example.com?subject={query}",
        ] {
            assert!(validate_template(ok).is_ok(), "{ok}");
        }
        // A query cannot carry another host into a path either.
        assert_eq!(
            build_url("https://example.com/{query}", Some("//evil.com")).unwrap(),
            "https://example.com/%2F%2Fevil.com"
        );
        assert_eq!(
            build_url("https://example.com/{query}", Some("@evil.com")).unwrap(),
            "https://example.com/%40evil.com"
        );
    }

    #[test]
    fn a_dot_query_is_refused_in_the_path_only() {
        let path = "https://example.com/docs/{query}";
        for dots in [".", ".."] {
            assert!(build_url(path, Some(dots)).is_err(), "{dots}");
            assert!(build_url("https://example.com/?q={query}", Some(dots)).is_ok());
            assert!(build_url("https://example.com/#{query}", Some(dots)).is_ok());
        }
        // A mail address is not a path: `.` stays as it is.
        assert_eq!(build_url("mailto:{query}", Some(".")).unwrap(), "mailto:.");
        assert_eq!(
            build_url(path, Some("...")).unwrap(),
            "https://example.com/docs/..."
        );
        // An encoded dot stays encoded: the parser never sees a dot segment.
        assert_eq!(
            build_url(path, Some("%2e%2e")).unwrap(),
            "https://example.com/docs/%252e%252e"
        );
    }

    #[test]
    fn keywords_are_unique_after_normalization() {
        // "é" composed and decomposed are the same keyword.
        let composed = vec![
            link("a", "https://a.com", Some("caf\u{e9}")),
            link("b", "https://b.com", Some("CAFE\u{301}")),
        ];
        assert!(validate_all(&composed).is_err());
        assert_eq!(fold_keyword("CAFE\u{301}"), "caf\u{e9}");
    }

    #[test]
    fn a_byte_order_mark_counts_as_space_as_in_javascript() {
        let mut named = link("a", "https://a.com", None);
        named.name = "\u{feff}Name".into();
        assert!(validate_all(&[named]).is_err());
        assert!(validate_all(&[link("a", "https://a.com", Some("k\u{feff}"))]).is_err());
        assert!(validate_template("https://a.com/\u{feff}").is_err());
    }

    #[test]
    fn names_and_keywords_are_counted_in_characters() {
        // 100 characters outside the BMP: 200 UTF-16 units, still allowed.
        let mut named = link("a", "https://a.com", Some(&"😀".repeat(MAX_KEYWORD_CHARS)));
        named.name = "😀".repeat(MAX_NAME_CHARS);
        assert!(validate_all(&[named.clone()]).is_ok());
        named.name.push('😀');
        assert!(validate_all(&[named]).is_err());
    }

    #[test]
    fn loading_keeps_the_usable_links_and_counts_the_rest() {
        let stored = vec![
            serde_json::json!({ "id": "a", "name": "A", "url": "https://a.com", "keyword": "k" }),
            serde_json::json!({ "id": "b", "name": "B", "url": "javascript:alert(1)" }),
            serde_json::json!({ "id": "c", "name": "C", "url": "https://c.com", "icon": "x" }),
            serde_json::json!("not a link"),
            serde_json::json!({ "id": "a", "name": "Again", "url": "https://d.com" }),
            serde_json::json!({ "id": "e", "name": "E", "url": "https://e.com", "keyword": "K" }),
            serde_json::json!({ "id": "f", "name": "F", "url": "https://f.com/{query}" }),
        ];
        let (kept, dropped) = keep_valid(stored);
        let ids: Vec<&str> = kept.iter().map(|link| link.id.as_str()).collect();
        assert_eq!(ids, ["a", "f"]);
        assert_eq!(dropped, [1, 2, 3, 4, 5]);
        assert!(validate_all(&kept).is_ok());
        let many: Vec<serde_json::Value> = (0..MAX_QUICKLINKS + 2)
            .map(|index| serde_json::json!({ "id": format!("l{index}"), "name": "L", "url": "https://a.com" }))
            .collect();
        let (kept, dropped) = keep_valid(many);
        assert_eq!(kept.len(), MAX_QUICKLINKS);
        assert_eq!(dropped, [MAX_QUICKLINKS, MAX_QUICKLINKS + 1]);
    }

    #[test]
    fn serializes_without_an_absent_keyword() {
        let json = serde_json::to_value(link("gh", "https://github.com", None)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "id": "gh", "name": "Link gh", "url": "https://github.com" })
        );
        let extra =
            serde_json::json!({ "id": "a", "name": "A", "url": "https://a.com", "icon": "x" });
        assert!(serde_json::from_value::<Quicklink>(extra).is_err());
    }
}
