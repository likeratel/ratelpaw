import type { Platform } from "../bridge";

// Panel keys are matched by physical key (`event.code`), so they work the
// same with Korean input on: `event.key` is then a Hangul letter or
// "Process", but `event.code` is still "Digit1", "Enter", "ArrowDown", ….

export interface PanelKeyInput {
  readonly code: string;
  readonly metaKey: boolean;
  readonly ctrlKey: boolean;
  readonly altKey: boolean;
  /** Only Tab looks at it; absent means not pressed. */
  readonly shiftKey?: boolean;
  /** `KeyboardEvent.isComposing`, or keyCode 229 ("Process"). */
  readonly composing: boolean;
}

/** What the input's IME is doing, from composition events. */
export interface CompositionState {
  readonly active: boolean;
  /**
   * The current (or, once ended, the last) composition is Hangul, where one
   * keystroke commits the syllable. Reset when a new composition starts.
   */
  readonly hangul: boolean;
}

export type PanelKeyAction =
  | { readonly type: "move"; readonly delta: 1 | -1 }
  | { readonly type: "run" }
  /** Enter mid-syllable: run once the IME has committed the text. */
  | { readonly type: "runAfterComposition" }
  | { readonly type: "runIndex"; readonly index: number }
  /** ⌘Enter / Ctrl+Enter: show the selected item in Finder or Explorer. */
  | { readonly type: "reveal" }
  /** Tab: type the selected result's argument (script, quicklink). */
  | { readonly type: "argument" }
  /** Shift+Tab: leave the argument field. */
  | { readonly type: "leaveArgument" }
  | { readonly type: "hide" };

export const QUICK_RUN_COUNT = 9;

export const IDLE_COMPOSITION: CompositionState = {
  active: false,
  hangul: false,
};

const HANGUL = /[ᄀ-ᇿ㄰-㆏ꥠ-꥿가-힯ힰ-퟿]/;

export function isHangul(text: string): boolean {
  return HANGUL.test(text);
}

/** ⌘ on macOS; Ctrl or Alt elsewhere. */
export function hasQuickRunModifier(
  input: PanelKeyInput,
  platform: Platform,
): boolean {
  if (platform === "macos")
    return input.metaKey && !input.ctrlKey && !input.altKey;
  return (input.ctrlKey || input.altKey) && !input.metaKey;
}

function isEnter(code: string): boolean {
  return code === "Enter" || code === "NumpadEnter";
}

function quickRunIndex(code: string): number | null {
  const digit = /^Digit([1-9])$/.exec(code);
  return digit ? Number(digit[1]) - 1 : null;
}

/**
 * The panel action for a key press, or null to leave the key alone.
 *
 * While a non-Hangul IME (for example Japanese) is composing, every key
 * belongs to the IME. Hangul composition commits on any key, so the panel
 * keeps working; only Enter waits until the syllable is committed.
 */
export function panelKeyAction(
  input: PanelKeyInput,
  composition: CompositionState,
  platform: Platform,
): PanelKeyAction | null {
  const composing = input.composing || composition.active;
  if (composing && !composition.hangul) return null;

  const index = quickRunIndex(input.code);
  if (index !== null && hasQuickRunModifier(input, platform))
    return { type: "runIndex", index };
  if (isEnter(input.code) && hasQuickRunModifier(input, platform))
    return { type: "reveal" };

  const plain = !input.metaKey && !input.ctrlKey && !input.altKey;
  if (!plain) return null;
  switch (input.code) {
    case "ArrowDown":
      return { type: "move", delta: 1 };
    case "ArrowUp":
      return { type: "move", delta: -1 };
    case "Enter":
    case "NumpadEnter":
      // WebKit may end the composition before the Enter keydown arrives
      // (still flagged 229); the text is committed by then, so run now.
      return composition.active
        ? { type: "runAfterComposition" }
        : { type: "run" };
    case "Escape":
      return { type: "hide" };
    case "Tab":
      return input.shiftKey === true
        ? { type: "leaveArgument" }
        : { type: "argument" };
    default:
      return null;
  }
}

/** What the panel shows when Tab is pressed. */
export interface TabContext {
  /** Typing a result's argument. */
  readonly inArgument: boolean;
  /** A script's output is shown. */
  readonly showingOutput: boolean;
  /** The selected row answers the current query and takes an argument. */
  readonly selectedTakesArgument: boolean;
  /**
   * The rows on screen are for an older query and the query is not empty:
   * Tab waits for the new rows (and types an argument if the row it then
   * means takes one).
   */
  readonly rowsPending: boolean;
}

/**
 * Whether the panel handles a Tab action (`argument`, `leaveArgument`), or
 * leaves the key to the browser so it moves the focus (to a button). Only
 * argument mode, a fresh selected row that takes an argument, and rows
 * still loading for a typed query use it.
 */
export function panelHandlesTab(
  action: PanelKeyAction,
  context: TabContext,
): boolean {
  if (action.type !== "argument" && action.type !== "leaveArgument")
    return true;
  if (context.inArgument) return true;
  if (context.showingOutput) return false;
  return (
    action.type === "argument" &&
    (context.selectedTakesArgument || context.rowsPending)
  );
}

/**
 * Enter this soon after a script's output appeared belongs to the run that
 * produced it (a double press), not to the output view.
 */
export const OUTPUT_ENTER_GUARD_MS = 300;

export function isEarlyOutputEnter(
  now: number,
  outputShownAt: number | null,
): boolean {
  return outputShownAt !== null && now - outputShownAt < OUTPUT_ENTER_GUARD_MS;
}

/** Actions that run a result; a held-down key repeating them is ignored. */
export function isRunAction(action: PanelKeyAction): boolean {
  return (
    action.type === "run" ||
    action.type === "runAfterComposition" ||
    action.type === "runIndex" ||
    action.type === "reveal"
  );
}

/** Moves the selection by `delta`, wrapping around the ends. */
export function moveSelection(
  current: number,
  delta: number,
  count: number,
): number {
  if (count <= 0) return 0;
  return (((current + delta) % count) + count) % count;
}

/** Label of the quick-run key for row `index`, or null past the ninth row. */
export function quickRunLabel(
  index: number,
  platform: Platform,
): string | null {
  if (index < 0 || index >= QUICK_RUN_COUNT) return null;
  const digit = String(index + 1);
  return platform === "macos" ? `⌘${digit}` : `Ctrl+${digit}`;
}

/** The quick-run keys as one footer label: ⌘1–9 on macOS, Ctrl+1–9 elsewhere. */
export function quickRunRangeLabel(platform: Platform): string {
  const range = `1–${QUICK_RUN_COUNT}`;
  return platform === "macos" ? `⌘${range}` : `Ctrl+${range}`;
}

/** Label of the reveal key: ⌘↵ on macOS, Ctrl+↵ elsewhere. */
export function revealKeyLabel(platform: Platform): string {
  return platform === "macos" ? "⌘↵" : "Ctrl+↵";
}

/** Which row a run request means, resolved against the rows it runs on. */
export type RunTarget =
  | { readonly kind: "selected" }
  | { readonly kind: "index"; readonly index: number };

/** Run a result, show it in Finder/Explorer, or type its argument. */
export type RunMode = "run" | "reveal" | "argument";

export function targetIndex(target: RunTarget, selected: number): number {
  return target.kind === "index" ? target.index : selected;
}

/**
 * WebView2 can deliver the Enter that commits a Hangul syllable twice: once
 * flagged as composing, then again as a plain Enter. A plain Enter this soon
 * after one was scheduled to run after composition is that duplicate.
 */
export const DUPLICATE_ENTER_MS = 300;

export function isDuplicateEnter(
  now: number,
  scheduledAt: number | null,
): boolean {
  return scheduledAt !== null && now - scheduledAt < DUPLICATE_ENTER_MS;
}
