import { describe, expect, it } from "vitest";
import {
  acceleratorFromEvent,
  formatAccelerator,
  isFinderSearchShortcut,
  isSpotlightShortcut,
  keyNameForCode,
  type AcceleratorInput,
} from "./accelerator";

function press(
  code: string,
  mods: Partial<AcceleratorInput> = {},
  key = "x",
): AcceleratorInput {
  return {
    key,
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...mods,
  };
}

describe("accelerator strings", () => {
  it("records Command+Space on macOS and Alt+Space on Windows", () => {
    expect(
      acceleratorFromEvent(press("Space", { metaKey: true }, " "), "macos"),
    ).toEqual({ kind: "ok", accelerator: "CmdOrCtrl+Space" });
    expect(
      acceleratorFromEvent(press("Space", { altKey: true }, " "), "windows"),
    ).toEqual({ kind: "ok", accelerator: "Alt+Space" });
  });

  it("uses the physical key while Korean input is on", () => {
    // With 두벌식 active, the K key produces "ㅏ" (or "Process" mid-composition).
    for (const key of ["ㅏ", "Process"]) {
      expect(
        acceleratorFromEvent(
          press("KeyK", { metaKey: true, shiftKey: true }, key),
          "macos",
        ),
      ).toEqual({ kind: "ok", accelerator: "CmdOrCtrl+Shift+K" });
    }
  });

  it("uses the physical key when Option changes the character", () => {
    expect(
      acceleratorFromEvent(
        press("KeyD", { altKey: true, shiftKey: true }, "Î"),
        "macos",
      ),
    ).toEqual({ kind: "ok", accelerator: "Alt+Shift+D" });
  });

  it("maps Control on Windows to CmdOrCtrl and the Windows key to Super", () => {
    expect(
      acceleratorFromEvent(press("KeyK", { ctrlKey: true }), "windows"),
    ).toEqual({ kind: "ok", accelerator: "CmdOrCtrl+K" });
    expect(
      acceleratorFromEvent(press("KeyK", { metaKey: true }), "windows"),
    ).toEqual({ kind: "ok", accelerator: "Super+K" });
    expect(
      acceleratorFromEvent(
        press("KeyK", { ctrlKey: true, metaKey: true }),
        "macos",
      ),
    ).toEqual({ kind: "ok", accelerator: "CmdOrCtrl+Ctrl+K" });
  });

  it("waits while only modifiers are down, even if key says otherwise", () => {
    expect(
      acceleratorFromEvent(press("ShiftLeft", {}, "Shift"), "macos"),
    ).toEqual({ kind: "pending" });
    expect(
      acceleratorFromEvent(
        press("MetaLeft", { metaKey: true }, "Process"),
        "macos",
      ),
    ).toEqual({ kind: "pending" });
  });

  it("asks for a modifier and rejects unknown keys", () => {
    expect(acceleratorFromEvent(press("KeyK"), "macos")).toEqual({
      kind: "needsModifier",
    });
    expect(
      acceleratorFromEvent(press("KeyK", { shiftKey: true }), "macos"),
    ).toEqual({ kind: "needsModifier" });
    expect(
      acceleratorFromEvent(press("IntlRo", { metaKey: true }), "macos"),
    ).toEqual({ kind: "unsupported" });
  });

  it("names letters, digits, function keys and arrows", () => {
    expect(keyNameForCode("KeyA")).toBe("A");
    expect(keyNameForCode("Digit7")).toBe("7");
    expect(keyNameForCode("F12")).toBe("F12");
    expect(keyNameForCode("F25")).toBeNull();
    expect(keyNameForCode("ArrowLeft")).toBe("Left");
    expect(keyNameForCode("Lang1")).toBeNull();
  });
});

describe("Spotlight detection", () => {
  it("recognises Command+Space only on macOS", () => {
    expect(isSpotlightShortcut("CmdOrCtrl+Space", "macos")).toBe(true);
    expect(isSpotlightShortcut("Super+Space", "macos")).toBe(true);
    expect(isSpotlightShortcut("CmdOrCtrl+Space", "windows")).toBe(false);
    expect(isSpotlightShortcut("CmdOrCtrl+Shift+Space", "macos")).toBe(false);
    expect(isSpotlightShortcut("Alt+Space", "macos")).toBe(false);
    expect(isSpotlightShortcut("", "macos")).toBe(false);
  });

  it("recognizes Finder's search window shortcut on macOS only", () => {
    expect(isFinderSearchShortcut("CmdOrCtrl+Alt+Space", "macos")).toBe(true);
    expect(isFinderSearchShortcut("Alt+Super+Space", "macos")).toBe(true);
    expect(isFinderSearchShortcut("CmdOrCtrl+Alt+Space", "windows")).toBe(
      false,
    );
    expect(isFinderSearchShortcut("CmdOrCtrl+Space", "macos")).toBe(false);
    expect(isFinderSearchShortcut("CmdOrCtrl+Alt+K", "macos")).toBe(false);
    expect(isFinderSearchShortcut("Ctrl+Alt+Space", "macos")).toBe(false);
  });
});

describe("formatting", () => {
  it("uses symbols on macOS and names elsewhere", () => {
    expect(formatAccelerator("CmdOrCtrl+Space", "macos")).toBe("⌘Space");
    expect(formatAccelerator("Ctrl+Alt+Shift+K", "macos")).toBe("⌃⌥⇧K");
    expect(formatAccelerator("CmdOrCtrl+Space", "windows")).toBe("Ctrl+Space");
    expect(formatAccelerator("Alt+Space", "windows")).toBe("Alt+Space");
    expect(formatAccelerator("Super+K", "windows")).toBe("Win+K");
    expect(formatAccelerator("", "macos")).toBe("");
  });
});
