import type { Platform } from "../bridge";

// Converts a key press into a Tauri accelerator string such as
// "Alt+Space" or "CmdOrCtrl+Shift+K". Uses `event.code` (the physical key) so
// the result is the same whatever the input source: with Korean input on,
// `event.key` is a Hangul letter or "Process", but `event.code` stays "KeyK".

export interface AcceleratorInput {
  readonly key: string;
  readonly code: string;
  readonly metaKey: boolean;
  readonly ctrlKey: boolean;
  readonly altKey: boolean;
  readonly shiftKey: boolean;
}

export type AcceleratorResult =
  | { readonly kind: "ok"; readonly accelerator: string }
  /** Only modifiers are down so far; keep listening. */
  | { readonly kind: "pending" }
  /** A global shortcut needs Cmd/Ctrl, Alt or Super, not just Shift. */
  | { readonly kind: "needsModifier" }
  | { readonly kind: "unsupported" };

const MODIFIER_CODES: ReadonlySet<string> = new Set([
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "CapsLock",
  "Fn",
  "FnLock",
]);

const MODIFIER_KEYS: ReadonlySet<string> = new Set([
  "Meta",
  "Control",
  "Alt",
  "AltGraph",
  "Shift",
  "OS",
  "Super",
  "Hyper",
  "Fn",
  "CapsLock",
]);

const NAMED_CODES: Readonly<Record<string, string>> = {
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Escape: "Escape",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Minus: "Minus",
  Equal: "Equal",
  BracketLeft: "BracketLeft",
  BracketRight: "BracketRight",
  Backslash: "Backslash",
  Semicolon: "Semicolon",
  Quote: "Quote",
  Backquote: "Backquote",
  Comma: "Comma",
  Period: "Period",
  Slash: "Slash",
};

const MAX_FUNCTION_KEY = 24;

/** Accelerator key name for a physical key code, or null if unsupported. */
export function keyNameForCode(code: string): string | null {
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1];
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1];
  const fn = /^F([0-9]{1,2})$/.exec(code);
  if (fn && Number(fn[1]) >= 1 && Number(fn[1]) <= MAX_FUNCTION_KEY)
    return `F${fn[1]}`;
  return NAMED_CODES[code] ?? null;
}

function isModifierOnly(input: AcceleratorInput): boolean {
  return MODIFIER_CODES.has(input.code) || MODIFIER_KEYS.has(input.key);
}

function modifierNames(input: AcceleratorInput, platform: Platform): string[] {
  const isMac = platform === "macos";
  const command = isMac ? input.metaKey : input.ctrlKey;
  const extraCtrl = isMac && input.ctrlKey;
  const superKey = !isMac && input.metaKey;
  return [
    command ? "CmdOrCtrl" : null,
    extraCtrl ? "Ctrl" : null,
    superKey ? "Super" : null,
    input.altKey ? "Alt" : null,
    input.shiftKey ? "Shift" : null,
  ].filter((name): name is string => name !== null);
}

export function acceleratorFromEvent(
  input: AcceleratorInput,
  platform: Platform,
): AcceleratorResult {
  if (isModifierOnly(input)) return { kind: "pending" };
  const key = keyNameForCode(input.code);
  if (key === null) return { kind: "unsupported" };
  const modifiers = modifierNames(input, platform);
  const hasPrimary = modifiers.some((name) => name !== "Shift");
  if (!hasPrimary) return { kind: "needsModifier" };
  return { kind: "ok", accelerator: [...modifiers, key].join("+") };
}

const COMMAND_ALIASES: ReadonlySet<string> = new Set([
  "cmdorctrl",
  "commandorcontrol",
  "cmd",
  "command",
  "super",
  "meta",
]);

const OPTION_ALIASES: ReadonlySet<string> = new Set(["alt", "option"]);

/**
 * Whether `accelerator` is exactly Option+Command+Space (either order),
 * which Finder's search window may own.
 */
export function isFinderSearchShortcut(
  accelerator: string,
  platform: Platform,
): boolean {
  if (platform !== "macos") return false;
  const parts = accelerator.split("+").map((part) => part.trim().toLowerCase());
  if (parts.length !== 3 || parts[2] !== "space") return false;
  const [first, second] = parts;
  return (
    (COMMAND_ALIASES.has(first) && OPTION_ALIASES.has(second)) ||
    (OPTION_ALIASES.has(first) && COMMAND_ALIASES.has(second))
  );
}

/** Whether `accelerator` is exactly Command+Space, which Spotlight owns. */
export function isSpotlightShortcut(
  accelerator: string,
  platform: Platform,
): boolean {
  if (platform !== "macos") return false;
  const parts = accelerator.split("+").map((part) => part.trim().toLowerCase());
  return (
    parts.length === 2 && COMMAND_ALIASES.has(parts[0]) && parts[1] === "space"
  );
}

const MAC_SYMBOLS: Readonly<Record<string, string>> = {
  cmdorctrl: "⌘",
  commandorcontrol: "⌘",
  cmd: "⌘",
  command: "⌘",
  super: "⌘",
  meta: "⌘",
  ctrl: "⌃",
  control: "⌃",
  alt: "⌥",
  option: "⌥",
  shift: "⇧",
};

const OTHER_NAMES: Readonly<Record<string, string>> = {
  cmdorctrl: "Ctrl",
  commandorcontrol: "Ctrl",
  ctrl: "Ctrl",
  control: "Ctrl",
  super: "Win",
  meta: "Win",
  alt: "Alt",
  shift: "Shift",
};

/** Human-readable form: "⌘Space" on macOS, "Alt+Space" elsewhere. */
export function formatAccelerator(
  accelerator: string,
  platform: Platform,
): string {
  if (accelerator === "") return "";
  const parts = accelerator.split("+");
  if (platform === "macos")
    return parts
      .map((part) => MAC_SYMBOLS[part.toLowerCase()] ?? part)
      .join("");
  return parts.map((part) => OTHER_NAMES[part.toLowerCase()] ?? part).join("+");
}
