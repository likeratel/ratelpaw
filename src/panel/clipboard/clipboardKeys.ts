import type { Platform } from "../../bridge";
import {
  hasQuickRunModifier,
  type CompositionState,
  type PanelKeyInput,
} from "../keys";

// Clipboard history keys, matched by physical key (`event.code`) like the
// launcher's, so they work with Korean input on.

export interface ClipboardKeyInput extends PanelKeyInput {
  readonly shiftKey: boolean;
  /** The key is held down (auto-repeat). */
  readonly repeat?: boolean;
}

export type ClipboardKeyAction =
  | { readonly type: "move"; readonly delta: 1 | -1 }
  /** Enter: copy the selected item, and close (nothing is pasted). */
  | { readonly type: "copy" }
  /** Enter mid-syllable: copy once the IME has committed the text. */
  | { readonly type: "copyAfterComposition" }
  /** ⌘⌫ / Ctrl+Backspace: delete the selected item. */
  | { readonly type: "delete" }
  /** ⌘⇧⌫ / Ctrl+Shift+Backspace: clear all, after confirmation. */
  | { readonly type: "clearAll" }
  /** Esc: close the panel. */
  | { readonly type: "close" };

function isEnter(code: string): boolean {
  return code === "Enter" || code === "NumpadEnter";
}

/**
 * The clipboard action for a key press, or null to leave the key alone.
 * As in the launcher, a non-Hangul IME that is composing owns every key.
 * A held Enter or Backspace acts once: its repeats are ignored, so holding
 * the Enter that opened clipboard history does not copy, and holding
 * ⌘⌫ does not delete one item after another.
 */
export function clipboardKeyAction(
  input: ClipboardKeyInput,
  composition: CompositionState,
  platform: Platform,
): ClipboardKeyAction | null {
  const composing = input.composing || composition.active;
  if (composing && !composition.hangul) return null;
  if (
    input.repeat === true &&
    (isEnter(input.code) || input.code === "Backspace")
  )
    return null;

  if (hasQuickRunModifier(input, platform)) {
    if (input.code === "Backspace")
      return input.shiftKey ? { type: "clearAll" } : { type: "delete" };
    return null;
  }

  const plain =
    !input.metaKey && !input.ctrlKey && !input.altKey && !input.shiftKey;
  if (!plain) return null;
  switch (input.code) {
    case "ArrowDown":
      return { type: "move", delta: 1 };
    case "ArrowUp":
      return { type: "move", delta: -1 };
    case "Enter":
    case "NumpadEnter":
      return composition.active
        ? { type: "copyAfterComposition" }
        : { type: "copy" };
    case "Escape":
      return { type: "close" };
    default:
      return null;
  }
}

/** Key labels for the footer and buttons. */
export interface ClipboardKeyLabels {
  readonly delete: string;
  readonly clearAll: string;
}

export function clipboardKeyLabels(platform: Platform): ClipboardKeyLabels {
  return platform === "macos"
    ? { delete: "⌘⌫", clearAll: "⌘⇧⌫" }
    : { delete: "Ctrl+⌫", clearAll: "Ctrl+Shift+⌫" };
}
