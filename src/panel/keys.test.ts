import { describe, expect, it } from "vitest";
import {
  DUPLICATE_ENTER_MS,
  IDLE_COMPOSITION,
  isDuplicateEnter,
  targetIndex,
  isHangul,
  moveSelection,
  isEarlyOutputEnter,
  isRunAction,
  OUTPUT_ENTER_GUARD_MS,
  panelHandlesTab,
  panelKeyAction,
  quickRunLabel,
  quickRunRangeLabel,
  revealKeyLabel,
  type CompositionState,
  type PanelKeyInput,
} from "./keys";

function key(code: string, mods: Partial<PanelKeyInput> = {}): PanelKeyInput {
  return {
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    composing: false,
    ...mods,
  };
}

const HANGUL_COMPOSING: CompositionState = { active: true, hangul: true };
const OTHER_COMPOSING: CompositionState = { active: true, hangul: false };

describe("panel keys", () => {
  it("moves, runs and hides with plain keys", () => {
    const idle = IDLE_COMPOSITION;
    expect(panelKeyAction(key("ArrowDown"), idle, "macos")).toEqual({
      type: "move",
      delta: 1,
    });
    expect(panelKeyAction(key("ArrowUp"), idle, "macos")).toEqual({
      type: "move",
      delta: -1,
    });
    expect(panelKeyAction(key("Enter"), idle, "macos")).toEqual({
      type: "run",
    });
    expect(panelKeyAction(key("NumpadEnter"), idle, "windows")).toEqual({
      type: "run",
    });
    expect(panelKeyAction(key("Escape"), idle, "macos")).toEqual({
      type: "hide",
    });
    expect(panelKeyAction(key("KeyA"), idle, "macos")).toBeNull();
  });

  it("runs a row with ⌘1–9 on macOS", () => {
    expect(
      panelKeyAction(
        key("Digit1", { metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toEqual({ type: "runIndex", index: 0 });
    expect(
      panelKeyAction(
        key("Digit9", { metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toEqual({ type: "runIndex", index: 8 });
    expect(
      panelKeyAction(
        key("Digit0", { metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toBeNull();
    expect(
      panelKeyAction(
        key("Digit1", { ctrlKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toBeNull();
  });

  it("runs a row with Ctrl or Alt + 1–9 on Windows", () => {
    for (const mods of [{ ctrlKey: true }, { altKey: true }]) {
      expect(
        panelKeyAction(key("Digit3", mods), IDLE_COMPOSITION, "windows"),
      ).toEqual({ type: "runIndex", index: 2 });
    }
    expect(
      panelKeyAction(
        key("Digit3", { metaKey: true }),
        IDLE_COMPOSITION,
        "windows",
      ),
    ).toBeNull();
  });

  it("keeps working while Hangul is being composed", () => {
    expect(
      panelKeyAction(
        key("ArrowDown", { composing: true }),
        HANGUL_COMPOSING,
        "macos",
      ),
    ).toEqual({ type: "move", delta: 1 });
    expect(
      panelKeyAction(
        key("Digit2", { metaKey: true, composing: true }),
        HANGUL_COMPOSING,
        "macos",
      ),
    ).toEqual({ type: "runIndex", index: 1 });
    expect(
      panelKeyAction(
        key("Enter", { composing: true }),
        HANGUL_COMPOSING,
        "macos",
      ),
    ).toEqual({ type: "runAfterComposition" });
  });

  it("runs at once when WebKit committed the syllable before Enter", () => {
    const ended: CompositionState = { active: false, hangul: true };
    expect(
      panelKeyAction(key("Enter", { composing: true }), ended, "macos"),
    ).toEqual({ type: "run" });
  });

  it("leaves every key to another IME while it composes", () => {
    for (const code of ["Enter", "ArrowDown", "Escape"]) {
      expect(
        panelKeyAction(
          key(code, { composing: true }),
          OTHER_COMPOSING,
          "macos",
        ),
      ).toBeNull();
    }
    // keyCode 229 before compositionstart: nothing known yet, so hands off.
    expect(
      panelKeyAction(
        key("Enter", { composing: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toBeNull();
  });

  it("reveals with ⌘Enter on macOS and Ctrl+Enter on Windows", () => {
    expect(
      panelKeyAction(
        key("Enter", { metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toEqual({ type: "reveal" });
    expect(
      panelKeyAction(
        key("NumpadEnter", { ctrlKey: true }),
        IDLE_COMPOSITION,
        "windows",
      ),
    ).toEqual({ type: "reveal" });
    expect(
      panelKeyAction(
        key("Enter", { metaKey: true, composing: true }),
        HANGUL_COMPOSING,
        "macos",
      ),
    ).toEqual({ type: "reveal" });
    expect(
      panelKeyAction(
        key("Enter", { ctrlKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toBeNull();
    expect(revealKeyLabel("macos")).toBe("⌘↵");
    expect(revealKeyLabel("windows")).toBe("Ctrl+↵");
  });

  it("types an argument with Tab and leaves it with Shift+Tab", () => {
    expect(panelKeyAction(key("Tab"), IDLE_COMPOSITION, "macos")).toEqual({
      type: "argument",
    });
    expect(
      panelKeyAction(key("Tab", { shiftKey: true }), IDLE_COMPOSITION, "macos"),
    ).toEqual({ type: "leaveArgument" });
    // Hangul being composed: Tab still works, as the other panel keys do.
    expect(panelKeyAction(key("Tab"), HANGUL_COMPOSING, "windows")).toEqual({
      type: "argument",
    });
    expect(panelKeyAction(key("Tab"), OTHER_COMPOSING, "macos")).toBeNull();
    expect(
      panelKeyAction(key("Tab", { ctrlKey: true }), IDLE_COMPOSITION, "macos"),
    ).toBeNull();
  });

  it("ignores modified navigation keys", () => {
    expect(
      panelKeyAction(
        key("Enter", { altKey: true, metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
      ),
    ).toBeNull();
    expect(
      panelKeyAction(
        key("ArrowDown", { altKey: true }),
        IDLE_COMPOSITION,
        "windows",
      ),
    ).toBeNull();
  });
});

describe("Hangul detection", () => {
  it("recognises syllables and jamo", () => {
    expect(isHangul("설")).toBe(true);
    expect(isHangul("ㅅ")).toBe(true);
    expect(isHangul("ᄀ")).toBe(true);
    expect(isHangul("か")).toBe(false);
    expect(isHangul("abc")).toBe(false);
    expect(isHangul("")).toBe(false);
  });
});

describe("selection", () => {
  it("wraps around both ends", () => {
    expect(moveSelection(0, 1, 3)).toBe(1);
    expect(moveSelection(2, 1, 3)).toBe(0);
    expect(moveSelection(0, -1, 3)).toBe(2);
    expect(moveSelection(0, 1, 0)).toBe(0);
  });

  it("labels the first nine rows", () => {
    expect(quickRunLabel(0, "macos")).toBe("⌘1");
    expect(quickRunLabel(8, "windows")).toBe("Ctrl+9");
    expect(quickRunLabel(9, "macos")).toBeNull();
  });

  it("labels the quick-run keys as one range for the footer", () => {
    expect(quickRunRangeLabel("macos")).toBe("⌘1–9");
    expect(quickRunRangeLabel("windows")).toBe("Ctrl+1–9");
  });
});

describe("run requests", () => {
  it("resolves the selected row or a fixed index", () => {
    expect(targetIndex({ kind: "selected" }, 2)).toBe(2);
    expect(targetIndex({ kind: "index", index: 4 }, 2)).toBe(4);
  });

  it("treats a plain Enter right after a composition run as a duplicate", () => {
    expect(isDuplicateEnter(1000, null)).toBe(false);
    expect(isDuplicateEnter(1000, 950)).toBe(true);
    expect(isDuplicateEnter(1000 + DUPLICATE_ENTER_MS, 1000)).toBe(false);
  });
});

describe("panelHandlesTab", () => {
  const argument = { type: "argument" } as const;
  const leave = { type: "leaveArgument" } as const;
  const base = {
    inArgument: false,
    showingOutput: false,
    selectedTakesArgument: false,
    rowsPending: false,
  };

  it("takes Tab only for a fresh row with an argument or in argument mode", () => {
    expect(panelHandlesTab(argument, base)).toBe(false);
    expect(panelHandlesTab(leave, base)).toBe(false);
    expect(
      panelHandlesTab(argument, { ...base, selectedTakesArgument: true }),
    ).toBe(true);
    expect(
      panelHandlesTab(leave, { ...base, selectedTakesArgument: true }),
    ).toBe(false);
    expect(panelHandlesTab(argument, { ...base, inArgument: true })).toBe(true);
    expect(panelHandlesTab(leave, { ...base, inArgument: true })).toBe(true);
  });

  it("leaves Tab to the browser while output is shown", () => {
    const output = {
      ...base,
      showingOutput: true,
      selectedTakesArgument: true,
    };
    expect(panelHandlesTab(argument, output)).toBe(false);
    expect(panelHandlesTab(leave, output)).toBe(false);
  });

  it("takes Tab while the rows for a typed query load", () => {
    expect(panelHandlesTab(argument, { ...base, rowsPending: true })).toBe(
      true,
    );
    expect(panelHandlesTab(leave, { ...base, rowsPending: true })).toBe(false);
  });

  it("ignores Enter right after output appears", () => {
    expect(isEarlyOutputEnter(1000, 900)).toBe(true);
    expect(isEarlyOutputEnter(1000 + OUTPUT_ENTER_GUARD_MS, 1000)).toBe(false);
    expect(isEarlyOutputEnter(1000, null)).toBe(false);
  });

  it("never changes other keys", () => {
    expect(panelHandlesTab({ type: "run" }, base)).toBe(true);
    expect(panelHandlesTab({ type: "hide" }, base)).toBe(true);
  });
});

describe("run actions", () => {
  it("treats Enter, quick-run keys and reveal as run actions", () => {
    expect(isRunAction({ type: "run" })).toBe(true);
    expect(isRunAction({ type: "runAfterComposition" })).toBe(true);
    expect(isRunAction({ type: "runIndex", index: 2 })).toBe(true);
    expect(isRunAction({ type: "reveal" })).toBe(true);
    expect(isRunAction({ type: "move", delta: 1 })).toBe(false);
    expect(isRunAction({ type: "hide" })).toBe(false);
    expect(isRunAction({ type: "argument" })).toBe(false);
  });
});
