/**
 * The web address row as the core finds it (`launcher/address.rs`), for
 * the fake bridge. It reads the same IANA list of top-level domains
 * (`tlds-alpha-by-domain.txt`, imported raw) and parses with the WHATWG
 * `URL` parser, as the core's `url` crate does, so it answers the same:
 * `http://` or `https://` and any host; otherwise `localhost`, an IPv4
 * address of four octets 0–255 without leading zeros, or a domain of two
 * labels or more under a listed top-level domain, converted to ASCII first
 * (`네이버.한국` → `xn--950bt9s8xi.xn--3e0b707e`), with an optional port
 * 1–65535 and anything after `/`, `?` or `#`. No whitespace, control
 * characters or user information. Both are tested against one table of
 * cases (`launcher/address-cases.json`). `localhost` and local IPv4 addresses get
 * `http://`, everything else `https://`.
 */
import TLD_LIST from "../../src-tauri/src/launcher/tlds-alpha-by-domain.txt?raw";

const MAX_LABEL_LENGTH = 63;
const MAX_DOMAIN_LENGTH = 253;
const MAX_PORT = 65535;

const TLDS: ReadonlySet<string> = new Set(
  TLD_LIST.split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "" && !line.startsWith("#"))
    .map((line) => line.toLowerCase()),
);

/** The size of the list, for tests. */
export const FAKE_TLD_COUNT = TLDS.size;

export interface FakeAddress {
  /** The URL handed to the browser. */
  readonly url: string;
  /** The URL shown under the title. */
  readonly shown: string;
}

/** The address `text` (already trimmed) names, or null when it is not one. */
export function fakeAddress(text: string): FakeAddress | null {
  // Rust's `char::is_whitespace` and `char::is_control`, exactly.
  if (text === "" || /[\p{White_Space}\p{Cc}]/u.test(text)) return null;
  const url = /^https?:\/\//i.test(text)
    ? withScheme(text)
    : withoutScheme(text);
  if (url === null) return null;
  const opened = url.href;
  // The parser adds `/` to an address without a path; not shown unless typed.
  const addedSlash =
    url.pathname === "/" &&
    url.search === "" &&
    url.hash === "" &&
    !opened.endsWith("?") &&
    !opened.endsWith("#") &&
    !text.endsWith("/");
  return {
    url: opened,
    shown: addedSlash && opened.endsWith("/") ? opened.slice(0, -1) : opened,
  };
}

function parse(text: string): URL | null {
  try {
    return new URL(text);
  } catch {
    return null;
  }
}

function withScheme(text: string): URL | null {
  const url = parse(text);
  if (url === null || url.hostname === "") return null;
  if (url.username !== "" || url.password !== "") return null;
  return url.port === "0" ? null : url;
}

function withoutScheme(text: string): URL | null {
  const end = text.search(/[/?#]/u);
  const authority = end === -1 ? text : text.slice(0, end);
  const rest = end === -1 ? "" : text.slice(end);
  const colon = authority.indexOf(":");
  const host = colon === -1 ? authority : authority.slice(0, colon);
  let port = "";
  if (colon !== -1) {
    const digits = authority.slice(colon + 1);
    if (!/^\d+$/u.test(digits)) return null;
    const number = Number(digits);
    if (number < 1 || number > MAX_PORT) return null;
    port = `:${number}`;
  }
  const checked = checkedHost(host);
  if (checked === null) return null;
  const url = parse(`${checked.scheme}://${checked.host}${port}${rest}`);
  if (url === null || url.hostname !== checked.host || url.username !== "")
    return null;
  return url;
}

function checkedHost(
  host: string,
): { readonly host: string; readonly scheme: "http" | "https" } | null {
  if (host.toLowerCase() === "localhost")
    return { host: "localhost", scheme: "http" };
  if (/^[\x00-\x7f]*$/u.test(host)) {
    if (host.split(".").every((label) => /^\d*$/u.test(label))) {
      const octets = ipv4(host);
      if (octets === null) return null;
      return {
        host: octets.join("."),
        scheme: isLocal(octets) ? "http" : "https",
      };
    }
    const lower = host.toLowerCase();
    return isKnownDomain(lower) ? { host: lower, scheme: "https" } : null;
  }
  // Characters a host may not hold. The core's `Host::parse` refuses most
  // of them, and the core refuses `%` itself (the parser would decode
  // `%2E`), while a whole URL here would take `네이버@evil.com` as user
  // information.
  if (/[@\\[\]%<>^|/?#:]/u.test(host)) return null;
  // IDNA to ASCII, as the core's `url` crate does.
  const parsed = parse(`https://${host}`);
  if (parsed === null || parsed.username !== "" || parsed.pathname !== "/")
    return null;
  const ascii = parsed.hostname;
  if (/^[\d.]+$/u.test(ascii) || !isKnownDomain(ascii)) return null;
  return { host: ascii, scheme: "https" };
}

function ipv4(host: string): readonly number[] | null {
  const octets = host.split(".");
  if (octets.length !== 4) return null;
  if (octets.some((octet) => !/^(0|[1-9]\d{0,2})$/u.test(octet))) return null;
  const numbers = octets.map(Number);
  return numbers.every((number) => number <= 255) ? numbers : null;
}

/** Loopback, private, link-local, shared (100.64/10) or 0.0.0.0. */
function isLocal([first, second, third, fourth]: readonly number[]): boolean {
  return (
    first === 127 ||
    first === 10 ||
    (first === 172 && second >= 16 && second < 32) ||
    (first === 192 && second === 168) ||
    (first === 169 && second === 254) ||
    (first === 100 && second >= 64 && second < 128) ||
    (first === 0 && second === 0 && third === 0 && fourth === 0)
  );
}

function isKnownDomain(domain: string): boolean {
  if (domain.length > MAX_DOMAIN_LENGTH) return false;
  const labels = domain.split(".");
  return (
    labels.length >= 2 &&
    labels.every(
      (label) =>
        label.length >= 1 &&
        label.length <= MAX_LABEL_LENGTH &&
        /^[a-z0-9-]+$/u.test(label) &&
        !label.startsWith("-") &&
        !label.endsWith("-"),
    ) &&
    TLDS.has(labels[labels.length - 1])
  );
}
