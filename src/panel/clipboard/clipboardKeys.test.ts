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
  const act = (
    input: ClipboardKeyInput,
    platform: "macos" | "windows" = "macos",
    composition = IDLE_COMPOSITION,
  ) => clipboardKeyAction(input, composition, platform);

  it("pastes with Enter; the modifier with Enter does nothing", () => {
    expect(act(key("Enter"))).toEqual({ type: "paste" });
    expect(act(key("NumpadEnter"), "windows")).toEqual({ type: "paste" });
    // There is no copy-only key.
    expect(act(key("Enter", { metaKey: true }))).toBeNull();
    expect(act(key("NumpadEnter", { ctrlKey: true }), "windows")).toBeNull();
    expect(act(key("Enter", { altKey: true }), "windows")).toBeNull();
    expect(act(key("Enter", { ctrlKey: true }))).toBeNull();
  });

  it("deletes one item or asks to clear all", () => {
    expect(act(key("Backspace", { metaKey: true }))).toEqual({
      type: "delete",
    });
    expect(act(key("Backspace", { metaKey: true, shiftKey: true }))).toEqual({
      type: "clearAll",
    });
    expect(
      act(key("Backspace", { ctrlKey: true, shiftKey: true }), "windows"),
    ).toEqual({ type: "clearAll" });
  });

  it("closes with Escape; Backspace is only typing", () => {
    expect(act(key("Escape"))).toEqual({ type: "close" });
    expect(act(key("Escape"), "windows")).toEqual({ type: "close" });
    expect(act(key("Backspace"))).toBeNull();
    expect(act(key("Backspace", { shiftKey: true }))).toBeNull();
  });

  it("acts once for a held Enter or Backspace, but keeps moving", () => {
    for (const held of [
      key("Enter", { repeat: true }),
      key("NumpadEnter", { repeat: true }),
      key("Backspace", { metaKey: true, repeat: true }),
      key("Backspace", { metaKey: true, shiftKey: true, repeat: true }),
    ])
      expect(act(held)).toBeNull();
    expect(act(key("ArrowDown", { repeat: true }))).toEqual({
      type: "move",
      delta: 1,
    });
  });

  it("moves with the arrow keys and leaves other keys alone", () => {
    expect(act(key("ArrowDown"))).toEqual({ type: "move", delta: 1 });
    expect(act(key("ArrowUp"), "windows")).toEqual({ type: "move", delta: -1 });
    expect(act(key("KeyA"))).toBeNull();
  });

  it("follows IME rules: Hangul keeps working, other IMEs own the keys", () => {
    const hangul = { active: true, hangul: true };
    expect(act(key("Enter", { composing: true }), "macos", hangul)).toEqual({
      type: "pasteAfterComposition",
    });
    expect(act(key("ArrowDown", { composing: true }), "macos", hangul)).toEqual(
      { type: "move", delta: 1 },
    );
    expect(
      act(key("Backspace", { composing: true }), "macos", hangul),
    ).toBeNull();
    const japanese = { active: true, hangul: false };
    expect(
      act(key("Enter", { composing: true }), "macos", japanese),
    ).toBeNull();
  });

  it("labels the keys per platform", () => {
    expect(clipboardKeyLabels("macos")).toEqual({
      delete: "⌘⌫",
      clearAll: "⌘⇧⌫",
    });
    expect(clipboardKeyLabels("windows").delete).toBe("Ctrl+⌫");
  });
});
