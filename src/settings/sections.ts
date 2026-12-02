import {
  ClipboardList,
  FileCode,
  Globe,
  Keyboard,
  Link,
  SlidersHorizontal,
  type LucideIcon,
} from "lucide-react";
import {
  SHORTCUT_ACTIONS,
  SHORTCUT_UNAVAILABLE_CODE,
  type Settings,
} from "../bridge/types";
import type { MessageKey } from "../i18n";
import { FIELD_KEYS } from "./fields";
import type { SaveStatus } from "./useSettingsForm";

/** `save_settings` refused the settings (a shortcut repeated or malformed). */
const INVALID_SETTINGS_CODE = "invalid_settings";

export type SectionId =
  | "general"
  | "shortcuts"
  | "clipboard"
  | "scripts"
  | "quicklinks"
  | "web-search"
  | "about";

export interface SectionLink {
  readonly id: SectionId;
  readonly label: MessageKey;
  /** The sidebar icon; null for About, which shows the paw. */
  readonly icon: LucideIcon | null;
}

/** The sections, in sidebar order. */
export const SECTIONS: readonly SectionLink[] = [
  { id: "general", label: "settings.general", icon: SlidersHorizontal },
  { id: "shortcuts", label: "settings.shortcuts", icon: Keyboard },
  { id: "clipboard", label: "settings.clipboard", icon: ClipboardList },
  { id: "scripts", label: "settings.scripts", icon: FileCode },
  { id: "quicklinks", label: "settings.quicklinks", icon: Link },
  { id: "web-search", label: "settings.webSearch", icon: Globe },
  { id: "about", label: "settings.about", icon: null },
];

const FIRST_SECTION: SectionId = "general";

/** The section a URL hash (`#clipboard`) names; the first one otherwise. */
export function sectionFromHash(hash: string): SectionId {
  const id = hash.startsWith("#") ? hash.slice(1) : hash;
  return SECTIONS.find((section) => section.id === id)?.id ?? FIRST_SECTION;
}

const FIELD_SECTIONS: Readonly<Record<string, SectionId>> = {
  [FIELD_KEYS.maxDays]: "clipboard",
  [FIELD_KEYS.maxItems]: "clipboard",
  [FIELD_KEYS.excludedAppPending]: "clipboard",
  [FIELD_KEYS.quicklinkPending]: "quicklinks",
  [FIELD_KEYS.customUrl]: "web-search",
};

/**
 * The first section, in sidebar order, holding one of `fields`
 * (`setFieldValid` keys); null when none is known.
 */
export function firstSectionOf(fields: readonly string[]): SectionId | null {
  const held = new Set(fields.map((field) => FIELD_SECTIONS[field]));
  return SECTIONS.find((section) => held.has(section.id))?.id ?? null;
}

/**
 * Whether the core refused a save because of a shortcut: one is taken, or
 * the settings were invalid and the shortcuts are what changed (the form
 * checks the other fields itself, so a repeated shortcut is the usual
 * cause).
 */
function shortcutRefused(
  status: Extract<SaveStatus, { kind: "failed" }>,
  saved: Settings,
): boolean {
  if (status.code === SHORTCUT_UNAVAILABLE_CODE) return true;
  return (
    status.code === INVALID_SETTINGS_CODE &&
    SHORTCUT_ACTIONS.some(
      (action) =>
        status.attempted.shortcuts[action] !== saved.shortcuts[action],
    )
  );
}

/**
 * The section to show after Save was refused, so the user sees why: the
 * first one holding a field that stopped it, or Shortcuts when the core
 * refused a shortcut. Null to stay, also when the cause is already shown.
 */
export function refusalSection(
  status: SaveStatus,
  saved: Settings,
  shown: SectionId,
): SectionId | null {
  if (status.kind === "invalid") {
    const target = firstSectionOf(status.fields);
    const inView = status.fields.some(
      (field) => firstSectionOf([field]) === shown,
    );
    return inView ? null : target;
  }
  if (status.kind === "failed" && shortcutRefused(status, saved))
    return shown === "shortcuts" ? null : "shortcuts";
  return null;
}
