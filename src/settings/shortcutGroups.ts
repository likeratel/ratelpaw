import type { ShortcutAction } from "../bridge/types";
import type { MessageKey } from "../i18n";

export interface ShortcutEntry {
  readonly action: ShortcutAction;
  /** The field's name: its own, without the group's title. */
  readonly label: MessageKey;
  /** What the row shows under the group's title (may equal `label`). */
  readonly short: MessageKey;
}

export interface ShortcutGroup {
  readonly title: MessageKey;
  readonly entries: readonly ShortcutEntry[];
}

/** The shortcuts as the settings window groups them. */
export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  {
    title: "settings.shortcutGroup.search",
    entries: [
      {
        action: "togglePanel",
        label: "settings.shortcut.togglePanel",
        short: "settings.shortcut.togglePanel",
      },
      {
        action: "fileSearch",
        label: "settings.shortcut.fileSearch",
        short: "settings.shortcut.fileSearch",
      },
      {
        action: "clipboardHistory",
        label: "settings.shortcut.clipboardHistory",
        short: "settings.shortcut.clipboardHistory",
      },
    ],
  },
  {
    title: "settings.shortcutGroup.halves",
    entries: [
      {
        action: "windowLeftHalf",
        label: "settings.shortcut.windowLeftHalf",
        short: "settings.shortcut.short.leftHalf",
      },
      {
        action: "windowRightHalf",
        label: "settings.shortcut.windowRightHalf",
        short: "settings.shortcut.short.rightHalf",
      },
      {
        action: "windowTopHalf",
        label: "settings.shortcut.windowTopHalf",
        short: "settings.shortcut.short.topHalf",
      },
      {
        action: "windowBottomHalf",
        label: "settings.shortcut.windowBottomHalf",
        short: "settings.shortcut.short.bottomHalf",
      },
      {
        action: "windowMaximize",
        label: "settings.shortcut.windowMaximize",
        short: "settings.shortcut.short.maximize",
      },
      {
        action: "windowCenter",
        label: "settings.shortcut.windowCenter",
        short: "settings.shortcut.short.center",
      },
    ],
  },
  {
    title: "settings.shortcutGroup.displays",
    entries: [
      {
        action: "windowNextDisplay",
        label: "settings.shortcut.windowNextDisplay",
        short: "settings.shortcut.short.nextDisplay",
      },
      {
        action: "windowPreviousDisplay",
        label: "settings.shortcut.windowPreviousDisplay",
        short: "settings.shortcut.short.previousDisplay",
      },
    ],
  },
  {
    title: "settings.shortcutGroup.quarters",
    entries: [
      {
        action: "windowTopLeftQuarter",
        label: "settings.shortcut.windowTopLeftQuarter",
        short: "settings.shortcut.short.topLeft",
      },
      {
        action: "windowTopRightQuarter",
        label: "settings.shortcut.windowTopRightQuarter",
        short: "settings.shortcut.short.topRight",
      },
      {
        action: "windowBottomLeftQuarter",
        label: "settings.shortcut.windowBottomLeftQuarter",
        short: "settings.shortcut.short.bottomLeft",
      },
      {
        action: "windowBottomRightQuarter",
        label: "settings.shortcut.windowBottomRightQuarter",
        short: "settings.shortcut.short.bottomRight",
      },
    ],
  },
  {
    title: "settings.shortcutGroup.thirds",
    entries: [
      {
        action: "windowFirstThird",
        label: "settings.shortcut.windowFirstThird",
        short: "settings.shortcut.short.firstThird",
      },
      {
        action: "windowCenterThird",
        label: "settings.shortcut.windowCenterThird",
        short: "settings.shortcut.short.centerThird",
      },
      {
        action: "windowLastThird",
        label: "settings.shortcut.windowLastThird",
        short: "settings.shortcut.short.lastThird",
      },
      {
        action: "windowFirstTwoThirds",
        label: "settings.shortcut.windowFirstTwoThirds",
        short: "settings.shortcut.short.firstTwoThirds",
      },
      {
        action: "windowLastTwoThirds",
        label: "settings.shortcut.windowLastTwoThirds",
        short: "settings.shortcut.short.lastTwoThirds",
      },
    ],
  },
];
