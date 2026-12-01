import type { Bootstrap, Platform } from "../bridge";
import { formatAccelerator } from "../settings/accelerator";

/** What the panel needs to know about the app beyond its own state. */
export interface PanelEnvironment {
  readonly platform: Platform;
  /**
   * The clipboard history shortcut as keycap text (⌘⌃V), or null when it is
   * disabled or the system refused to register it: the footer only lists
   * keys that work.
   */
  readonly clipboardShortcut: string | null;
}

export function panelEnvironment(bootstrap: Bootstrap): PanelEnvironment {
  const accelerator = bootstrap.settings.shortcuts.clipboardHistory;
  const working =
    accelerator !== "" &&
    !bootstrap.unavailableShortcuts.includes("clipboardHistory");
  return {
    platform: bootstrap.platform,
    clipboardShortcut: working
      ? formatAccelerator(accelerator, bootstrap.platform)
      : null,
  };
}
