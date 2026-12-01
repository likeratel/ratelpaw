import { z } from "zod";
import {
  charCount,
  foldKeyword,
  hasSpaceOrControl,
  MAX_QUICKLINK_KEYWORD,
  MAX_QUICKLINK_NAME,
  MAX_QUICKLINK_URL,
  MAX_QUICKLINKS,
  QUICKLINK_ID_PATTERN,
  templateProblem,
  webTemplateProblem,
} from "./quicklink";

// Zod schemas for every payload in CONTRACT.md. Anything that crosses the
// bridge is parsed with these before the UI uses it.

export const PLATFORMS = ["macos", "windows", "linux"] as const;
export const LOCALES = ["en", "ko"] as const;
export const RESULT_KINDS = [
  "command",
  "app",
  "file",
  "script",
  "quicklink",
  "web",
] as const;
/** Search engines of the web search items; "off" shows none. */
export const SEARCH_ENGINES = [
  "google",
  "naver",
  "duckDuckGo",
  "bing",
  "custom",
  "off",
] as const;
/** The window management shortcuts, in the core's order. */
export const WINDOW_SHORTCUT_ACTIONS = [
  "windowLeftHalf",
  "windowRightHalf",
  "windowTopHalf",
  "windowBottomHalf",
  "windowMaximize",
  "windowCenter",
  "windowNextDisplay",
] as const;
export const SHORTCUT_ACTIONS = [
  "togglePanel",
  "clipboardHistory",
  ...WINDOW_SHORTCUT_ACTIONS,
] as const;
export const PANEL_MODES = ["launcher", "clipboard"] as const;
export const CLIP_KINDS = ["text", "image"] as const;
export const NOT_PASTED_REASONS = [
  "accessibility",
  "noTarget",
  "focusLost",
] as const;

/** Mirrors the core's limits; the core rejects anything longer. */
export const MAX_QUERY_LENGTH = 256;
export const MAX_RESULT_ID_BYTES = 512;
export const MAX_RESULTS = 50;
export const MAX_ICON_URL_LENGTH = 64 * 1024;
/**
 * Where icons may come from: the core's icon scheme (macOS/Linux form, then
 * WebView2's), or an inline image (the browser preview). Anything else is
 * rejected so a result can never make the panel load a remote URL.
 */
export const ICON_URL_PREFIXES = [
  "ratelpaw-icon://localhost/",
  "http://ratelpaw-icon.localhost/",
  "data:image/",
] as const;
export const SETTINGS_VERSION = 1;
/** Bounds for `Bootstrap.windowManagers` (the core lists a few fixed names). */
export const MAX_WINDOW_MANAGERS = 16;
export const MAX_WINDOW_MANAGER_NAME = 64;

/** Script and argument limits, as the core validates them. */
export const MAX_ARGUMENT_LENGTH = 1024;
export const MAX_SCRIPT_FOLDER_LENGTH = 1024;
export const MAX_PLACEHOLDER_LENGTH = 100;
/** Output a script run returns (the core keeps 64 KB of bytes). */
export const MAX_SCRIPT_OUTPUT_LENGTH = 64 * 1024;
export const MAX_SCRIPT_TIMEOUT_SECONDS = 300;
export const MAX_PATH_LENGTH = 4096;
/** Why a script folder entry was refused (`Bootstrap.scriptsLeftOut`). */
export const LEFT_OUT_REASONS = [
  "outsideFolder",
  "unsafeFile",
  "unsafeFolder",
] as const;
export const MAX_LEFT_OUT = 50;
/** A file name, as long as file systems allow. */
const MAX_LEFT_OUT_NAME = 1024;

/** Clipboard limits, as the core validates them. */
export const MAX_ITEMS_RANGE = { min: 1, max: 5000 } as const;
export const MAX_DAYS_RANGE = { min: 1, max: 365 } as const;
export const MAX_EXCLUDED_APPS = 100;
export const MAX_EXCLUDED_APP_CHARS = 255;
/** What Rust's `char::is_control` matches (Unicode category Cc). */
const CONTROL_CHARACTER = /[\u0000-\u001f\u007f-\u009f]/;
export const MAX_CLIPBOARD_ITEMS = 200;
/** Clipboard ids are positive decimal numbers the core issued. */
export const CLIP_ID_PATTERN = /^[1-9][0-9]{0,18}$/;
/** Where clipboard thumbnails may come from (see ICON_URL_PREFIXES). */
export const CLIP_IMAGE_URL_PREFIXES = [
  "ratelpaw-clip://localhost/",
  "http://ratelpaw-clip.localhost/",
  "data:image/",
] as const;

/**
 * A string of at most `max` characters (code points), counted as the core
 * counts them: zod's `max` counts UTF-16 units, so text outside the BMP
 * (emoji) would be refused at half the core's limit.
 */
function chars(max: number) {
  return z.string().refine((text) => charCount(text) <= max, {
    message: `At most ${max} characters`,
  });
}

export const platformSchema = z.enum(PLATFORMS);
export const localeSchema = z.enum(LOCALES);
export const resultKindSchema = z.enum(RESULT_KINDS);

export const panelModeSchema = z.enum(PANEL_MODES);

export const shortcutsSchema = z.object({
  togglePanel: z.string(),
  clipboardHistory: z.string(),
  windowLeftHalf: z.string(),
  windowRightHalf: z.string(),
  windowTopHalf: z.string(),
  windowBottomHalf: z.string(),
  windowMaximize: z.string(),
  windowCenter: z.string(),
  windowNextDisplay: z.string(),
});

/** An entry of `excludedApps`: a bundle id (macOS) or executable name (Windows). */
export const excludedAppSchema = chars(MAX_EXCLUDED_APP_CHARS)
  .refine((app) => app !== "", { message: "Required" })
  .refine((app) => app.trim() === app, {
    message: "No surrounding spaces",
  })
  .refine((app) => !CONTROL_CHARACTER.test(app), {
    message: "No control characters",
  });

export const clipboardSettingsSchema = z.object({
  /** False pauses recording. */
  enabled: z.boolean(),
  maxItems: z.number().int().min(MAX_ITEMS_RANGE.min).max(MAX_ITEMS_RANGE.max),
  maxDays: z.number().int().min(MAX_DAYS_RANGE.min).max(MAX_DAYS_RANGE.max),
  /** Bundle ids (macOS) or executable names (Windows). */
  excludedApps: z.array(excludedAppSchema).max(MAX_EXCLUDED_APPS),
});

/**
 * What the settings window's app dialog may answer: a macOS bundle id
 * (reverse-DNS characters only, the core's `is_bundle_id`) or a Windows
 * executable name (`….exe`, the core's `is_executable_name`).
 */
const BUNDLE_ID = /^[A-Za-z0-9.-]+$/;
// `s`: any character before ".exe", line separators included, as in the
// core (which only checks the ending).
const EXECUTABLE_NAME = /^.+\.exe$/is;

/** `choose_excluded_app`: the app picked, or null if cancelled. */
export const excludedAppChoiceSchema = excludedAppSchema
  .refine((app) => BUNDLE_ID.test(app) || EXECUTABLE_NAME.test(app), {
    message: "A bundle id or an .exe name",
  })
  .nullable();

const noControl = (text: string) => !CONTROL_CHARACTER.test(text);

export const scriptSettingsSchema = z.object({
  /** An absolute folder, or null for the default `<app data>/scripts`. */
  folder: chars(MAX_SCRIPT_FOLDER_LENGTH)
    .refine((folder) => folder !== "", { message: "Required" })
    .refine(noControl, { message: "No control characters" })
    .nullable(),
});

/** `choose_script_folder`: the folder picked, or null if cancelled. */
export const scriptFolderChoiceSchema = scriptSettingsSchema.shape.folder;

export const quicklinkSchema = z.object({
  id: z.string().regex(QUICKLINK_ID_PATTERN),
  name: chars(MAX_QUICKLINK_NAME)
    .refine((name) => name !== "", { message: "Required" })
    .refine((name) => name.trim() === name, {
      message: "No surrounding spaces",
    })
    .refine(noControl, { message: "No control characters" }),
  /** http, https or mailto; `{query}` marks where the query goes. */
  url: z.string().refine((url) => templateProblem(url) === null, {
    message: "Only http://, https:// and mailto: links",
  }),
  keyword: chars(MAX_QUICKLINK_KEYWORD)
    .refine((keyword) => keyword !== "", { message: "Required" })
    .refine((keyword) => !hasSpaceOrControl(keyword), {
      message: "No spaces",
    })
    .optional(),
});

export const quicklinksSchema = z
  .array(quicklinkSchema)
  .max(MAX_QUICKLINKS)
  .refine(
    (links) => new Set(links.map((link) => link.id)).size === links.length,
    { message: "Quicklink ids must be unique" },
  )
  .refine(
    (links) => {
      const keywords = links.flatMap((link) =>
        link.keyword === undefined ? [] : [foldKeyword(link.keyword)],
      );
      return new Set(keywords).size === keywords.length;
    },
    { message: "Quicklink keywords must be unique" },
  );

/**
 * `Settings.webSearch`. The custom URL is kept while another engine is
 * chosen (switching back restores it) and checked as a template only while
 * `custom` is.
 */
export const webSearchSettingsSchema = z
  .object({
    engine: z.enum(SEARCH_ENGINES),
    customUrl: chars(MAX_QUICKLINK_URL).refine(noControl, {
      message: "No control characters",
    }),
  })
  .refine(
    (web) =>
      web.engine !== "custom" || webTemplateProblem(web.customUrl) === null,
    { message: "Enter a valid search URL with {query}" },
  );

export const settingsSchema = z.object({
  version: z.literal(SETTINGS_VERSION),
  shortcuts: shortcutsSchema,
  launchAtLogin: z.boolean(),
  clipboard: clipboardSettingsSchema,
  scripts: scriptSettingsSchema,
  quicklinks: quicklinksSchema,
  webSearch: webSearchSettingsSchema,
});

export const bootstrapSchema = z
  .object({
    settings: settingsSchema,
    platform: platformSchema,
    unavailableShortcuts: z.array(z.enum(SHORTCUT_ACTIONS)),
    /** The settings file could not be used; `settings` are defaults until saved. */
    settingsUnreadable: z.boolean(),
    /** Known window management apps running now (macOS); their shortcuts may overlap. */
    windowManagers: z
      .array(z.string().max(MAX_WINDOW_MANAGER_NAME))
      .max(MAX_WINDOW_MANAGERS),
    /** The script folder in use (the settings' or the default). */
    scriptFolder: chars(MAX_PATH_LENGTH),
    /** The folder used when the settings name none. */
    defaultScriptFolder: chars(MAX_PATH_LENGTH),
    /** The script folder is inside Downloads or a shared folder. */
    scriptFolderShared: z.boolean(),
    /** Script folder entries refused without being read, by name. */
    scriptsLeftOut: z
      .array(
        z.object({
          fileName: chars(MAX_LEFT_OUT_NAME),
          reason: z.enum(LEFT_OUT_REASONS),
        }),
      )
      .max(MAX_LEFT_OUT),
    /** How many entries were refused in all, also past those named. */
    scriptsLeftOutTotal: z.number().int().min(0).max(Number.MAX_SAFE_INTEGER),
    /** Stored quicklinks left out at launch; zero once settings are saved. */
    droppedQuicklinks: z.number().int().min(0).max(Number.MAX_SAFE_INTEGER),
  })
  .refine(
    (bootstrap) =>
      bootstrap.scriptsLeftOutTotal >= bootstrap.scriptsLeftOut.length,
    { message: "scriptsLeftOutTotal counts every entry listed" },
  );

export const searchRequestSchema = z.object({
  query: chars(MAX_QUERY_LENGTH),
  locale: localeSchema,
  /** Grows with every search the panel sends; the core cancels older ones. */
  sequence: z.number().int().min(0).max(Number.MAX_SAFE_INTEGER),
});

export const resultIdSchema = z.string().min(1).max(MAX_RESULT_ID_BYTES);

export const iconUrlSchema = z
  .string()
  .max(MAX_ICON_URL_LENGTH)
  .refine((url) => ICON_URL_PREFIXES.some((prefix) => url.startsWith(prefix)), {
    message: "Icons come from the core's icon scheme only",
  });

/** The one argument a result takes (scripts, quicklinks with `{query}`). */
export const resultArgumentSchema = z.object({
  placeholder: chars(MAX_PLACEHOLDER_LENGTH),
  /** It cannot run without one; Enter asks for it first. */
  required: z.boolean(),
  /** Already in the query (`g rust` → "rust"); Enter runs with it. */
  value: chars(MAX_ARGUMENT_LENGTH).nullable(),
});

export const searchResultSchema = z.object({
  id: resultIdSchema,
  title: z.string(),
  subtitle: z.string().nullable(),
  kind: resultKindSchema,
  icon: iconUrlSchema.nullable(),
  revealable: z.boolean(),
  argument: resultArgumentSchema.nullable(),
});

/** An argument the panel sends with `run_result`. */
export const argumentSchema = chars(MAX_ARGUMENT_LENGTH)
  .refine(noControl, { message: "No control characters" })
  .nullable();

/** What an output-mode script answers. */
export const scriptOutputSchema = z.object({
  title: z.string(),
  /** null when it was stopped (time limit or a signal). */
  exitCode: z.number().int().nullable(),
  timedOut: z.boolean(),
  timeoutSeconds: z.number().int().min(0).max(MAX_SCRIPT_TIMEOUT_SECONDS),
  /** Standard output and error together, the first 64 KB. */
  output: z.string().max(MAX_SCRIPT_OUTPUT_LENGTH),
  truncated: z.boolean(),
  /** The panel closed while it ran; shown at the next opening. */
  deferred: z.boolean(),
});

export const runOutcomeSchema = scriptOutputSchema.nullable();

export const searchResponseSchema = z.object({
  results: z.array(searchResultSchema).max(MAX_RESULTS),
  complete: z.boolean(),
});

export const searchUpdatedSchema = z.object({
  query: chars(MAX_QUERY_LENGTH),
});

/** Payload of `panel-shown` and `panel-mode-requested`. */
export const panelModePayloadSchema = z.object({ mode: panelModeSchema });

export const clipboardQuerySchema = z.object({
  query: chars(MAX_QUERY_LENGTH),
});

export const clipIdSchema = z.string().regex(CLIP_ID_PATTERN);

export const clipImageUrlSchema = z
  .string()
  .max(MAX_ICON_URL_LENGTH)
  .refine(
    (url) => CLIP_IMAGE_URL_PREFIXES.some((prefix) => url.startsWith(prefix)),
    { message: "Thumbnails come from the core's clipboard scheme only" },
  );

export const clipboardItemSchema = z.object({
  id: clipIdSchema,
  kind: z.enum(CLIP_KINDS),
  /** The start of a text item. */
  text: z.string().nullable(),
  /** Characters in a text item. */
  textLength: z.number().int().min(0).nullable(),
  image: z
    .object({
      url: clipImageUrlSchema,
      width: z.number().int().min(0),
      height: z.number().int().min(0),
    })
    .nullable(),
  sourceApp: z.string().nullable(),
  /** When it was last copied, in ms since the Unix epoch. */
  copiedAt: z.number().int(),
});

export const clipboardPageSchema = z.object({
  items: z.array(clipboardItemSchema).max(MAX_CLIPBOARD_ITEMS),
  recording: z.boolean(),
  pasteAllowed: z.boolean(),
});

export const pasteOutcomeSchema = z.object({
  pasted: z.boolean(),
  reason: z.enum(NOT_PASTED_REASONS).nullable(),
});

export const ipcErrorSchema = z.object({
  code: z.string(),
  message: z.string(),
});

export type Platform = z.infer<typeof platformSchema>;
export type Locale = z.infer<typeof localeSchema>;
export type ResultKind = z.infer<typeof resultKindSchema>;
export type ShortcutAction = (typeof SHORTCUT_ACTIONS)[number];
export type Shortcuts = z.infer<typeof shortcutsSchema>;
export type ClipboardSettings = z.infer<typeof clipboardSettingsSchema>;
export type PanelMode = z.infer<typeof panelModeSchema>;
export type PanelModePayload = z.infer<typeof panelModePayloadSchema>;
export type ClipboardItem = z.infer<typeof clipboardItemSchema>;
export type ClipboardPage = z.infer<typeof clipboardPageSchema>;
export type PasteOutcome = z.infer<typeof pasteOutcomeSchema>;
export type Settings = z.infer<typeof settingsSchema>;
export type Bootstrap = z.infer<typeof bootstrapSchema>;
export type SearchRequest = z.infer<typeof searchRequestSchema>;
export type SearchResult = z.infer<typeof searchResultSchema>;
export type SearchResponse = z.infer<typeof searchResponseSchema>;
export type SearchUpdated = z.infer<typeof searchUpdatedSchema>;
export type IpcError = z.infer<typeof ipcErrorSchema>;
export type ResultArgument = z.infer<typeof resultArgumentSchema>;
export type ScriptOutput = z.infer<typeof scriptOutputSchema>;
export type ScriptSettings = z.infer<typeof scriptSettingsSchema>;
export type Quicklink = z.infer<typeof quicklinkSchema>;
export type WebSearchSettings = z.infer<typeof webSearchSettingsSchema>;
export type SearchEngine = (typeof SEARCH_ENGINES)[number];
export type LeftOutReason = (typeof LEFT_OUT_REASONS)[number];

/** Error codes from CONTRACT.md that the UI treats specially. */
export const SHORTCUT_UNAVAILABLE_CODE = "shortcut_unavailable";
/** macOS: a window command needs the Accessibility permission. */
export const ACCESSIBILITY_REQUIRED_CODE = "accessibility_required";
export const WINDOW_COMMAND_FAILED_CODE = "window_command_failed";
/** A window command failed after the panel closed for it; told at the next opening. */
export const WINDOW_MISSED_CODE = "window_missed";
/** A script could not run, or a silent one failed or timed out. */
export const SCRIPT_FAILED_CODE = "script_failed";
/** A silent script failed after the panel closed; told at the next opening. */
export const SCRIPT_MISSED_CODE = "script_missed";
export const SCRIPT_RUNNING_CODE = "script_running";
/** The core refused an argument, e.g. an app the dialog picked that can't be listed. */
export const INVALID_ARGUMENT_CODE = "invalid_argument";

/** Default panel shortcut: Spotlight's on macOS, PowerToys Run's on Windows. */
export function defaultTogglePanel(platform: Platform): string {
  return platform === "macos" ? "CmdOrCtrl+Space" : "Alt+Space";
}

/** Default clipboard history shortcut: ⌘⇧C on macOS, Alt+Shift+V elsewhere. */
export function defaultClipboardHistory(platform: Platform): string {
  return platform === "macos" ? "CmdOrCtrl+Shift+C" : "Alt+Shift+V";
}

export type WindowShortcutAction = (typeof WINDOW_SHORTCUT_ACTIONS)[number];

/**
 * Default window shortcuts, as `DEFAULT_WINDOW_SHORTCUTS` in
 * `src-tauri/src/settings.rs`: ⌃⌥ with the arrows, Return, C and ⌃⌥⌘→ on
 * macOS; Ctrl+Alt+Shift with the arrows, Enter, Home and PageDown elsewhere
 * (Win+arrows are Snap, and Ctrl+Alt alone is AltGr).
 */
export function defaultWindowShortcuts(
  platform: Platform,
): Record<WindowShortcutAction, string> {
  return platform === "macos"
    ? {
        windowLeftHalf: "Ctrl+Alt+Left",
        windowRightHalf: "Ctrl+Alt+Right",
        windowTopHalf: "Ctrl+Alt+Up",
        windowBottomHalf: "Ctrl+Alt+Down",
        windowMaximize: "Ctrl+Alt+Enter",
        windowCenter: "Ctrl+Alt+C",
        windowNextDisplay: "CmdOrCtrl+Ctrl+Alt+Right",
      }
    : {
        windowLeftHalf: "Ctrl+Alt+Shift+Left",
        windowRightHalf: "Ctrl+Alt+Shift+Right",
        windowTopHalf: "Ctrl+Alt+Shift+Up",
        windowBottomHalf: "Ctrl+Alt+Shift+Down",
        windowMaximize: "Ctrl+Alt+Shift+Enter",
        windowCenter: "Ctrl+Alt+Shift+Home",
        windowNextDisplay: "Ctrl+Alt+Shift+PageDown",
      };
}

/** Password managers whose copies are never recorded; the same list as
 * `DEFAULT_EXCLUDED_APPS` in `src-tauri/src/settings.rs`. */
export function defaultExcludedApps(platform: Platform): string[] {
  return platform === "macos"
    ? [
        "com.1password.1password",
        "com.agilebits.onepassword7",
        "com.agilebits.onepassword-osx",
        "com.bitwarden.desktop",
        "com.apple.keychainaccess",
        "com.apple.Passwords",
        "org.keepassx.keepassxc",
        "org.keepassxc.keepassxc",
        "com.dashlane.dashlanephonefinal",
        "com.lastpass.LastPass",
        "com.lastpass.lastpassmacdesktop",
        "in.sinew.Enpass-Desktop",
        "com.hicknhacksoftware.MacPass",
        "me.proton.pass.electron",
        "com.nordsec.nordpass",
        "com.keepersecurity.passwordmanager",
        "com.sibersystems.RoboFormMac",
        "com.markmcguill.strongbox",
        "com.markmcguill.strongbox.pro",
        "com.markmcguill.strongbox.mac",
        "com.markmcguill.strongbox.graphene",
        "com.outercorner.Secrets",
      ]
    : [
        "1Password.exe",
        "Bitwarden.exe",
        "KeePassXC.exe",
        "KeePass.exe",
        "Dashlane.exe",
        "LastPass.exe",
      ];
}

export function defaultSettings(platform: Platform): Settings {
  return {
    version: SETTINGS_VERSION,
    shortcuts: {
      togglePanel: defaultTogglePanel(platform),
      clipboardHistory: defaultClipboardHistory(platform),
      ...defaultWindowShortcuts(platform),
    },
    launchAtLogin: false,
    clipboard: {
      enabled: true,
      maxItems: 500,
      maxDays: 30,
      excludedApps: defaultExcludedApps(platform),
    },
    scripts: { folder: null },
    // No default quicklink: see `Settings::quicklinks` in the core.
    quicklinks: [],
    // Web search items are offered, and sent nowhere until one is run.
    webSearch: { engine: "google", customUrl: "" },
  };
}
