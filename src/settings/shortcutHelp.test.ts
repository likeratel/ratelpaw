import { describe, expect, it } from "vitest";
import { permissionKindFromSearch, viewFromSearch } from "../view";
import { defaultSettings, type Settings } from "../bridge/types";
import { refusedShortcut, shortcutHelp } from "./shortcutHelp";

const saved = defaultSettings("macos");

function withShortcuts(shortcuts: Partial<Settings["shortcuts"]>): Settings {
  return { ...saved, shortcuts: { ...saved.shortcuts, ...shortcuts } };
}

describe("shortcut help", () => {
  it("points at Spotlight for Command+Space on macOS", () => {
    expect(shortcutHelp("CmdOrCtrl+Space", "macos")).toBe(
      "settings.shortcut.spotlight",
    );
  });

  it("points at Finder for Option+Command+Space on macOS", () => {
    expect(shortcutHelp("CmdOrCtrl+Alt+Space", "macos")).toBe(
      "settings.shortcut.finderSearch",
    );
  });

  it("gives general advice otherwise", () => {
    expect(shortcutHelp("Alt+Space", "windows")).toBe(
      "settings.shortcut.otherApp",
    );
    expect(shortcutHelp("CmdOrCtrl+Shift+Space", "macos")).toBe(
      "settings.shortcut.otherApp",
    );
  });
});

describe("views", () => {
  it("opens settings only when asked and the panel otherwise", () => {
    expect(viewFromSearch("?view=settings")).toBe("settings");
    expect(viewFromSearch("?view=panel")).toBe("panel");
    expect(viewFromSearch("?view=permission")).toBe("permission");
    expect(viewFromSearch("?view=other")).toBe("panel");
    expect(viewFromSearch("")).toBe("panel");
  });

  it("shows the Accessibility notice unless the bookmark one is asked for", () => {
    expect(permissionKindFromSearch("?view=permission")).toBe("accessibility");
    expect(permissionKindFromSearch("?view=permission&kind=bookmarks")).toBe(
      "bookmarks",
    );
    expect(permissionKindFromSearch("?view=permission&kind=other")).toBe(
      "accessibility",
    );
  });
});

describe("refused shortcut", () => {
  it("is the shortcut the save changed", () => {
    const attempted = withShortcuts({ clipboardHistory: "Alt+Shift+K" });
    expect(refusedShortcut(attempted, saved, [])).toBe("Alt+Shift+K");
  });

  it("is an unchanged shortcut that was already not registered", () => {
    expect(refusedShortcut(saved, saved, ["clipboardHistory"])).toBe(
      saved.shortcuts.clipboardHistory,
    );
  });

  it("skips cleared shortcuts and falls back to the panel's", () => {
    const attempted = withShortcuts({ clipboardHistory: "" });
    expect(refusedShortcut(attempted, saved, [])).toBe(
      saved.shortcuts.togglePanel,
    );
  });
});
