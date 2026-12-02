import { describe, expect, it } from "vitest";
import { defaultSettings, type Settings } from "../bridge/types";
import { FIELD_KEYS } from "./fields";
import { firstSectionOf, refusalSection, sectionFromHash } from "./sections";
import type { SaveStatus } from "./useSettingsForm";

const saved = defaultSettings("macos");
const failed = (code: string, attempted: Settings): SaveStatus => ({
  kind: "failed",
  code,
  message: "refused",
  attempted,
});

describe("settings sections", () => {
  it("reads the section from the URL hash", () => {
    expect(sectionFromHash("#clipboard")).toBe("clipboard");
    expect(sectionFromHash("web-search")).toBe("web-search");
    expect(sectionFromHash("")).toBe("general");
    expect(sectionFromHash("#nowhere")).toBe("general");
  });

  it("finds the first section, in sidebar order, holding a field", () => {
    expect(
      firstSectionOf([FIELD_KEYS.customUrl, FIELD_KEYS.quicklinkPending]),
    ).toBe("quicklinks");
    expect(firstSectionOf([FIELD_KEYS.maxDays])).toBe("clipboard");
    expect(firstSectionOf([FIELD_KEYS.excludedAppPending])).toBe("clipboard");
    expect(firstSectionOf([FIELD_KEYS.customUrl])).toBe("web-search");
    expect(firstSectionOf(["unknown"])).toBeNull();
    expect(firstSectionOf([])).toBeNull();
  });

  it("shows the section that explains a refused save", () => {
    const invalid: SaveStatus = {
      kind: "invalid",
      invalid: true,
      pending: false,
      fields: [FIELD_KEYS.maxDays],
    };
    expect(refusalSection(invalid, saved, "general")).toBe("clipboard");
    expect(refusalSection(invalid, saved, "clipboard")).toBeNull();

    const changed: Settings = {
      ...saved,
      shortcuts: { ...saved.shortcuts, fileSearch: "Alt+Shift+K" },
    };
    expect(
      refusalSection(failed("shortcut_unavailable", saved), saved, "about"),
    ).toBe("shortcuts");
    expect(
      refusalSection(failed("invalid_settings", changed), saved, "general"),
    ).toBe("shortcuts");
    expect(
      refusalSection(failed("invalid_settings", changed), saved, "shortcuts"),
    ).toBeNull();
    // Not a shortcut: the window stays where it is.
    expect(
      refusalSection(failed("invalid_settings", saved), saved, "general"),
    ).toBeNull();
    expect(
      refusalSection(failed("settings_save_failed", changed), saved, "general"),
    ).toBeNull();
    expect(refusalSection({ kind: "saved" }, saved, "general")).toBeNull();
  });
});
