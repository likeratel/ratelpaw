import { describe, expect, it } from "vitest";
import { defaultSettings, type Settings } from "../bridge/types";
import { rebaseDraft } from "./rebaseDraft";

const saved = defaultSettings("macos");

function withChanges(
  base: Settings,
  change: (settings: Settings) => void,
): Settings {
  const copy = structuredClone(base);
  change(copy);
  return copy;
}

describe("rebaseDraft", () => {
  it("adopts a pause from the panel while other fields have unsaved edits", () => {
    const draft = withChanges(saved, (s) => {
      s.shortcuts.togglePanel = "Alt+Shift+K";
      s.clipboard.maxItems = 50;
    });
    const paused = withChanges(saved, (s) => {
      s.clipboard.enabled = false;
    });
    expect(rebaseDraft(draft, saved, paused)).toEqual(
      withChanges(draft, (s) => {
        s.clipboard.enabled = false;
      }),
    );
  });

  it("keeps a field the user edited even when the new save changed it", () => {
    const draft = withChanges(saved, (s) => {
      s.clipboard.enabled = false;
      s.clipboard.excludedApps = ["com.example.app"];
    });
    const other = withChanges(saved, (s) => {
      s.clipboard.enabled = true;
      s.clipboard.excludedApps = ["com.other.app"];
      s.launchAtLogin = true;
    });
    expect(rebaseDraft(draft, saved, other)).toEqual(
      withChanges(other, (s) => {
        s.clipboard.enabled = false;
        s.clipboard.excludedApps = ["com.example.app"];
      }),
    );
  });

  it("is the new save when nothing was edited", () => {
    const next = withChanges(saved, (s) => {
      s.clipboard.maxDays = 7;
    });
    expect(rebaseDraft(saved, saved, next)).toEqual(next);
  });

  it("follows a language saved elsewhere unless the user picked one", () => {
    const korean = withChanges(saved, (s) => {
      s.language = "ko";
    });
    expect(rebaseDraft(saved, saved, korean).language).toBe("ko");
    const picked = withChanges(saved, (s) => {
      s.language = "system";
      s.inputSource = "com.apple.keylayout.ABC";
    });
    expect(rebaseDraft(picked, saved, korean)).toEqual(picked);
  });
});
