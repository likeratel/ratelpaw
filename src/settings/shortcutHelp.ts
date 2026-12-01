import {
  SHORTCUT_ACTIONS,
  type Platform,
  type Settings,
  type ShortcutAction,
} from "../bridge/types";
import type { MessageKey } from "../i18n";
import { isFinderSearchShortcut, isSpotlightShortcut } from "./accelerator";

/**
 * The shortcut a save refused as taken most likely tried: the first one
 * that is set and either new (differs from `saved`) or already known not to
 * register (`unavailable`). Shortcuts that were registered and unchanged
 * cannot be the one refused. Falls back to the panel's.
 */
export function refusedShortcut(
  attempted: Settings,
  saved: Settings,
  unavailable: readonly ShortcutAction[],
): string {
  const suspect = SHORTCUT_ACTIONS.find((action) => {
    const accelerator = attempted.shortcuts[action];
    return (
      accelerator !== "" &&
      (accelerator !== saved.shortcuts[action] || unavailable.includes(action))
    );
  });
  return attempted.shortcuts[suspect ?? "togglePanel"];
}

/** How to free a shortcut the system refused to register. */
export function shortcutHelp(
  accelerator: string,
  platform: Platform,
): MessageKey {
  if (isSpotlightShortcut(accelerator, platform))
    return "settings.shortcut.spotlight";
  if (isFinderSearchShortcut(accelerator, platform))
    return "settings.shortcut.finderSearch";
  return "settings.shortcut.otherApp";
}
