import type { Locale } from "../../i18n";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "3 minutes ago" / "3분 전" for when an item was last copied. */
export function formatCopiedAt(
  copiedAt: number,
  now: number,
  locale: Locale,
): string {
  const format = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const elapsed = Math.max(now - copiedAt, 0);
  if (elapsed < MINUTE) return format.format(0, "second");
  if (elapsed < HOUR)
    return format.format(-Math.floor(elapsed / MINUTE), "minute");
  if (elapsed < DAY) return format.format(-Math.floor(elapsed / HOUR), "hour");
  return format.format(-Math.floor(elapsed / DAY), "day");
}

/** Longest list title, in characters; the row truncates it visually too. */
const TITLE_CHARS = 200;

/** A one-line title for a text item: its first non-blank line. */
export function textTitle(text: string): string {
  const line =
    text
      .split(/\r\n|\r|\n/)
      .map((part) => part.trim())
      .find((part) => part !== "") ?? "";
  return Array.from(line.replace(/\s+/g, " ")).slice(0, TITLE_CHARS).join("");
}
