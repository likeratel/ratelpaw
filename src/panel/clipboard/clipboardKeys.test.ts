import { describe, expect, it } from "vitest";
import { IDLE_COMPOSITION } from "../keys";
import {
  clipboardKeyAction,
  clipboardKeyLabels,
  type ClipboardKeyInput,
} from "./clipboardKeys";

function key(
  code: string,
  modifiers: Partial<Omit<ClipboardKeyInput, "code">> = {},
): ClipboardKeyInput {
  return {
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    composing: false,
    ...modifiers,
  };
}

describe("clipboard keys", () => {
  it("pastes with Enter and copies with the platform's modifier", () => {
    expect(
      clipboardKeyAction(key("Enter"), IDLE_COMPOSITION, "macos", false),
    ).toEqual({ type: "paste" });
    expect(
      clipboardKeyAction(
        key("Enter", { metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
        false,
      ),
    ).toEqual({ type: "copy" });
    expect(
      clipboardKeyAction(
        key("NumpadEnter", { ctrlKey: true }),
        IDLE_COMPOSITION,
        "windows",
        false,
      ),
    ).toEqual({ type: "copy" });
    // Ctrl+Enter is not the macOS copy key.
    expect(
      clipboardKeyAction(
        key("Enter", { ctrlKey: true }),
        IDLE_COMPOSITION,
        "macos",
        false,
      ),
    ).toBeNull();
  });

  it("deletes one item or asks to clear all", () => {
    expect(
      clipboardKeyAction(
        key("Backspace", { metaKey: true }),
        IDLE_COMPOSITION,
        "macos",
        false,
      ),
    ).toEqual({ type: "delete" });
    expect(
      clipboardKeyAction(
        key("Backspace", { metaKey: true, shiftKey: true }),
        IDLE_COMPOSITION,
        "macos",
        true,
      ),
    ).toEqual({ type: "clearAll" });
    expect(
      clipboardKeyAction(
        key("Backspace", { ctrlKey: true, shiftKey: true }),
        IDLE_COMPOSITION,
        "windows",
        false,
      ),
    ).toEqual({ type: "clearAll" });
  });

  it("goes back with Escape, or Backspace on an empty input only", () => {
    expect(
      clipboardKeyAction(key("Escape"), IDLE_COMPOSITION, "macos", false),
    ).toEqual({ type: "back" });
    expect(
      clipboardKeyAction(key("Backspace"), IDLE_COMPOSITION, "macos", true),
    ).toEqual({ type: "back" });
    expect(
      clipboardKeyAction(key("Backspace"), IDLE_COMPOSITION, "macos", false),
    ).toBeNull();
    // Shift+Backspace is still typing.
    expect(
      clipboardKeyAction(
        key("Backspace", { shiftKey: true }),
        IDLE_COMPOSITION,
        "macos",
        true,
      ),
    ).toBeNull();
  });

  it("acts once for a held Enter or Backspace, but keeps moving", () => {
    for (const held of [
      key("Enter", { repeat: true }),
      key("NumpadEnter", { repeat: true }),
      key("Enter", { metaKey: true, repeat: true }),
      key("Backspace", { metaKey: true, repeat: true }),
      key("Backspace", { metaKey: true, shiftKey: true, repeat: true }),
    ])
      expect(
        clipboardKeyAction(held, IDLE_COMPOSITION, "macos", false),
      ).toBeNull();
    expect(
      clipboardKeyAction(
        key("Backspace", { repeat: true }),
        IDLE_COMPOSITION,
        "macos",
        true,
      ),
    ).toBeNull();
    expect(
      clipboardKeyAction(
        key("ArrowDown", { repeat: true }),
        IDLE_COMPOSITION,
        "macos",
        false,
      ),
    ).toEqual({ type: "move", delta: 1 });
  });

  it("moves with the arrow keys and leaves other keys alone", () => {
    expect(
      clipboardKeyAction(key("ArrowDown"), IDLE_COMPOSITION, "macos", false),
    ).toEqual({ type: "move", delta: 1 });
    expect(
      clipboardKeyAction(key("ArrowUp"), IDLE_COMPOSITION, "windows", false),
    ).toEqual({ type: "move", delta: -1 });
    expect(
      clipboardKeyAction(key("KeyA"), IDLE_COMPOSITION, "macos", false),
    ).toBeNull();
  });

  it("follows IME rules: Hangul keeps working, other IMEs own the keys", () => {
    const hangul = { active: true, hangul: true };
    expect(
      clipboardKeyAction(
        key("Enter", { composing: true }),
        hangul,
        "macos",
        false,
      ),
    ).toEqual({ type: "pasteAfterComposition" });
    expect(
      clipboardKeyAction(
        key("ArrowDown", { composing: true }),
        hangul,
        "macos",
        false,
      ),
    ).toEqual({ type: "move", delta: 1 });
    // Backspace while composing edits the syllable, even if it is the only text.
    expect(
      clipboardKeyAction(
        key("Backspace", { composing: true }),
        hangul,
        "macos",
        true,
      ),
    ).toBeNull();
    const japanese = { active: true, hangul: false };
    expect(
      clipboardKeyAction(
        key("Enter", { composing: true }),
        japanese,
        "macos",
        false,
      ),
    ).toBeNull();
  });

  it("labels the keys per platform", () => {
    expect(clipboardKeyLabels("macos").paste).toBe("⌘V");
    expect(clipboardKeyLabels("windows").copy).toBe("Ctrl+↵");
  });
});
