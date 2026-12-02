import type { Bridge } from "./bridge";
import { createFakeBridge, type FakeBridgeControls } from "./fakeBridge";
import { FAKE_QUICKLINKS } from "./fakeData";
import { createTauriBridge } from "./tauriBridge";
import {
  SHORTCUT_ACTIONS,
  type Bootstrap,
  type Platform,
  type ShortcutAction,
} from "./types";

declare global {
  interface Window {
    /** Present only outside Tauri, so tests and previews can drive the fake core. */
    __ratelpawFake?: FakeBridgeControls;
  }
}

/** Preview-only URL parameter: `?fake-unavailable=togglePanel`. */
const FAKE_UNAVAILABLE_PARAM = "fake-unavailable";
/** Preview-only URL parameter: `?fake-settings-unreadable`. */
const FAKE_SETTINGS_UNREADABLE_PARAM = "fake-settings-unreadable";
/** Preview-only URL parameter: `?fake-window-manager=Rectangle`. */
const FAKE_WINDOW_MANAGER_PARAM = "fake-window-manager";
/** Preview-only URL parameter: `?fake-dropped-quicklinks=2`. */
const FAKE_DROPPED_QUICKLINKS_PARAM = "fake-dropped-quicklinks";
/** Preview-only URL parameter: `?fake-shared-script-folder`. */
const FAKE_SHARED_SCRIPT_FOLDER_PARAM = "fake-shared-script-folder";
/** Preview-only URL parameter: `?fake-scripts-left-out` (two sample entries, or `=tricky`). */
const FAKE_SCRIPTS_LEFT_OUT_PARAM = "fake-scripts-left-out";
/** Preview-only URL parameter: `?fake-input-source=com.example.gone` (stored setting). */
const FAKE_INPUT_SOURCE_PARAM = "fake-input-source";
/** Preview-only URL parameter: `?fake-accessibility-denied` (macOS permission missing). */
const FAKE_ACCESSIBILITY_DENIED_PARAM = "fake-accessibility-denied";
/** Preview-only URL parameter: `?fake-bookmarks-blocked` (macOS refuses the bookmark files). */
const FAKE_BOOKMARKS_BLOCKED_PARAM = "fake-bookmarks-blocked";
/** Preview-only URL parameter: `?fake-scripts-left-out-total=57` (more than listed). */
const FAKE_SCRIPTS_LEFT_OUT_TOTAL_PARAM = "fake-scripts-left-out-total";

/** A whole number from the URL parameter `name`, or 0. */
function fakeCount(name: string): number {
  const value = Number(new URLSearchParams(window.location.search).get(name));
  return Number.isSafeInteger(value) && value > 0 ? value : 0;
}

/**
 * Sample refused script files: none without the parameter, two plain names
 * with it, and names holding a line break and a right-to-left override
 * with `=tricky`.
 */
function fakeLeftOut(value: string | null): Bootstrap["scriptsLeftOut"] {
  if (value === null) return [];
  if (value === "tricky")
    return [
      { fileName: "invoice\u202Ehs.txt", reason: "unsafeFile" },
      { fileName: "two\nlines.sh", reason: "outsideFolder" },
    ];
  return [
    { fileName: "x.sh", reason: "unsafeFile" },
    { fileName: "elsewhere.sh", reason: "outsideFolder" },
  ];
}

function guessPlatform(): Platform {
  const agent = navigator.userAgent;
  if (/Mac/i.test(agent)) return "macos";
  if (/Win/i.test(agent)) return "windows";
  return "linux";
}

function isShortcutAction(value: string): value is ShortcutAction {
  return (SHORTCUT_ACTIONS as readonly string[]).includes(value);
}

function fakeUnavailable(): ShortcutAction[] {
  return new URLSearchParams(window.location.search)
    .getAll(FAKE_UNAVAILABLE_PARAM)
    .filter(isShortcutAction);
}

function selectBridge(): Bridge {
  if ("__TAURI_INTERNALS__" in window) return createTauriBridge();
  const fake = createFakeBridge(guessPlatform(), {
    unavailable: fakeUnavailable(),
    settingsUnreadable: new URLSearchParams(window.location.search).has(
      FAKE_SETTINGS_UNREADABLE_PARAM,
    ),
    windowManagers: new URLSearchParams(window.location.search).getAll(
      FAKE_WINDOW_MANAGER_PARAM,
    ),
    quicklinks: FAKE_QUICKLINKS,
    droppedQuicklinks: fakeCount(FAKE_DROPPED_QUICKLINKS_PARAM),
    scriptFolderShared: new URLSearchParams(window.location.search).has(
      FAKE_SHARED_SCRIPT_FOLDER_PARAM,
    ),
    scriptsLeftOut: fakeLeftOut(
      new URLSearchParams(window.location.search).get(
        FAKE_SCRIPTS_LEFT_OUT_PARAM,
      ),
    ),
    inputSource: new URLSearchParams(window.location.search).get(
      FAKE_INPUT_SOURCE_PARAM,
    ),
    accessibilityGranted: !new URLSearchParams(window.location.search).has(
      FAKE_ACCESSIBILITY_DENIED_PARAM,
    ),
    bookmarkAccessBlocked: new URLSearchParams(window.location.search).has(
      FAKE_BOOKMARKS_BLOCKED_PARAM,
    ),
    ...(fakeCount(FAKE_SCRIPTS_LEFT_OUT_TOTAL_PARAM) > 0 && {
      scriptsLeftOutTotal: fakeCount(FAKE_SCRIPTS_LEFT_OUT_TOTAL_PARAM),
    }),
  });
  window.__ratelpawFake = fake.controls;
  return fake;
}

export const bridge: Bridge = selectBridge();

export * from "./bridge";
export * from "./quicklink";
export * from "./types";
