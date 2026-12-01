// Quicklink rules shared by the zod schemas, the fake core and the settings
// form. The core (`src-tauri/src/quicklink.rs`) applies the same rules.

/** Replaced by the encoded query when a quicklink is opened. */
export const QUERY_PLACEHOLDER = "{query}";
/** The only schemes a quicklink may use, written out at its start. */
export const QUICKLINK_PREFIXES = ["http://", "https://", "mailto:"] as const;
const QUICKLINK_SCHEMES: ReadonlySet<string> = new Set([
  "http:",
  "https:",
  "mailto:",
]);

export const MAX_QUICKLINKS = 100;
export const MAX_QUICKLINK_NAME = 100;
export const MAX_QUICKLINK_URL = 2048;
export const MAX_QUICKLINK_KEYWORD = 32;
export const QUICKLINK_ID_PATTERN = /^[A-Za-z0-9_-]{1,64}$/;
/**
 * Whitespace or a control character (Unicode Cc). JavaScript's `\s` holds
 * U+FEFF; the core counts it as a space too (`settings::is_space`).
 */
const SPACE_OR_CONTROL = /[\s\u0000-\u001f\u007f-\u009f]/;
/** Two different queries must lead to the same place. */
const SAMPLE_QUERIES = ["ratelpawsamplea", "ratelpawsampleb"] as const;
/** Queries the URL parser would resolve away as path segments. */
const DOT_SEGMENTS: ReadonlySet<string> = new Set([".", ".."]);
const WEB_PREFIXES = ["http://", "https://"] as const;

/** Templates of the built-in web search engines (as the core's). */
export const ENGINE_TEMPLATES = {
  google: "https://www.google.com/search?q={query}",
  naver: "https://search.naver.com/search.naver?query={query}",
  duckDuckGo: "https://duckduckgo.com/?q={query}",
  bing: "https://www.bing.com/search?q={query}",
} as const;

/** Length in characters (code points), as the core counts them. */
export function charCount(text: string): number {
  return Array.from(text).length;
}

/** How keywords are compared: NFC, then lower case (as the core does). */
export function foldKeyword(keyword: string): string {
  return keyword.normalize("NFC").toLowerCase();
}

export function needsQuery(template: string): boolean {
  return template.includes(QUERY_PLACEHOLDER);
}

function hasAllowedPrefix(text: string): boolean {
  const lower = text.toLowerCase();
  return QUICKLINK_PREFIXES.some((prefix) => lower.startsWith(prefix));
}

function parseChecked(text: string): URL | null {
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return null;
  }
  if (!QUICKLINK_SCHEMES.has(url.protocol)) return null;
  if (url.protocol !== "mailto:" && url.hostname === "") return null;
  return url;
}

/** The URL if it parses with an allowed scheme (and a host for web links). */
export function checkedUrl(text: string): string | null {
  return parseChecked(text)?.href ?? null;
}

/** Where a URL leads: scheme, user, password, host and port. */
function destination(url: URL): string {
  return JSON.stringify([url.protocol, url.username, url.password, url.host]);
}

/**
 * A web template's authority as written: after `//`, up to the first `/`,
 * `?`, `#` or backslash. Null for `mailto:`.
 */
function authority(template: string): string | null {
  const lower = template.toLowerCase();
  const prefix = WEB_PREFIXES.find((start) => lower.startsWith(start));
  if (prefix === undefined) return null;
  const rest = template.slice(prefix.length);
  const end = rest.search(/[/?#\\]/);
  return end === -1 ? rest : rest.slice(0, end);
}

/**
 * Whether `{query}` sits in a web link's path, before any `?` or `#`. (A
 * `mailto:` address is not a path; the parser leaves dots alone there.)
 */
function queryInPath(template: string): boolean {
  if (authority(template) === null) return false;
  const end = template.search(/[?#]/);
  return (end === -1 ? template : template.slice(0, end)).includes(
    QUERY_PLACEHOLDER,
  );
}

/** Why a URL template is refused, or null if it is fine. */
export function templateProblem(
  template: string,
): "length" | "spaces" | "scheme" | "host" | "invalid" | null {
  if (template.length === 0 || charCount(template) > MAX_QUICKLINK_URL)
    return "length";
  if (SPACE_OR_CONTROL.test(template)) return "spaces";
  if (!hasAllowedPrefix(template)) return "scheme";
  if (authority(template)?.includes(QUERY_PLACEHOLDER) === true) return "host";
  const first = parseChecked(fill(template, SAMPLE_QUERIES[0]));
  const second = parseChecked(fill(template, SAMPLE_QUERIES[1]));
  if (first === null || second === null) return "invalid";
  return destination(first) === destination(second) ? null : "host";
}

function fill(template: string, encoded: string): string {
  return template.split(QUERY_PLACEHOLDER).join(encoded);
}

/**
 * The URL a quicklink opens: `{query}` replaced by the query encoded as a
 * URL component, checked again. Null when it is not allowed.
 */
export function buildQuicklinkUrl(
  template: string,
  query: string | null,
): string | null {
  if (!hasAllowedPrefix(template)) return null;
  if (query !== null && DOT_SEGMENTS.has(query) && queryInPath(template))
    return null;
  let encoded: string | null = null;
  try {
    encoded = query === null ? null : encodeURIComponent(query);
  } catch {
    // A lone surrogate cannot be encoded.
    return null;
  }
  const opened = parseChecked(
    encoded === null ? template : fill(template, encoded),
  );
  const expected = parseChecked(fill(template, SAMPLE_QUERIES[0]));
  if (opened === null || expected === null) return null;
  return destination(opened) === destination(expected) ? opened.href : null;
}

export function hasSpaceOrControl(text: string): boolean {
  return SPACE_OR_CONTROL.test(text);
}

/**
 * Why a custom web search URL is refused, or null if it is fine: the
 * quicklink rules, `http` or `https` only, and `{query}` required.
 */
export function webTemplateProblem(
  template: string,
):
  | "empty"
  | "length"
  | "spaces"
  | "scheme"
  | "host"
  | "invalid"
  | "query"
  | null {
  if (template === "") return "empty";
  const lower = template.toLowerCase();
  if (!WEB_PREFIXES.some((prefix) => lower.startsWith(prefix))) return "scheme";
  const problem = templateProblem(template);
  if (problem !== null) return problem;
  return needsQuery(template) ? null : "query";
}
