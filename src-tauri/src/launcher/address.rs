//! A web address typed into the launcher (`url:<key>`).
//!
//! A query that is a web address offers one row: "Open bbstudio.cc" above
//! the URL it opens (`https://bbstudio.cc`). Running it opens that URL in
//! the default browser (`Action::OpenUrl`, which checks it again) and
//! hides the panel. Nothing is sent while the user types. An exact title
//! (an app named `zoom.us`) still comes first, the address right after it
//! (see `SCORE`).
//!
//! An address is, with no whitespace or control character anywhere:
//!
//! - `http://` or `https://` (any case) and a URL with a host: what the
//!   user typed is taken as a URL, so its host is not checked further
//!   (`http://intranet`, `https://[::1]:8443`). A user name or password
//!   (`https://user@host`) or port 0 means no row.
//! - Without a scheme: a host, an optional `:port` (1–65535), then
//!   anything after a `/`, `?` or `#`. The host is `localhost`, an IPv4
//!   address of four decimal octets 0–255 without leading zeros
//!   (`192.168.0.1`; `3.14` and `1.2.3` are numbers, not hosts), or a
//!   domain of at least two labels whose last one is a top-level domain in
//!   IANA's list (`TLDS`): each label 1–63 letters, digits or hyphens, not
//!   starting or ending with a hyphen, 253 characters in all. Case does not
//!   matter (`BBSTUDIO.CC`). A domain with other letters (`네이버.한국`) is
//!   converted to its ASCII form (IDNA, through the `url` crate) first and
//!   checked as that (`xn--3e0b707e` is in the list). So `file.txt` and
//!   `node.js` are no address, and neither is anything with `@` before the
//!   path (`user@host`, `mailto:a@b.com`), another scheme (`ftp://…`), an
//!   IPv6 address or a single label (`bbstudio`).
//!
//! Without a scheme, `localhost` and IPv4 addresses that only reach this
//! computer or a local network (loopback, private, link-local, shared
//! `100.64.0.0/10`, `0.0.0.0`) get `http://`: development servers and
//! routers rarely serve HTTPS. Every other host gets `https://`.
//!
//! The URL opened is the one the `url` crate parses, so a non-ASCII host
//! opens, and is shown, in its ASCII form (`https://xn--…`), which also
//! shows look-alike letters for what they are. The `/` the parser adds to
//! an address without a path is left out of the subtitle only.
//!
//! As with translation, the URL is bound to the row's key (a hash of it)
//! when the row is shown, so the UI never sends a URL. A run is not
//! counted for ranking: the key comes from what was typed, which must not
//! end up in `usage.json`.
//!
//! `TLDS` is IANA's list of top-level domains
//! (<https://data.iana.org/TLD/tlds-alpha-by-domain.txt>), version
//! 2026120100 (1,435 domains), kept next to this file and also read by the
//! UI's fake bridge.

use std::{
    collections::HashSet,
    net::Ipv4Addr,
    sync::{LazyLock, Mutex, MutexGuard},
};

use sha2::{Digest, Sha256};
use url::{Host, Url};

use super::{
    action::Action, matcher, usage, web::Targets, Candidate, Locale, Provider, Query, ResultKind,
};

pub const PROVIDER_ID: &str = "url";
/// Just below an exact title, even one never used, and above every other
/// match, even with the largest usage boost: an app, command or script
/// named exactly what was typed (`zoom.us`, `draw.io`) stays first and the
/// address comes second; otherwise the address comes first. Below the
/// calculator too, though no query is both: an address has a letter or `:`
/// or is four dotted numbers, none of which is arithmetic.
const SCORE: matcher::Score = matcher::EXACT - 1;
const _: () = assert!(SCORE < matcher::EXACT);
const _: () = assert!(SCORE > matcher::PREFIX + usage::MAX_BOOST);
/// Hex digits of the key: 64 bits of the hash.
const KEY_HEX_DIGITS: usize = 16;
/// The longest label of a domain name (RFC 1035).
const MAX_LABEL_LENGTH: usize = 63;
/// The longest domain name, without a final dot (RFC 1035).
const MAX_DOMAIN_LENGTH: usize = 253;
/// IANA's list: a `#` comment line, then one upper-case domain per line.
const TLD_LIST: &str = include_str!("tlds-alpha-by-domain.txt");

static TLDS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    TLD_LIST
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_ascii_lowercase)
        .collect()
});

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What an address opens, and how it is shown.
#[derive(Debug, PartialEq, Eq)]
struct Address {
    /// The URL handed to the browser.
    url: String,
    /// The URL shown under the title.
    shown: String,
}

/// The address `text` (already trimmed) names, or None when it is not one.
fn address(text: &str) -> Option<Address> {
    if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let url = match explicit_scheme(text) {
        Some(_) => with_scheme(text)?,
        None => without_scheme(text)?,
    };
    let opened = url.as_str().to_owned();
    // The parser adds `/` to an address without a path; it is not shown
    // unless typed.
    let added_slash = url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
        && !text.ends_with('/');
    let shown = match opened.strip_suffix('/') {
        Some(stripped) if added_slash => stripped.to_owned(),
        _ => opened.clone(),
    };
    Some(Address { url: opened, shown })
}

/// `http` or `https` when `text` starts with it and `://`, in any case.
fn explicit_scheme(text: &str) -> Option<&'static str> {
    ["https", "http"].into_iter().find(|scheme| {
        text.get(..scheme.len() + 3)
            .is_some_and(|head| head.eq_ignore_ascii_case(&format!("{scheme}://")))
    })
}

/// A URL typed with its scheme: any host, but no user information or port 0.
fn with_scheme(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    let has_host = url.host_str().is_some_and(|host| !host.is_empty());
    let has_user = !url.username().is_empty() || url.password().is_some();
    (has_host && !has_user && url.port() != Some(0)).then_some(url)
}

/// A host checked here, its ASCII form, and the scheme it gets.
fn without_scheme(text: &str) -> Option<Url> {
    let authority_end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let (authority, rest) = text.split_at(authority_end);
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port_number(port)?)),
        None => (authority, None),
    };
    let (ascii_host, scheme) = checked_host(host)?;
    let port = port.map(|port| format!(":{port}")).unwrap_or_default();
    let url = Url::parse(&format!("{scheme}://{ascii_host}{port}{rest}")).ok()?;
    // What opens is the host that was checked.
    (url.host_str() == Some(ascii_host.as_str()) && url.username().is_empty()).then_some(url)
}

/// A port of 1–65535, digits only.
fn port_number(text: &str) -> Option<u16> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>().ok().filter(|port| *port != 0)
}

/// The host in lower-case ASCII and the scheme it gets, or None when it is
/// not `localhost`, an IPv4 address or a domain under a known TLD.
fn checked_host(host: &str) -> Option<(String, &'static str)> {
    if host.eq_ignore_ascii_case("localhost") {
        return Some(("localhost".into(), "http"));
    }
    if host.is_ascii() {
        if host
            .split('.')
            .all(|label| label.bytes().all(|byte| byte.is_ascii_digit()))
        {
            let ip = ipv4(host)?;
            let scheme = if is_local(ip) { "http" } else { "https" };
            return Some((ip.to_string(), scheme));
        }
        let lower = host.to_ascii_lowercase();
        return is_known_domain(&lower).then_some((lower, "https"));
    }
    // `Host::parse` would decode `%2E` into a dot; an ASCII host may not
    // hold `%` either.
    if host.contains('%') {
        return None;
    }
    // Only an ASCII IPv4 address counts as one.
    match Host::parse(host).ok()? {
        Host::Domain(ascii) if ascii.is_ascii() && is_known_domain(&ascii) => {
            Some((ascii, "https"))
        }
        _ => None,
    }
}

/// Four decimal octets 0–255, without leading zeros (`010` would be read
/// as octal by URL parsers).
fn ipv4(host: &str) -> Option<Ipv4Addr> {
    let octets: Vec<&str> = host.split('.').collect();
    if octets.len() != 4 {
        return None;
    }
    let mut parsed = [0_u8; 4];
    for (slot, octet) in parsed.iter_mut().zip(&octets) {
        if octet.is_empty() || (octet.len() > 1 && octet.starts_with('0')) {
            return None;
        }
        *slot = octet.parse().ok()?;
    }
    Some(Ipv4Addr::from(parsed))
}

/// Reaches only this computer or a local network.
fn is_local(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    // 100.64.0.0/10, the shared address space (carrier NAT, Tailscale).
    let shared = first == 100 && (64..128).contains(&second);
    ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified() || shared
}

/// A lower-case ASCII domain of two labels or more under a known TLD.
fn is_known_domain(domain: &str) -> bool {
    if domain.len() > MAX_DOMAIN_LENGTH {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| is_label(label))
        && labels.last().is_some_and(|tld| TLDS.contains(*tld))
}

fn is_label(label: &str) -> bool {
    (1..=MAX_LABEL_LENGTH).contains(&label.len())
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}

fn key(url: &str) -> String {
    Sha256::digest(url.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()[..KEY_HEX_DIGITS]
        .to_owned()
}

fn title(typed: &str, locale: Locale) -> String {
    match locale {
        Locale::En => format!("Open {typed}"),
        Locale::Ko => format!("{typed} 열기"),
    }
}

pub struct Addresses {
    targets: Mutex<Targets<String>>,
}

impl Addresses {
    pub fn new() -> Self {
        Self {
            targets: Mutex::new(Targets::new()),
        }
    }
}

impl Default for Addresses {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for Addresses {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        let Some(Address { url, shown }) = address(&query.raw) else {
            return Vec::new();
        };
        let key = key(&url);
        lock(&self.targets).bind(&key, url);
        vec![Candidate {
            key,
            title: title(&query.raw, query.locale),
            subtitle: Some(shown),
            kind: ResultKind::Url,
            icon: None,
            revealable: false,
            argument: None,
            score: SCORE,
        }]
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        lock(&self.targets).get(key).cloned().map(Action::OpenUrl)
    }

    fn counts_use(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::calculator::Calculator;

    /// The subtitle shown for `text`, or None when it offers no row.
    fn shown(text: &str) -> Option<String> {
        address(text).map(|address| address.shown)
    }

    fn opened(text: &str) -> Option<String> {
        address(text).map(|address| address.url)
    }

    fn assert_shown(text: &str, expected: &str) {
        assert_eq!(shown(text).as_deref(), Some(expected), "{text:?}");
    }

    fn assert_none(text: &str) {
        assert_eq!(address(text), None, "{text:?}");
    }

    #[derive(serde::Deserialize)]
    struct Case {
        input: String,
        shown: Option<String>,
    }

    /// The table the UI's fake bridge is tested against too
    /// (`src/bridge/fakeAddress.test.ts`), so both answer alike.
    #[test]
    fn the_shared_cases() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("address-cases.json")).expect("valid cases");
        assert!(cases.len() > 50);
        for case in cases {
            assert_eq!(shown(&case.input), case.shown, "{:?}", case.input);
        }
    }

    #[test]
    fn the_list_is_iana_s() {
        assert_eq!(TLDS.len(), 1435);
        for tld in ["com", "cc", "kr", "net", "xn--3e0b707e", "zip"] {
            assert!(TLDS.contains(tld), "{tld}");
        }
        for not_tld in ["js", "txt", "local", "version", ""] {
            assert!(!TLDS.contains(not_tld), "{not_tld}");
        }
    }

    #[test]
    fn domains_under_a_known_tld_get_https() {
        assert_shown("bbstudio.cc", "https://bbstudio.cc");
        assert_eq!(
            opened("bbstudio.cc").as_deref(),
            Some("https://bbstudio.cc/")
        );
        assert_shown("naver.com", "https://naver.com");
        assert_shown("docs.github.com/pulls", "https://docs.github.com/pulls");
        assert_shown("example.co.kr?q=1", "https://example.co.kr/?q=1");
        assert_shown("example.com#top", "https://example.com/#top");
        assert_shown("medium.com/@someone", "https://medium.com/@someone");
        assert_shown("my-site.dev:8443/a", "https://my-site.dev:8443/a");
        // Known limit: some file names end in a top-level domain.
        assert_shown("readme.md", "https://readme.md");
    }

    #[test]
    fn case_and_a_trailing_slash() {
        assert_shown("BBSTUDIO.CC", "https://bbstudio.cc");
        assert_shown("BbStudio.Cc/Path", "https://bbstudio.cc/Path");
        assert_shown("bbstudio.cc/", "https://bbstudio.cc/");
    }

    #[test]
    fn ports_are_1_to_65535() {
        assert_shown("example.com:1", "https://example.com:1");
        assert_shown("example.com:65535", "https://example.com:65535");
        // The default port is dropped by the parser.
        assert_shown("example.com:443", "https://example.com");
        for text in [
            "example.com:0",
            "example.com:65536",
            "example.com:",
            "example.com:+80",
            "example.com:80:80",
            "localhost:0",
        ] {
            assert_none(text);
        }
    }

    #[test]
    fn localhost_and_local_addresses_get_http() {
        assert_shown("localhost", "http://localhost");
        assert_shown("localhost:3000", "http://localhost:3000");
        assert_shown("LOCALHOST:3000/api?x=1", "http://localhost:3000/api?x=1");
        assert_shown("192.168.0.1", "http://192.168.0.1");
        assert_shown("192.168.0.1:8080", "http://192.168.0.1:8080");
        assert_shown("10.0.0.1", "http://10.0.0.1");
        assert_shown("127.0.0.1:5173/", "http://127.0.0.1:5173/");
        assert_shown("172.16.5.4", "http://172.16.5.4");
        assert_shown("169.254.1.1", "http://169.254.1.1");
        assert_shown("100.64.0.1", "http://100.64.0.1");
        assert_shown("0.0.0.0:8000", "http://0.0.0.0:8000");
        assert_shown("8.8.8.8", "https://8.8.8.8");
        assert_shown("255.255.255.255", "https://255.255.255.255");
    }

    #[test]
    fn numbers_are_not_addresses() {
        for text in [
            "3.14",
            "1.2.3",
            "1.2.3.4.5",
            "256.1.1.1",
            "192.168.0.01",
            "192.168..1",
            "1",
        ] {
            assert_none(text);
        }
    }

    #[test]
    fn explicit_http_or_https_is_taken_as_typed() {
        assert_shown("https://bbstudio.cc", "https://bbstudio.cc");
        assert_shown("http://bbstudio.cc", "http://bbstudio.cc");
        assert_shown("HTTPS://BBSTUDIO.CC/A", "https://bbstudio.cc/A");
        assert_shown("https://bbstudio.cc/", "https://bbstudio.cc/");
        // No TLD check once the scheme is typed.
        assert_shown("http://intranet", "http://intranet");
        assert_shown("http://localhost:3000", "http://localhost:3000");
        assert_shown("https://node.js", "https://node.js");
        assert_shown("https://[::1]:8443", "https://[::1]:8443");
        for text in [
            "https://",
            "http://user@example.com",
            "https://user:secret@example.com",
            "https://example.com:0",
            "https://example.com:65536",
            "https:// example.com",
            "https:example.com",
        ] {
            assert_none(text);
        }
    }

    #[test]
    fn other_schemes_and_user_information_are_not_addresses() {
        for text in [
            "mailto:someone@example.com",
            "ftp://example.com",
            "file:///etc/hosts",
            "javascript:alert(1)",
            "user@example.com",
            "user@host",
            "user:pass@example.com",
        ] {
            assert_none(text);
        }
    }

    #[test]
    fn file_names_and_words_are_not_addresses() {
        for text in [
            "file.txt",
            "node.js",
            "bbstudio",
            "Safari",
            "example.local",
            "",
            "bbstudio.cc and more",
            "bbstudio.cc\t",
            "naver.com\u{7}",
            "[::1]:8080",
        ] {
            assert_none(text);
        }
    }

    #[test]
    fn labels_follow_the_rules() {
        assert_none("-bad.com");
        assert_none("bad-.com");
        assert_none("a..com");
        assert_none(".example.com");
        assert_none("example.com.");
        assert_none("ex_ample.com");
        assert_none("bbstudio.cc\\evil.com");
        assert_none("bbstudio%2Ecc");
        let longest = "a".repeat(MAX_LABEL_LENGTH);
        assert_shown(&format!("{longest}.com"), &format!("https://{longest}.com"));
        assert_none(&format!("{}.com", "a".repeat(MAX_LABEL_LENGTH + 1)));
        // 253 characters in all at most.
        let label = "a".repeat(49);
        let domain = format!("a{label}.{label}.{label}.{label}.{label}.com");
        assert_eq!(domain.len(), 254);
        assert_none(&domain);
        assert_shown(&domain[1..], &format!("https://{}", &domain[1..]));
        assert_shown("a-b.c-d.com", "https://a-b.c-d.com");
        assert_shown(
            "xn--950bt9s8xi.xn--3e0b707e",
            "https://xn--950bt9s8xi.xn--3e0b707e",
        );
    }

    #[test]
    fn international_domains_are_checked_in_ascii() {
        assert_shown("네이버.한국", "https://xn--950bt9s8xi.xn--3e0b707e");
        assert_shown(
            "네이버.com/검색",
            "https://xn--950bt9s8xi.com/%EA%B2%80%EC%83%89",
        );
        assert_none("네이버.없음");
        assert_none("네이버");
    }

    #[test]
    fn the_calculator_and_addresses_never_both_answer() {
        for text in ["bbstudio.cc", "192.168.0.1", "localhost:3000", "1.2.3.4"] {
            assert!(
                Calculator.search(&Query::new(text, Locale::En)).is_empty(),
                "{text:?}"
            );
        }
        for text in ["1+1", "3.14*2", "1,000.5"] {
            assert_none(text);
        }
    }

    #[test]
    fn the_row_opens_the_bound_url_and_is_not_counted() {
        let addresses = Addresses::new();
        let found = addresses.search(&Query::new("  bbstudio.cc ", Locale::En));
        assert_eq!(found.len(), 1);
        let row = &found[0];
        assert_eq!(row.title, "Open bbstudio.cc");
        assert_eq!(row.subtitle.as_deref(), Some("https://bbstudio.cc"));
        assert_eq!(row.kind, ResultKind::Url);
        assert_eq!(row.score, matcher::EXACT - 1);
        assert_eq!(
            addresses.resolve(&row.key),
            Some(Action::OpenUrl("https://bbstudio.cc/".into()))
        );
        assert_eq!(addresses.resolve("0123456789abcdef"), None);
        assert!(!addresses.counts_use());
        let korean = addresses.search(&Query::new("bbstudio.cc", Locale::Ko));
        assert_eq!(korean[0].title, "bbstudio.cc 열기");
        assert!(addresses
            .search(&Query::new("file.txt", Locale::En))
            .is_empty());
    }
}
