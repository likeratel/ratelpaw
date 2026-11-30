import { en, type MessageKey } from "./en";
import { ko } from "./ko";

export type { MessageKey } from "./en";
export type Locale = "en" | "ko";
export type MessageValues = Readonly<Record<string, string | number>>;
export type Translate = (key: MessageKey, values?: MessageValues) => string;

const catalogs: Record<Locale, Readonly<Record<MessageKey, string>>> = {
  en,
  ko,
};

/** `ko`, `ko-KR` or `ko_KR` (any case), but not `kok` (Konkani). */
const LANGUAGE_TAG = /^(ko|en)(?:$|[-_])/i;

export function resolveLocale(languages: readonly string[]): Locale {
  for (const tag of languages) {
    const match = LANGUAGE_TAG.exec(tag);
    if (match) return match[1].toLowerCase() === "ko" ? "ko" : "en";
  }
  return "en";
}

export function translate(
  locale: Locale,
  key: MessageKey,
  values: MessageValues = {},
): string {
  return catalogs[locale][key].replace(
    /\{(\w+)\}/g,
    (placeholder, name: string) =>
      Object.prototype.hasOwnProperty.call(values, name)
        ? String(values[name])
        : placeholder,
  );
}

function systemLanguages(): readonly string[] {
  if (typeof navigator === "undefined") return [];
  return navigator.languages.length > 0
    ? navigator.languages
    : [navigator.language];
}

export const locale: Locale = resolveLocale(systemLanguages());

export const t: Translate = (key, values) => translate(locale, key, values);
