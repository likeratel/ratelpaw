import { useSyncExternalStore } from "react";
import type { Language } from "../bridge/types";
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

export type { Language };

/** The locale `language` shows text in. */
export function localeFor(
  language: Language,
  languages: readonly string[] = systemLanguages(),
): Locale {
  return language === "system" ? resolveLocale(languages) : language;
}

/** English (the setting's default) until the settings arrive. */
let current: Locale = "en";
const listeners = new Set<() => void>();

/** The locale text is shown in now. */
export function currentLocale(): Locale {
  return current;
}

/**
 * Shows text in `language` from now on; components using `useLocale`
 * render again when the locale changes.
 */
export function setLanguage(language: Language): void {
  const next = localeFor(language);
  if (next === current) return;
  current = next;
  listeners.forEach((listener) => listener());
}

export function subscribeLocale(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** The current locale; the component renders again when it changes. */
export function useLocale(): Locale {
  return useSyncExternalStore(subscribeLocale, currentLocale);
}

export const t: Translate = (key, values) => translate(current, key, values);
