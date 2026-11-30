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
  /** Enter: paste into the app that was in front. */
  | { readonly type: "paste" }
  /** Enter mid-syllable: paste once the IME has committed the text. */
  | { readonly type: "pasteAfterComposition" }
  /** ⌘Enter / Ctrl+Enter: copy only. */
  | { readonly type: "copy" }
  /** ⌘⌫ / Ctrl+Backspace: delete the selected item. */
  | { readonly type: "delete" }
  /** ⌘⇧⌫ / Ctrl+Shift+Backspace: clear all, after confirmation. */
  | { readonly type: "clearAll" }
  /** Esc, or ⌫ on an empty input: back to the launcher. */
  | { readonly type: "back" };

function isEnter(code: string): boolean {
  return code === "Enter" || code === "NumpadEnter";
}

/**
 * The clipboard action for a key press, or null to leave the key alone.
 * As in the launcher, a non-Hangul IME that is composing owns every key.
 * A held Enter or Backspace acts once: its repeats are ignored, so holding
 * the Enter that opened clipboard history does not paste, and holding
 * Backspace to empty the search does not leave the view.
 */
export function clipboardKeyAction(
  input: ClipboardKeyInput,
  composition: CompositionState,
  platform: Platform,
  queryEmpty: boolean,
): ClipboardKeyAction | null {
  const composing = input.composing || composition.active;
  if (composing && !composition.hangul) return null;
  if (
    input.repeat === true &&
    (isEnter(input.code) || input.code === "Backspace")
  )
    return null;

  if (hasQuickRunModifier(input, platform)) {
    if (isEnter(input.code) && !input.shiftKey) return { type: "copy" };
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
        ? { type: "pasteAfterComposition" }
        : { type: "paste" };
    case "Escape":
      return { type: "back" };
    case "Backspace":
      return queryEmpty && !composing ? { type: "back" } : null;
    default:
      return null;
  }
}

/** Key labels for the footer and buttons. */
export interface ClipboardKeyLabels {
  readonly copy: string;
  readonly delete: string;
  readonly clearAll: string;
  /** The paste shortcut of the platform, for "paste it yourself". */
  readonly paste: string;
}

export function clipboardKeyLabels(platform: Platform): ClipboardKeyLabels {
  return platform === "macos"
    ? { copy: "⌘↵", delete: "⌘⌫", clearAll: "⌘⇧⌫", paste: "⌘V" }
    : {
        copy: "Ctrl+↵",
        delete: "Ctrl+⌫",
        clearAll: "Ctrl+Shift+⌫",
        paste: "Ctrl+V",
      };
}
