import { describe, expect, it } from "vitest";
import { SHORTCUT_ACTIONS } from "../bridge/types";
import { translate } from "../i18n";
import { SHORTCUT_GROUPS } from "./shortcutGroups";

const entries = SHORTCUT_GROUPS.flatMap((group) => group.entries);

describe("shortcut groups", () => {
  it("list every shortcut once", () => {
    expect(entries.map((entry) => entry.action).sort()).toEqual(
      [...SHORTCUT_ACTIONS].sort(),
    );
  });

  it("name each field with words its row shows, in both languages", () => {
    for (const locale of ["en", "ko"] as const)
      for (const { label, short } of entries) {
        const name = translate(locale, label).toLowerCase();
        expect(name, label).toContain(translate(locale, short).toLowerCase());
      }
  });
});
