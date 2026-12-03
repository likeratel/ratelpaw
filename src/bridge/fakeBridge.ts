import {
  BridgeError,
  type Bridge,
  type Listener,
  type Unlisten,
} from "./bridge";
import {
  FAKE_ALLOW_BOOKMARK_ACCESS,
  FAKE_APPS,
  FAKE_BOOKMARKS,
  FAKE_BROWSERS,
  FAKE_CLIPBOARD_COMMAND_ID,
  FAKE_FILE_SEARCH_COMMAND_ID,
  FAKE_COMMANDS,
  FAKE_DEFAULT_BROWSER,
  FAKE_FILES,
  FAKE_SCRIPT_FOLDER,
  FAKE_SCRIPTS,
  FAKE_SETTINGS_PANES,
  FAKE_WINDOW_COMMANDS,
  FAKE_WINDOW_KEYWORDS,
  FAKE_WINDOW_SUBTITLES,
  fakeMatchesWordStart,
  fakeClipboardItems,
  fakeInputSources,
  fakeIcon,
  fakeMatches,
  fileName,
  type FakeBookmark,
  type FakeBrowser,
  type FakeCommand,
  type FakeScript,
} from "./fakeData";
import { fakeAddress } from "./fakeAddress";
import { fakeCalculate } from "./fakeCalculator";
import {
  buildQuicklinkUrl,
  ENGINE_TEMPLATES,
  foldKeyword,
  needsQuery,
} from "./quicklink";

/** Control characters (Unicode Cc): a keyword's query may not hold one. */
const CONTROL = /[\u0000-\u001f\u007f-\u009f]/;
/**
 * As the core's `bookmarks::MAX_ROWS`: bookmark rows per answer, kept after
 * ordering by use.
 */
const FAKE_MAX_BOOKMARK_ROWS = 10;
/** As the core's `bookmarks::ALLOW_ACCESS_MIN_CHARS`. */
const FAKE_ALLOW_ACCESS_MIN_CHARS = 2;
/** As the core's `CLIPBOARD_REPEAT_GUARD`. */
const FAKE_CLIPBOARD_REPEAT_GUARD_MS = 500;
import {
  argumentSchema,
  clipboardQuerySchema,
  clipIdSchema,
  defaultSettings,
  MAX_CLIPBOARD_ITEMS,
  MAX_RESULTS,
  MIN_FILE_QUERY_LENGTH,
  resultIdSchema,
  searchRequestSchema,
  settingsSchema,
  ACCESSIBILITY_REQUIRED_CODE,
  SCRIPT_FAILED_CODE,
  SCRIPT_MISSED_CODE,
  SCRIPT_RUNNING_CODE,
  SHORTCUT_ACTIONS,
  SHORTCUT_UNAVAILABLE_CODE,
  WINDOW_COMMAND_FAILED_CODE,
  WINDOW_MISSED_CODE,
  type Bootstrap,
  type ClipboardItem,
  type InputSource,
  type IpcError,
  type Language,
  type Locale,
  type PanelMode,
  type PanelModePayload,
  type Platform,
  type Quicklink,
  type SearchEngine,
  type ScriptOutput,
  type SearchResponse,
  type SearchResult,
  type SearchScope,
  type Translator,
  type SearchUpdated,
  type Settings,
  type ShortcutAction,
  type WebSearchSettings,
} from "./types";

// In-memory stand-in for the core, used in a plain browser and in Playwright.
// It validates input like the core does, offers the same built-in and window
// commands plus sample apps, files and clipboard history, accepts only result and
// clipboard ids it returned, and records what the UI asked for so tests can
// check it.

/** The folder the fake's folder dialog picks unless told otherwise. */
export const FAKE_CHOSEN_FOLDER = "/Users/me/Scripts";

/** Shortcuts the fake core pretends another app already owns. */
export const FAKE_TAKEN_SHORTCUTS: readonly string[] = ["CmdOrCtrl+Q"];

type Channel<T> = Set<Listener<T>>;

export interface FakeSnapshot {
  readonly settings: Settings;
  /** Result ids the UI ran, oldest first. */
  readonly ran: readonly string[];
  /** Result ids the UI asked to show in Finder/Explorer, oldest first. */
  readonly revealed: readonly string[];
  /** How many times the UI (or a mode's shortcut) hid the panel. */
  readonly hidden: number;
  /** Queries the UI searched for, oldest first. */
  readonly queries: readonly string[];
  /** Clipboard ids put back on the clipboard, oldest first. */
  readonly clipsCopied: readonly string[];
  readonly clipsDeleted: readonly string[];
  /** How many times the whole history was cleared. */
  readonly clipboardCleared: number;
  /**
   * How many times the UI asked for the Accessibility permission (the
   * Accessibility notice's "Open System Settings").
   */
  readonly permissionRequests: number;
  /** How many times the core opened the Accessibility notice. */
  readonly permissionNotices: number;
  /** How many times the Accessibility notice closed itself. */
  readonly permissionWindowCloses: number;
  /** How many times the Accessibility notice asked whether it was granted. */
  readonly accessibilityChecks: number;
  /** How many times the panel's "Allow bookmark access" row opened its notice. */
  readonly bookmarkNotices: number;
  /** How many times the bookmark access notice asked whether it was allowed. */
  readonly bookmarkAccessChecks: number;
  /** How many times the bookmark access notice opened Full Disk Access. */
  readonly fullDiskAccessRequests: number;
  /** How many times the bookmark access notice restarted RatelPaw. */
  readonly restarts: number;
  /** Search scopes the UI asked for, oldest first (with `queries`). */
  readonly scopes: readonly SearchScope[];
  /** Clipboard searches, oldest first. */
  readonly clipboardQueries: readonly string[];
  /** How many times the panel came back after a window command failed once hidden. */
  readonly reshown: number;
  /** Window command ids that were applied, oldest first. */
  readonly windowsArranged: readonly string[];
  /** URLs quicklinks opened, oldest first. */
  readonly opened: readonly string[];
  /** Scripts that ran, with their argument, oldest first. */
  readonly scriptRuns: readonly FakeScriptRun[];
  /** Web searches run: the browser (null: the default) and URL, oldest first. */
  readonly webSearches: readonly FakeWebSearch[];
  /** Translation pages opened in the default browser, oldest first. */
  readonly translations: readonly string[];
  /** Calculation results put on the clipboard, oldest first. */
  readonly textsCopied: readonly string[];
  /** Typed addresses opened in the default browser, oldest first. */
  readonly addressesOpened: readonly string[];
  /** Bookmarks opened: the browser (null: the default) and URL, oldest first. */
  readonly bookmarksOpened: readonly FakeWebSearch[];
  /** Settings pane URIs handed to the OS opener, oldest first. */
  readonly settingsPanesOpened: readonly string[];
  /** How many times the settings window showed the script folder. */
  readonly scriptFolderOpens: number;
}

export interface FakeWebSearch {
  /** The browser's id, or null when opened with the unknown default. */
  readonly browser: string | null;
  readonly url: string;
}

export interface FakeScriptRun {
  readonly id: string;
  readonly argument: string | null;
}

/**
 * When the next window command fails: with the panel still open (the
 * window cannot be arranged), after the panel hid (it comes back with the
 * error), or after it hid while the user moved on (it stays hidden).
 */
export type FakeWindowFailure = "beforeHide" | "afterHide" | "focusLost";

export interface FakeBridgeControls {
  /** The panel appeared, in launcher mode unless told otherwise. */
  emitPanelShown(mode?: PanelMode): void;
  /** The core switched the panel in front to `mode`. */
  emitPanelModeRequested(mode: PanelMode): void;
  /**
   * A mode's shortcut was pressed while the panel was in front, as the core
   * answers it: another mode switches, the same mode hides the panel
   * (clipboard history not within 500 ms of entering it).
   */
  pressModeShortcut(mode: PanelMode): void;
  /**
   * Whether Accessibility is granted (macOS): window commands, and what the
   * Accessibility notice's check answers.
   */
  setAccessibilityGranted(granted: boolean): void;
  /**
   * Whether macOS refuses the browsers' bookmark files (Full Disk Access
   * off): no bookmarks, the "Allow bookmark access" row, and what the
   * bookmark access notice's check answers.
   */
  setBookmarkAccessBlocked(blocked: boolean): void;
  /** The next "Open System Settings" of the bookmark notice fails with this error. */
  failNextFullDiskAccessSettings(code: string, message: string): void;
  /** Whether an app was in front before the panel opened. */
  setPreviousApp(present: boolean): void;
  /** The next window command fails at `stage`. */
  failNextWindowCommand(stage: FakeWindowFailure): void;
  /**
   * A window shortcut failed while the panel was closed: the core opens
   * the panel and sends `window-command-failed`. Without the Accessibility
   * permission (`accessibility_required`) it opens the Accessibility notice
   * instead.
   */
  failWindowShortcut(code: string, message: string): void;
  /**
   * A window shortcut failed while the panel was in front: the core sends
   * `window-command-failed` without reopening it. Without the Accessibility
   * permission it hides the panel and opens the notice instead.
   */
  emitWindowCommandFailed(code: string, message: string): void;
  /** The next copy or delete fails with this error. */
  failNextClipAction(code: string, message: string): void;
  /** Makes every later clipboard list answer after `ms` milliseconds. */
  setClipboardListDelay(ms: number): void;
  /** Recording is paused or resumed from the panel (another window). */
  setRecordingFromPanel(enabled: boolean): void;
  /** Makes every later search answer after `ms` milliseconds. */
  setSearchDelay(ms: number): void;
  /**
   * Later searches wait until `releaseSearches` instead of a fixed delay, so
   * a test controls when they answer however slow the machine is.
   */
  holdSearches(): void;
  /** Answers the searches held by `holdSearches`, and later ones at once. */
  releaseSearches(): void;
  /** Makes every later search fail with `message`; null makes them work again. */
  setSearchError(message: string | null): void;
  /**
   * Files arrive `ms` after the first answer, like Spotlight's late
   * results: the answer is incomplete and `search-updated` follows. 0 (the
   * default) answers with files at once.
   */
  setFileDelay(ms: number): void;
  /**
   * Like `setFileDelay`, but the late files arrive only on
   * `releaseLateFiles`, so a test controls when they land.
   */
  holdLateFiles(): void;
  /**
   * Announces the files held by `holdLateFiles`. Later queries stay
   * incomplete at first, and their files follow straight after.
   */
  releaseLateFiles(): void;
  /**
   * When `search-updated` for late files is sent: after the answer (the
   * usual case), before it (the event overtook the answer), or never (the
   * announcement was lost; the answer stays incomplete however often the
   * query is searched).
   */
  setLateTiming(timing: FakeLateTiming): void;
  /** The next `runResult` call fails with this error. */
  failNextRun(code: string, message: string): void;
  /**
   * The default browser the core "found"; null when it could not be
   * determined (a generic default item is offered instead).
   */
  setDefaultBrowser(id: string | null): void;
  /** The web search engine, as if saved in the settings window. */
  setWebSearchEngine(engine: SearchEngine, customUrl?: string): void;
  /** Makes every later script run take `ms` milliseconds. */
  setScriptDelay(ms: number): void;
  /**
   * The panel is closed while the next script runs: its output comes back
   * `deferred`, a silent failure as `script_missed`.
   */
  closePanelDuringNextScript(): void;
  /** What the next folder or app dialog answers: a value, or null (cancelled). */
  setNextChoice(choice: string | null): void;
  /** The next dialog, or opening the script folder, fails with this error. */
  failNextChoice(code: string, message: string): void;
  /** The next "clear clipboard history" fails with this error. */
  failNextClear(code: string, message: string): void;
  /**
   * The language is saved in the settings window (another page): the
   * settings change and `settings-changed` is sent, as the core does.
   */
  setLanguage(language: Language): void;
  /** The translation site is saved in the settings window. */
  setTranslator(translator: Translator): void;
  /** What `listInputSources` answers from now on. */
  setInputSources(sources: readonly InputSource[]): void;
  snapshot(): FakeSnapshot;
}

export type FakeLateTiming = "after" | "before" | "never";

export interface FakeBridge extends Bridge {
  controls: FakeBridgeControls;
}

export interface FakeBridgeOptions {
  /** Shortcuts reported as not registered at launch. */
  readonly unavailable?: readonly ShortcutAction[];
  /** The settings file "could not be read": defaults until saved. */
  readonly settingsUnreadable?: boolean;
  /** Window management apps reported as running. */
  readonly windowManagers?: readonly string[];
  /** Quicklinks the settings start with (the core's default is none). */
  readonly quicklinks?: readonly Quicklink[];
  /** Stored quicklinks "left out at launch" (they could not be used). */
  readonly droppedQuicklinks?: number;
  /** The script folder "is inside Downloads". */
  readonly scriptFolderShared?: boolean;
  /** Script folder entries "refused" by the scan. */
  readonly scriptsLeftOut?: Bootstrap["scriptsLeftOut"];
  /** How many were refused in all; defaults to those listed. */
  readonly scriptsLeftOutTotal?: number;
  /** `Settings.inputSource` as stored (it may name a source that is gone). */
  readonly inputSource?: string | null;
  /** Whether Accessibility starts granted (the default). */
  readonly accessibilityGranted?: boolean;
  /** The browsers' bookmarks; `FAKE_BOOKMARKS` by default. */
  readonly bookmarks?: readonly FakeBookmark[];
  /** Whether macOS refuses the bookmark files at first (not by default). */
  readonly bookmarkAccessBlocked?: boolean;
}

function emit<T>(channel: Channel<T>, payload: T): void {
  channel.forEach((listener) => listener(payload));
}

function listenTo<T>(channel: Channel<T>, listener: Listener<T>): Unlisten {
  channel.add(listener);
  return () => {
    channel.delete(listener);
  };
}

function invalid(message: string): BridgeError {
  return new BridgeError("invalid_argument", message);
}

function unknownResult(): BridgeError {
  return new BridgeError(
    "unknown_result",
    "That result is no longer available.",
  );
}

const PRIMARY_MODIFIERS: ReadonlySet<string> = new Set([
  "cmdorctrl",
  "commandorcontrol",
  "cmd",
  "command",
  "super",
  "meta",
  "ctrl",
  "control",
  "alt",
  "option",
]);

/** Mirrors the core: a global shortcut needs more than Shift. */
function hasPrimaryModifier(accelerator: string): boolean {
  const parts = accelerator.split("+").map((part) => part.toLowerCase());
  return parts.slice(0, -1).some((part) => PRIMARY_MODIFIERS.has(part));
}

function commandMatches(command: FakeCommand, query: string): boolean {
  if (query === "") return true;
  return [command.titles.en, command.titles.ko, ...command.keywords].some(
    (text) => fakeMatches(query, text),
  );
}

/** Window commands are only found by typing, as in the core. */
function windowResults(query: string, locale: Locale): SearchResult[] {
  if (query === "") return [];
  return FAKE_WINDOW_COMMANDS.filter((command) =>
    [
      command.titles.en,
      command.titles.ko,
      ...command.keywords,
      ...FAKE_WINDOW_KEYWORDS,
    ].some((text) => fakeMatches(query, text)),
  ).map((command) => ({
    id: `window:${command.key}`,
    title: command.titles[locale],
    subtitle: FAKE_WINDOW_SUBTITLES[locale],
    kind: "command",
    icon: null,
    revealable: false,
    argument: null,
  }));
}

function commandResults(query: string, locale: Locale): SearchResult[] {
  return FAKE_COMMANDS.filter((command) => commandMatches(command, query)).map(
    (command) => ({
      id: `builtin:${command.key}`,
      title: command.titles[locale],
      subtitle: command.subtitles[locale],
      kind: "command",
      icon: null,
      revealable: false,
      argument: null,
    }),
  );
}

function settingResults(query: string, locale: Locale): SearchResult[] {
  if (query === "") return [];
  return FAKE_SETTINGS_PANES.filter((pane) =>
    [pane.titles.en, pane.titles.ko, ...pane.keywords].some((text) =>
      fakeMatches(query, text),
    ),
  ).map((pane) => ({
    id: `setting:${pane.key}`,
    title: pane.titles[locale],
    subtitle: null,
    kind: "setting",
    icon: null,
    revealable: false,
    argument: null,
  }));
}

/** The keywords before a text to translate, as in the core. */
const FAKE_TRANSLATE_KEYWORDS = ["tr", "번역", "ㅅㄱ"];

/** The text after a translation keyword, as the core reads it. */
export function fakeTextToTranslate(raw: string): string | null {
  const match = /^(\S+)\s+([\s\S]*)$/.exec(raw.trim());
  if (match === null) return null;
  const text = match[2].trim();
  if (text === "" || CONTROL.test(text)) return null;
  return FAKE_TRANSLATE_KEYWORDS.includes(match[1].toLowerCase()) ? text : null;
}

const HANGUL = /[\u1100-\u11ff\u3130-\u318f\uac00-\ud7a3]/;

/** The site's URL for `text`, as the core builds it. */
export function fakeTranslateUrl(translator: Translator, text: string): string {
  const korean = HANGUL.test(text);
  const target = korean ? "en" : "ko";
  const encoded = encodeURIComponent(text);
  switch (translator) {
    case "google":
      return `https://translate.google.com/?sl=auto&tl=${target}&text=${encoded}&op=translate`;
    case "papago":
      return `https://papago.naver.com/?sk=auto&tk=${target}&st=${encoded}`;
    case "deepl":
      return `https://www.deepl.com/translator#${korean ? "ko" : "en"}/${target}/${encoded}`;
  }
}

const TRANSLATOR_NAMES: Readonly<Record<Translator, Record<Locale, string>>> = {
  google: { en: "Google Translate", ko: "Google 번역" },
  papago: { en: "Papago", ko: "Papago" },
  deepl: { en: "DeepL", ko: "DeepL" },
};

const LANGUAGE_NAMES = {
  detect: { en: "Detect language", ko: "언어 감지" },
  en: { en: "English", ko: "영어" },
  ko: { en: "Korean", ko: "한국어" },
} as const;

/** "Google 번역 · 한국어 → 영어", as the core words it. */
export function fakeTranslateSubtitle(
  translator: Translator,
  text: string,
  locale: Locale,
): string {
  const korean = HANGUL.test(text);
  const source = korean ? "ko" : translator === "deepl" ? "en" : "detect";
  const target = korean ? "en" : "ko";
  return `${TRANSLATOR_NAMES[translator][locale]} · ${LANGUAGE_NAMES[source][locale]} → ${LANGUAGE_NAMES[target][locale]}`;
}

/**
 * The names and keywords each command, window command and script is found
 * by, to tell a row named exactly what was typed (it leads with the apps).
 */
const FAKE_NAMES: ReadonlyMap<string, readonly string[]> = new Map([
  ...FAKE_COMMANDS.map(
    (command) =>
      [
        `builtin:${command.key}`,
        [command.titles.en, command.titles.ko, ...command.keywords],
      ] as const,
  ),
  ...FAKE_SETTINGS_PANES.map(
    (pane) =>
      [
        `setting:${pane.key}`,
        [pane.titles.en, pane.titles.ko, ...pane.keywords],
      ] as const,
  ),
  ...FAKE_WINDOW_COMMANDS.map(
    (command) =>
      [
        `window:${command.key}`,
        [command.titles.en, command.titles.ko, ...command.keywords],
      ] as const,
  ),
  ...FAKE_SCRIPTS.map(
    (script) =>
      [
        `script:${script.file}`,
        [script.title, script.file, ...script.keywords],
      ] as const,
  ),
]);

/** Whether a row's title, or a name or keyword it is found by, is `query`. */
function namedExactly(result: SearchResult, query: string): boolean {
  const names = [result.title, ...(FAKE_NAMES.get(result.id) ?? [])];
  return names.some((name) => name.toLowerCase() === query);
}

/**
 * Whether a row matches the start of its title, or of a word in it or in a
 * name or keyword it is found by (a quicklink's keyword too): roughly the
 * core's word prefix or better.
 */
function matchesWordStart(
  result: SearchResult,
  query: string,
  links: readonly Quicklink[],
): boolean {
  const link = links.find(
    (candidate) => `quicklink:${candidate.id}` === result.id,
  );
  const names = [
    result.title,
    ...(FAKE_NAMES.get(result.id) ?? []),
    ...(link?.keyword === undefined ? [] : [link.keyword]),
  ];
  return names.some((name) => fakeMatchesWordStart(query, name));
}

/**
 * Whether an app matches well enough to lead: the start of its name or of
 * a word in it, like the core's `WORD_PREFIX` (`saf` → Safari, not `fari`).
 */
function appLeads(result: SearchResult, query: string): boolean {
  const app = FAKE_APPS.find(
    (candidate) => `app:${candidate.path}` === result.id,
  );
  return [result.title, ...(app?.aliases ?? [])].some((name) =>
    fakeMatchesWordStart(query, name),
  );
}

/** Apps need a query, as in the core: an empty one lists commands only. */
function appResults(query: string): SearchResult[] {
  if (query === "") return [];
  return FAKE_APPS.filter((app) =>
    [app.title, ...app.aliases].some((name) => fakeMatches(query, name)),
  ).map((app) => ({
    id: `app:${app.path}`,
    title: app.title,
    subtitle: null,
    kind: "app",
    icon: fakeIcon(app),
    revealable: true,
    argument: null,
  }));
}

const FAKE_SCRIPT_SUBTITLES: Readonly<Record<Locale, string>> = {
  en: "Script",
  ko: "스크립트",
};

const FAKE_QUERY_PLACEHOLDERS: Readonly<Record<Locale, string>> = {
  en: "Query",
  ko: "검색어",
};

/** Scripts are only found by typing, as in the core. */
function scriptResults(query: string, locale: Locale): SearchResult[] {
  if (query === "") return [];
  return FAKE_SCRIPTS.filter((script) =>
    [script.title, script.file, ...script.keywords].some((text) =>
      fakeMatches(query, text),
    ),
  ).map((script) => ({
    id: `script:${script.file}`,
    title: script.title,
    subtitle: script.description ?? FAKE_SCRIPT_SUBTITLES[locale],
    kind: "script",
    icon: null,
    revealable: true,
    argument:
      script.argument === null
        ? null
        : { placeholder: script.argument, required: false, value: null },
  }));
}

function quicklinkResult(
  link: Quicklink,
  locale: Locale,
  value: string | null,
): SearchResult {
  return {
    id: `quicklink:${link.id}`,
    title: link.name,
    subtitle: link.url,
    kind: "quicklink",
    icon: null,
    revealable: false,
    argument: needsQuery(link.url)
      ? { placeholder: FAKE_QUERY_PLACEHOLDERS[locale], required: true, value }
      : null,
  };
}

/**
 * Quicklinks found by name or keyword, and `<keyword> <query>` as the
 * keyword's link with the query filled in (first, as the core ranks it).
 */
function quicklinkResults(
  links: readonly Quicklink[],
  raw: string,
  locale: Locale,
): { readonly prefixed: SearchResult[]; readonly others: SearchResult[] } {
  const query = raw.toLowerCase();
  if (query === "") return { prefixed: [], others: [] };
  const split = /^(\S+)\s+(\S.*)$/su.exec(raw);
  const chosen =
    split === null
      ? undefined
      : links.find(
          (link) =>
            needsQuery(link.url) &&
            link.keyword !== undefined &&
            foldKeyword(link.keyword) === foldKeyword(split[1]) &&
            !CONTROL.test(split[2]),
        );
  const prefixed =
    chosen && split ? [quicklinkResult(chosen, locale, split[2])] : [];
  const others = links
    .filter(
      (link) =>
        link !== chosen &&
        [link.name, link.keyword ?? ""].some(
          (text) => text !== "" && fakeMatches(query, text),
        ),
    )
    .map((link) => quicklinkResult(link, locale, null));
  return { prefixed, others };
}

/** A stable 64-bit FNV-1a hash in hex, as opaque as the core's keys. */
function fakeHash(text: string): string {
  let hash = 0xcbf29ce484222325n;
  for (const byte of new TextEncoder().encode(text)) {
    hash ^= BigInt(byte);
    hash = (hash * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return hash.toString(16).padStart(16, "0");
}

const FAKE_ENGINE_LABELS = {
  google: "Google",
  naver: "Naver",
  duckDuckGo: "DuckDuckGo",
  bing: "Bing",
} as const;

/** The engine's template and the name shown under an item, or null if off. */
function engineOf(
  web: WebSearchSettings,
): { readonly template: string; readonly label: string } | null {
  if (web.engine === "off") return null;
  if (web.engine === "custom") {
    try {
      const host = new URL(web.customUrl.split("{query}").join("q")).hostname;
      return { template: web.customUrl, label: host };
    } catch {
      return null;
    }
  }
  return {
    template: ENGINE_TEMPLATES[web.engine],
    label: FAKE_ENGINE_LABELS[web.engine],
  };
}

function webTitle(
  locale: Locale,
  query: string,
  browser: FakeBrowser | null,
): string {
  if (locale === "ko")
    return `“${query}” 검색 · ${browser?.app.title ?? "기본 브라우저"}`;
  return `Search “${query}” · ${browser?.app.title ?? "Default browser"}`;
}

function fileResults(query: string): SearchResult[] {
  if (Array.from(query).length < MIN_FILE_QUERY_LENGTH) return [];
  return FAKE_FILES.filter((file) =>
    fakeMatches(query, fileName(file.path)),
  ).map((file) => ({
    id: `file:${file.path}`,
    title: fileName(file.path),
    subtitle: file.folder,
    kind: file.isFolder ? "folder" : "file",
    icon: null,
    revealable: true,
    argument: null,
  }));
}

export function createFakeBridge(
  platform: Platform = "macos",
  options: FakeBridgeOptions = {},
): FakeBridge {
  let settings: Settings = {
    ...defaultSettings(platform),
    quicklinks: [...(options.quicklinks ?? [])],
    inputSource: options.inputSource ?? null,
  };
  let inputSources: InputSource[] = fakeInputSources(platform);
  let unavailable: ShortcutAction[] = [...(options.unavailable ?? [])];
  let ran: string[] = [];
  const bookmarks = options.bookmarks ?? FAKE_BOOKMARKS;
  let revealed: string[] = [];
  let queries: string[] = [];
  let scopes: SearchScope[] = [];
  let hidden = 0;
  /** The mode the core thinks the panel shows, and since when. */
  let panelMode: PanelMode = "launcher";
  let modeSince = 0;
  const enterMode = (mode: PanelMode) => {
    panelMode = mode;
    modeSince = performance.now();
  };
  /** As the core's `request_mode`: switches, never hides. */
  const requestMode = (mode: PanelMode) => {
    if (panelMode === mode) return;
    enterMode(mode);
    emit(modeChannel, { mode });
  };
  let nextRunError: BridgeError | null = null;
  let searchDelayMs = 0;
  let searchError: string | null = null;
  let fileDelayMs = 0;
  /** Off, holding late files until released, or released (late, no wait). */
  let fileGate: "off" | "held" | "open" = "off";
  let heldAnnouncements: (() => void)[] = [];
  let searchGate: { promise: Promise<void>; release: () => void } | null = null;
  let lateTiming: FakeLateTiming = "after";
  /** The largest request sequence seen, as the core tracks it. */
  let newestSequence = 0;
  /** The query whose late files are in, as the core's late-answer cache. */
  let filesReadyFor: string | null = null;
  /** Ids returned by searches; only these may be run, as in the core. */
  const issued = new Map<string, SearchResult>();
  /** What each web search item opens, bound when it was shown. */
  const webTargets = new Map<string, FakeWebSearch>();
  let webSearches: FakeWebSearch[] = [];
  /** What each translation row opens, bound when it was shown. */
  const translateTargets = new Map<string, string>();
  let translations: string[] = [];
  let textsCopied: string[] = [];
  /** What each address row opens, bound when it was shown. */
  const addressTargets = new Map<string, string>();
  let addressesOpened: string[] = [];
  /** What each bookmark row opens, bound when it was shown. */
  const bookmarkTargets = new Map<string, FakeWebSearch>();
  let bookmarksOpened: FakeWebSearch[] = [];
  let settingsPanesOpened: string[] = [];
  let defaultBrowser: string | null = FAKE_DEFAULT_BROWSER;
  /** When each browser was last used through web search (a counter). */
  const browserUses = new Map<string, number>();
  let browserClock = 0;
  let clips: ClipboardItem[] = fakeClipboardItems(Date.now());
  /** Clipboard ids returned by lists; only these are accepted. */
  const issuedClips = new Set<string>();
  let accessibilityGranted = options.accessibilityGranted ?? true;
  let previousApp = true;
  let clipsCopied: string[] = [];
  let clipsDeleted: string[] = [];
  let clipboardCleared = 0;
  let permissionRequests = 0;
  let permissionNotices = 0;
  let permissionWindowCloses = 0;
  let accessibilityChecks = 0;
  let bookmarkAccessBlocked = options.bookmarkAccessBlocked ?? false;
  let bookmarkNotices = 0;
  let bookmarkAccessChecks = 0;
  let fullDiskAccessRequests = 0;
  let restarts = 0;
  let nextFullDiskAccessError: BridgeError | null = null;
  let clipboardQueries: string[] = [];
  let nextClipError: BridgeError | null = null;
  let clipboardListDelayMs = 0;
  let settingsUnreadable = options.settingsUnreadable ?? false;
  let droppedQuicklinks = options.droppedQuicklinks ?? 0;
  let reshown = 0;
  let windowsArranged: string[] = [];
  let nextWindowFailure: FakeWindowFailure | null = null;
  let opened: string[] = [];
  let scriptRuns: FakeScriptRun[] = [];
  let scriptDelayMs = 0;
  let closePanelDuringScript = false;
  /** What the next dialog answers; undefined uses the defaults below. */
  let nextChoice: string | null | undefined;
  let nextChoiceError: BridgeError | null = null;
  let nextClearError: BridgeError | null = null;
  let scriptFolderOpens = 0;
  /** Scripts running now, as the core refuses to start one twice. */
  const runningScripts = new Set<string>();
  const settingsChannel: Channel<Settings> = new Set();
  const panelChannel: Channel<PanelModePayload> = new Set();
  const modeChannel: Channel<PanelModePayload> = new Set();
  const updatedChannel: Channel<SearchUpdated> = new Set();
  const windowFailedChannel: Channel<IpcError> = new Set();

  const controls: FakeBridgeControls = {
    emitPanelShown: (mode = "launcher") => {
      newestSequence = 0;
      enterMode(mode);
      emit(panelChannel, { mode });
    },
    emitPanelModeRequested: (mode) => {
      enterMode(mode);
      emit(modeChannel, { mode });
    },
    pressModeShortcut: (mode) => {
      if (panelMode !== mode) {
        enterMode(mode);
        emit(modeChannel, { mode });
        return;
      }
      const repeated =
        mode === "clipboard" &&
        performance.now() - modeSince < FAKE_CLIPBOARD_REPEAT_GUARD_MS;
      if (!repeated) hidden += 1;
    },
    setAccessibilityGranted: (granted) => {
      accessibilityGranted = granted;
    },
    setBookmarkAccessBlocked: (blocked) => {
      bookmarkAccessBlocked = blocked;
    },
    failNextFullDiskAccessSettings: (code, message) => {
      nextFullDiskAccessError = new BridgeError(code, message);
    },
    setPreviousApp: (present) => {
      previousApp = present;
    },
    failNextWindowCommand: (stage) => {
      nextWindowFailure = stage;
    },
    failWindowShortcut: (code, message) => {
      if (code === ACCESSIBILITY_REQUIRED_CODE) {
        permissionNotices += 1;
        return;
      }
      newestSequence = 0;
      emit(panelChannel, { mode: "launcher" });
      emit(windowFailedChannel, { code, message });
    },
    emitWindowCommandFailed: (code, message) => {
      if (code === ACCESSIBILITY_REQUIRED_CODE) {
        openPermissionNotice();
        return;
      }
      emit(windowFailedChannel, { code, message });
    },
    failNextClipAction: (code, message) => {
      nextClipError = new BridgeError(code, message);
    },
    setClipboardListDelay: (ms) => {
      clipboardListDelayMs = ms;
    },
    setRecordingFromPanel: (enabled) => {
      saveRecording(enabled);
    },
    setSearchDelay: (ms) => {
      searchDelayMs = ms;
    },
    setSearchError: (message) => {
      searchError = message;
    },
    setFileDelay: (ms) => {
      fileDelayMs = ms;
      filesReadyFor = null;
      // Replaces a hold: files held until now are dropped.
      fileGate = "off";
      heldAnnouncements = [];
    },
    holdLateFiles: () => {
      fileGate = "held";
      filesReadyFor = null;
    },
    releaseLateFiles: () => {
      fileGate = "open";
      const held = heldAnnouncements;
      heldAnnouncements = [];
      held.forEach((announce) => announce());
    },
    holdSearches: () => {
      if (searchGate !== null) return;
      let release = () => {};
      const promise = new Promise<void>((resolve) => {
        release = resolve;
      });
      searchGate = { promise, release };
    },
    releaseSearches: () => {
      const gate = searchGate;
      searchGate = null;
      gate?.release();
    },
    setLateTiming: (timing) => {
      lateTiming = timing;
    },
    failNextRun: (code, message) => {
      nextRunError = new BridgeError(code, message);
    },
    setDefaultBrowser: (id) => {
      defaultBrowser = id;
    },
    setWebSearchEngine: (engine, customUrl = "") => {
      settings = { ...settings, webSearch: { engine, customUrl } };
      emit(settingsChannel, settings);
    },
    setScriptDelay: (ms) => {
      scriptDelayMs = ms;
    },
    closePanelDuringNextScript: () => {
      closePanelDuringScript = true;
    },
    setNextChoice: (choice) => {
      nextChoice = choice;
    },
    failNextChoice: (code, message) => {
      nextChoiceError = new BridgeError(code, message);
    },
    failNextClear: (code, message) => {
      nextClearError = new BridgeError(code, message);
    },
    setLanguage: (language) => {
      settings = { ...settings, language };
      emit(settingsChannel, settings);
    },
    setTranslator: (translator) => {
      settings = { ...settings, translator };
      emit(settingsChannel, settings);
    },
    setInputSources: (sources) => {
      inputSources = [...sources];
    },
    snapshot: () => ({
      settings,
      ran,
      revealed,
      hidden,
      queries,
      scopes,
      clipsCopied,
      clipsDeleted,
      clipboardCleared,
      permissionRequests,
      permissionNotices,
      permissionWindowCloses,
      accessibilityChecks,
      bookmarkNotices,
      bookmarkAccessChecks,
      fullDiskAccessRequests,
      restarts,
      clipboardQueries,
      reshown,
      windowsArranged,
      opened,
      scriptRuns,
      webSearches,
      translations,
      textsCopied,
      addressesOpened,
      bookmarksOpened,
      settingsPanesOpened,
      scriptFolderOpens,
    }),
  };

  function throwChoiceError(): void {
    if (nextChoiceError === null) return;
    const error = nextChoiceError;
    nextChoiceError = null;
    throw error;
  }

  /** The dialog's answer: the one set by `setNextChoice`, else `fallback`. */
  function choose(fallback: string): string | null {
    throwChoiceError();
    const choice = nextChoice === undefined ? fallback : nextChoice;
    nextChoice = undefined;
    return choice;
  }

  function filesAreLate(raw: string): boolean {
    const files = fileResults(raw.trim().toLowerCase());
    return filesComeLate() && files.length > 0 && filesReadyFor !== raw;
  }

  function filesComeLate(): boolean {
    return fileDelayMs > 0 || fileGate !== "off";
  }

  /** Sends `search-updated` for late files, as the core would. */
  function announceLater(raw: string, sequence: number): void {
    if (lateTiming === "never") return;
    const announce = () => {
      // Like the core: not announced once a newer search was seen.
      if (newestSequence > sequence) return;
      filesReadyFor = raw;
      emit(updatedChannel, { query: raw });
    };
    if (fileGate === "held")
      heldAnnouncements = [...heldAnnouncements, announce];
    else setTimeout(announce, fileDelayMs);
  }

  /**
   * The web search items for a typed query, as the core offers them: the
   * default browser (or a generic default), then the others by last use,
   * then by name. Each id is bound to the URL built now.
   */
  function webResults(raw: string, locale: Locale): SearchResult[] {
    const query = raw.trim().normalize("NFC");
    if (query === "") return [];
    const engine = engineOf(settings.webSearch);
    if (engine === null) return [];
    const url = buildQuicklinkUrl(engine.template, query);
    if (url === null) return [];
    const first = FAKE_BROWSERS.find(
      (browser) => browser.id === defaultBrowser,
    );
    const others = FAKE_BROWSERS.filter((browser) => browser !== first).sort(
      (left, right) =>
        (browserUses.get(right.id) ?? 0) - (browserUses.get(left.id) ?? 0) ||
        left.app.title
          .toLowerCase()
          .localeCompare(right.app.title.toLowerCase()),
    );
    const choices: (FakeBrowser | null)[] = [first ?? null, ...others];
    return choices.map((browser) => {
      const id = `web:${fakeHash(`${url}\u0000${browser?.id ?? ""}`)}`;
      webTargets.set(id, { browser: browser?.id ?? null, url });
      return {
        id,
        title: webTitle(locale, query, browser),
        subtitle: engine.label,
        kind: "web",
        icon: browser === null ? null : fakeIcon(browser.app),
        revealable: false,
        argument: null,
      };
    });
  }

  /**
   * File mode: the files only (none while they are late), as the core's
   * file scope answers.
   */
  function respondWithFiles(raw: string, late: boolean): SearchResponse {
    const results = late
      ? []
      : fileResults(raw.trim().toLowerCase()).slice(0, MAX_RESULTS);
    results.forEach((result) => issued.set(result.id, result));
    return { results, complete: !late };
  }

  /** The launcher: everything but files, so never late. */
  function respond(raw: string, locale: Locale): SearchResponse {
    const query = raw.trim().toLowerCase();
    const links = quicklinkResults(settings.quicklinks, raw.trim(), locale);
    const apps = appResults(query);
    const translation = translateResults(raw, locale);
    const calculation = calculatorResults(raw);
    // Never both: an address is no arithmetic. Like the core, the address
    // comes right after rows named exactly what was typed (an app `zoom.us`)
    // and before everything else.
    const address = addressResults(raw, locale);
    const bookmarkRows = bookmarkAccessBlocked
      ? allowAccessResults(query, locale)
      : bookmarkResults(query);
    const matched = [
      ...settingResults(query, locale),
      ...scriptResults(query, locale),
      ...links.others,
      ...windowResults(query, locale),
      ...commandResults(query, locale),
    ];
    const isExact = (result: SearchResult) => namedExactly(result, query);
    const strongApps = apps.filter((result) => appLeads(result, query));
    const weakApps = apps.filter((result) => !strongApps.includes(result));
    // Like the core: rows named exactly what was typed come first, then a
    // link filled in by its keyword. When an app matches the start of its
    // name or of a word, those rows and the apps lead together, before
    // everything else. An app matching only inside a word (`creen` in
    // Screenshot) does not lead, but comes first among the rows that match
    // as well: after the rows matching the start of a word, before the
    // other rows matching inside one. Bookmarks rank a level below the
    // other rows and never lead; the fake puts them after all of them.
    const exact = [...apps, ...matched].filter(isExact);
    const notExact = (result: SearchResult) => !isExact(result);
    const others = matched.filter(notExact);
    const startingWords = others.filter((result) =>
      matchesWordStart(result, query, settings.quicklinks),
    );
    const following = [
      ...startingWords,
      ...weakApps.filter(notExact),
      ...others.filter((result) => !startingWords.includes(result)),
      ...bookmarkRows,
    ];
    const ordered =
      strongApps.length > 0
        ? {
            leading: [
              ...calculation,
              ...exact,
              ...address,
              ...links.prefixed,
              ...translation,
              ...strongApps.filter(notExact),
            ],
            following,
          }
        : {
            leading: [],
            following: [
              ...calculation,
              ...exact,
              ...address,
              ...links.prefixed,
              ...translation,
              ...following,
            ],
          };
    // Like the core: the web search items follow every other row.
    const web = webResults(raw, locale);
    const results = [
      ...[...ordered.leading, ...ordered.following].slice(
        0,
        MAX_RESULTS - web.length,
      ),
      ...web,
    ];
    results.forEach((result) => issued.set(result.id, result));
    return { results, complete: true };
  }

  /** The translation row for `raw`, bound to its URL like the core's. */
  /** Whether a user's quicklink with {query} answers to the keyword. */
  function quicklinkClaims(keyword: string): boolean {
    return settings.quicklinks.some(
      (link) =>
        needsQuery(link.url) &&
        link.keyword !== undefined &&
        foldKeyword(link.keyword) === foldKeyword(keyword),
    );
  }

  function translateResults(raw: string, locale: Locale): SearchResult[] {
    const text = fakeTextToTranslate(raw.normalize("NFC"));
    if (text === null) return [];
    // A user's quicklink keeps the keyword as typed (not `ㅅㄱ` for `tr`).
    const typed = raw.normalize("NFC").trim().split(/\s/u)[0];
    if (quicklinkClaims(typed)) return [];
    const url = fakeTranslateUrl(settings.translator, text);
    const id = `translate:${fakeHash(url)}`;
    translateTargets.set(id, url);
    return [
      {
        id,
        title: locale === "ko" ? `번역: ${text}` : `Translate: ${text}`,
        subtitle: fakeTranslateSubtitle(settings.translator, text, locale),
        kind: "translate",
        icon: null,
        revealable: false,
        argument: null,
      },
    ];
  }

  /**
   * Bookmarks matching by title, then folder path, then URL (without
   * `https://` and `www.`), bound to their browser and URL like the core's.
   */
  function bookmarkResults(query: string): SearchResult[] {
    if (query === "") return [];
    const strength = (bookmark: FakeBookmark) => {
      const url = bookmark.url
        .replace(/^https?:\/\//u, "")
        .replace(/^www\./u, "");
      if (fakeMatches(query, bookmark.title)) return 3;
      if (fakeMatches(query, bookmark.folder)) return 2;
      return fakeMatches(query, url) ? 1 : 0;
    };
    const idOf = (bookmark: FakeBookmark) =>
      `bookmark:${fakeHash(`${bookmark.browser}\u0000${bookmark.url}`)}`;
    const runs = (id: string) => ran.filter((other) => other === id).length;
    // Like the core: equal matches ordered by use, then cut to the rows an
    // answer keeps, so a bookmark run often makes it in.
    return bookmarks
      .map((bookmark) => {
        const id = idOf(bookmark);
        return { bookmark, id, strength: strength(bookmark), runs: runs(id) };
      })
      .filter(({ strength }) => strength > 0)
      .sort(
        (left, right) =>
          right.strength - left.strength || right.runs - left.runs,
      )
      .slice(0, FAKE_MAX_BOOKMARK_ROWS)
      .map(({ bookmark, id }) => {
        bookmarkTargets.set(id, {
          browser: bookmark.browser,
          url: bookmark.url,
        });
        const browser = FAKE_BROWSERS.find(
          (candidate) => candidate.id === bookmark.browser,
        );
        return {
          id,
          title: bookmark.title,
          subtitle: `${bookmark.folder} · ${bookmark.url}`,
          kind: "bookmark",
          icon: browser === undefined ? null : fakeIcon(browser.app),
          revealable: false,
          argument: null,
        } satisfies SearchResult;
      });
  }

  /**
   * While the bookmark files are refused: the "Allow bookmark access" row
   * when a query of at least two characters matches the start of a word of
   * its title (either language) or a keyword, like the core's.
   */
  function allowAccessResults(query: string, locale: Locale): SearchResult[] {
    if (Array.from(query).length < FAKE_ALLOW_ACCESS_MIN_CHARS) return [];
    const row = FAKE_ALLOW_BOOKMARK_ACCESS;
    const names = [row.titles.en, row.titles.ko, ...row.keywords];
    if (!names.some((name) => fakeMatchesWordStart(query, name))) return [];
    return [
      {
        id: row.id,
        title: row.titles[locale],
        subtitle: row.subtitles[locale],
        kind: "bookmark",
        icon: null,
        revealable: false,
        argument: null,
      },
    ];
  }

  /** The address row for `raw`, bound to its URL like the core's. */
  function addressResults(raw: string, locale: Locale): SearchResult[] {
    const typed = raw.normalize("NFC").trim();
    const address = fakeAddress(typed);
    if (address === null) return [];
    const id = `url:${fakeHash(address.url)}`;
    addressTargets.set(id, address.url);
    return [
      {
        id,
        title: locale === "ko" ? `${typed} 열기` : `Open ${typed}`,
        subtitle: address.shown,
        kind: "url",
        icon: null,
        revealable: false,
        argument: null,
      },
    ];
  }

  /** The calculator row for `raw`: first, keyed by the plain result. */
  function calculatorResults(raw: string): SearchResult[] {
    const calculation = fakeCalculate(raw.normalize("NFC"));
    if (calculation === null) return [];
    return [
      {
        id: `calc:${calculation.result}`,
        title: calculation.title,
        subtitle: raw.normalize("NFC").trim(),
        kind: "calculator",
        icon: null,
        revealable: false,
        argument: null,
      },
    ];
  }

  /** What the core does without Accessibility: the panel hides for the notice. */
  function openPermissionNotice(): void {
    permissionNotices += 1;
    hidden += 1;
  }

  function issuedResult(id: string): SearchResult {
    const parsed = resultIdSchema.safeParse(id);
    if (!parsed.success) throw invalid("Invalid result id");
    const result = issued.get(parsed.data);
    if (!result) throw unknownResult();
    return result;
  }

  function issuedClip(id: string): ClipboardItem {
    if (nextClipError) {
      const error = nextClipError;
      nextClipError = null;
      throw error;
    }
    const parsed = clipIdSchema.safeParse(id);
    if (!parsed.success)
      throw invalid("A clipboard id must be a positive number.");
    const clip = clips.find((item) => item.id === parsed.data);
    if (!issuedClips.has(parsed.data) || !clip)
      throw new BridgeError(
        "unknown_result",
        "That clipboard item is no longer available.",
      );
    return clip;
  }

  /** Puts a clip back on the clipboard: it moves to the top. */
  function putBack(clip: ClipboardItem): void {
    clipsCopied = [...clipsCopied, clip.id];
    clips = [
      { ...clip, copiedAt: Date.now() },
      ...clips.filter((item) => item.id !== clip.id),
    ];
  }

  /** A window command, as `window::run_from_panel` runs it. */
  function arrangeWindow(id: string): void {
    if (!accessibilityGranted) {
      openPermissionNotice();
      throw new BridgeError(
        ACCESSIBILITY_REQUIRED_CODE,
        "RatelPaw needs the Accessibility permission to move windows.",
      );
    }
    if (!previousApp)
      throw new BridgeError(
        WINDOW_COMMAND_FAILED_CODE,
        "There is no window to arrange.",
      );
    const failure = nextWindowFailure;
    nextWindowFailure = null;
    if (failure === "beforeHide")
      throw new BridgeError(
        WINDOW_COMMAND_FAILED_CODE,
        "A full-screen window can't be arranged.",
      );
    hidden += 1;
    if (failure === "afterHide") {
      reshown += 1;
      throw new BridgeError(
        WINDOW_COMMAND_FAILED_CODE,
        "The window couldn't be moved.",
      );
    }
    if (failure === "focusLost")
      throw new BridgeError(
        WINDOW_MISSED_CODE,
        "The window couldn't be moved.",
      );
    ran = [...ran, id];
    windowsArranged = [...windowsArranged, id];
  }

  /** A quicklink with its query, as `Action::bind` and `open_url` do it. */
  function openQuicklink(result: SearchResult, argument: string | null): void {
    const link = settings.quicklinks.find(
      (candidate) => `quicklink:${candidate.id}` === result.id,
    );
    if (!link) throw unknownResult();
    const needs = needsQuery(link.url);
    if (needs && (argument === null || argument.trim() === ""))
      throw invalid("This quicklink needs a query.");
    if (!needs && argument !== null)
      throw invalid("This quicklink takes no query.");
    const url = buildQuicklinkUrl(link.url, needs ? argument : null);
    if (url === null)
      throw new BridgeError("open_failed", "The link could not be opened.");
    opened = [...opened, url];
    ran = [...ran, result.id];
    hidden += 1;
  }

  /** A script run, as `scripts::run_from_panel` reports it. */
  async function runScript(
    script: FakeScript,
    id: string,
    argument: string | null,
  ): Promise<ScriptOutput | null> {
    if (argument !== null && script.argument === null)
      throw invalid("This result takes no argument.");
    if (runningScripts.has(script.file))
      throw new BridgeError(
        SCRIPT_RUNNING_CODE,
        `“${script.title}” is still running.`,
      );
    const behavior = script.behavior;
    if (behavior.kind === "notExecutable")
      throw new BridgeError(
        SCRIPT_FAILED_CODE,
        `“${script.title}” isn't executable. Make it executable with chmod +x.`,
      );
    runningScripts.add(script.file);
    try {
      if (scriptDelayMs > 0)
        await new Promise((resolve) => setTimeout(resolve, scriptDelayMs));
    } finally {
      runningScripts.delete(script.file);
    }
    const panelClosed = closePanelDuringScript;
    closePanelDuringScript = false;
    scriptRuns = [...scriptRuns, { id, argument }];
    ran = [...ran, id];
    const timedOut = behavior.kind === "timeout";
    const exitCode =
      behavior.kind === "fail" ? behavior.exitCode : timedOut ? null : 0;
    const output =
      behavior.kind === "succeed" ? behavior.output(argument) : behavior.output;
    if (script.mode === "output")
      return {
        title: script.title,
        exitCode,
        timedOut,
        timeoutSeconds: script.timeoutSeconds,
        output,
        truncated: false,
        deferred: panelClosed,
      };
    if (exitCode === 0) {
      if (!panelClosed) hidden += 1;
      return null;
    }
    const message = timedOut
      ? `“${script.title}” was stopped after ${script.timeoutSeconds} seconds.`
      : `“${script.title}” failed with exit code ${exitCode}.`;
    throw new BridgeError(
      panelClosed ? SCRIPT_MISSED_CODE : SCRIPT_FAILED_CODE,
      message,
    );
  }

  function saveRecording(enabled: boolean): Settings {
    settings = { ...settings, clipboard: { ...settings.clipboard, enabled } };
    emit(settingsChannel, settings);
    return settings;
  }

  return {
    controls,
    getBootstrap: async () => ({
      settings,
      platform,
      unavailableShortcuts: unavailable,
      settingsUnreadable,
      windowManagers: [...(options.windowManagers ?? [])],
      scriptFolder: settings.scripts.folder ?? FAKE_SCRIPT_FOLDER,
      defaultScriptFolder: FAKE_SCRIPT_FOLDER,
      scriptFolderShared: options.scriptFolderShared ?? false,
      scriptsLeftOut: [...(options.scriptsLeftOut ?? [])],
      scriptsLeftOutTotal:
        options.scriptsLeftOutTotal ?? options.scriptsLeftOut?.length ?? 0,
      droppedQuicklinks,
    }),
    search: async (request) => {
      const parsed = searchRequestSchema.safeParse(request);
      if (!parsed.success) throw invalid("Invalid search");
      const { query, locale, sequence, scope } = parsed.data;
      queries = [...queries, query];
      scopes = [...scopes, scope];
      newestSequence = Math.max(newestSequence, sequence);
      // Only file mode asks for files, so only its answers come late.
      const late = scope === "files" && filesAreLate(query);
      if (late && lateTiming === "before") {
        // The files are in and announced before this answer is delivered.
        filesReadyFor = query;
        emit(updatedChannel, { query });
        await new Promise((resolve) => setTimeout(resolve, 0));
      } else if (late) announceLater(query, sequence);
      if (searchGate !== null) await searchGate.promise;
      if (searchDelayMs > 0)
        await new Promise((resolve) => setTimeout(resolve, searchDelayMs));
      if (searchError !== null) throw new BridgeError("unknown", searchError);
      return scope === "files"
        ? respondWithFiles(query, late)
        : respond(query, locale);
    },
    runResult: async (id, rawArgument = null) => {
      const result = issuedResult(id);
      const parsedArgument = argumentSchema.safeParse(rawArgument);
      if (!parsedArgument.success) throw invalid("Invalid argument");
      const argument = parsedArgument.data;
      if (nextRunError) {
        const error = nextRunError;
        nextRunError = null;
        throw error;
      }
      if (result.kind === "quicklink") {
        openQuicklink(result, argument);
        return null;
      }
      if (result.kind === "translate" || result.kind === "setting") {
        if (argument !== null) throw invalid("This result takes no argument.");
        if (result.kind === "translate") {
          const url = translateTargets.get(result.id);
          if (url === undefined) throw unknownResult();
          // Not counted for ranking, as in the core.
          translations = [...translations, url];
        } else {
          const pane = FAKE_SETTINGS_PANES.find(
            (candidate) => `setting:${candidate.key}` === result.id,
          );
          if (!pane) throw unknownResult();
          settingsPanesOpened = [
            ...settingsPanesOpened,
            pane.targets[platform === "windows" ? "windows" : "macos"],
          ];
          ran = [...ran, result.id];
        }
        hidden += 1;
        return null;
      }
      if (result.kind === "calculator") {
        if (argument !== null) throw invalid("This result takes no argument.");
        // Copied, never pasted, and not counted for ranking, as in the core.
        textsCopied = [...textsCopied, result.id.slice("calc:".length)];
        hidden += 1;
        return null;
      }
      if (result.kind === "url") {
        if (argument !== null) throw invalid("This result takes no argument.");
        const url = addressTargets.get(result.id);
        if (url === undefined) throw unknownResult();
        // Opened in the default browser, not counted for ranking, as in the core.
        addressesOpened = [...addressesOpened, url];
        hidden += 1;
        return null;
      }
      if (result.id === FAKE_ALLOW_BOOKMARK_ACCESS.id) {
        if (argument !== null) throw invalid("This result takes no argument.");
        // The panel hides and the notice takes the focus, as in the core.
        bookmarkNotices += 1;
        ran = [...ran, result.id];
        hidden += 1;
        return null;
      }
      if (result.kind === "bookmark") {
        if (argument !== null) throw invalid("This result takes no argument.");
        const target = bookmarkTargets.get(result.id);
        if (!target) throw unknownResult();
        // Opened in its browser, and counted for ranking, as in the core.
        bookmarksOpened = [...bookmarksOpened, target];
        ran = [...ran, result.id];
        hidden += 1;
        return null;
      }
      if (result.kind === "web") {
        if (argument !== null) throw invalid("This result takes no argument.");
        const target = webTargets.get(result.id);
        if (!target) throw unknownResult();
        // Opened as it was shown; the use orders the browsers next time.
        webSearches = [...webSearches, target];
        if (target.browser !== null) {
          browserClock += 1;
          browserUses.set(target.browser, browserClock);
        }
        ran = [...ran, result.id];
        hidden += 1;
        return null;
      }
      const script = FAKE_SCRIPTS.find(
        (candidate) => `script:${candidate.file}` === result.id,
      );
      if (script) return runScript(script, result.id, argument);
      if (argument !== null) throw invalid("This result takes no argument.");
      if (result.id.startsWith("window:")) {
        arrangeWindow(result.id);
        return null;
      }
      ran = [...ran, result.id];
      // As in the core: the panel stays open and switches modes.
      if (result.id === FAKE_CLIPBOARD_COMMAND_ID) {
        requestMode("clipboard");
        return null;
      }
      if (result.id === FAKE_FILE_SEARCH_COMMAND_ID) {
        requestMode("files");
        return null;
      }
      hidden += 1;
      return null;
    },
    revealResult: async (id) => {
      const result = issuedResult(id);
      if (!result.revealable)
        throw invalid("That result has no folder to show.");
      revealed = [...revealed, result.id];
      hidden += 1;
    },
    hidePanel: async () => {
      hidden += 1;
    },
    saveSettings: async (next) => {
      const parsed = settingsSchema.safeParse(next);
      if (!parsed.success)
        throw new BridgeError(
          "invalid_settings",
          parsed.error.issues[0]?.message ?? "Invalid settings",
        );
      const shortcuts = SHORTCUT_ACTIONS.map(
        (action) => parsed.data.shortcuts[action],
      ).filter((shortcut) => shortcut !== "");
      for (const shortcut of shortcuts) {
        if (!hasPrimaryModifier(shortcut))
          throw new BridgeError(
            "invalid_settings",
            `"${shortcut}" needs Command, Control or Option/Alt.`,
          );
      }
      if (new Set(shortcuts).size !== shortcuts.length)
        throw new BridgeError(
          "invalid_settings",
          `"${shortcuts[0]}" is assigned to more than one action.`,
        );
      const taken = shortcuts.find((shortcut) =>
        FAKE_TAKEN_SHORTCUTS.includes(shortcut),
      );
      if (taken !== undefined)
        throw new BridgeError(
          SHORTCUT_UNAVAILABLE_CODE,
          `The shortcut "${taken}" is already in use or not allowed.`,
        );
      settings = parsed.data;
      settingsUnreadable = false;
      droppedQuicklinks = 0;
      // A shorter retention applies at once, as in the core.
      clips = clips.slice(0, settings.clipboard.maxItems);
      // Saving retries every stored shortcut, as the core does.
      unavailable = [];
      emit(settingsChannel, settings);
      return settings;
    },
    openSettings: async () => {
      hidden += 1;
    },
    quitApp: async () => {},
    listClipboard: async (query) => {
      const parsed = clipboardQuerySchema.safeParse({ query });
      if (!parsed.success) throw invalid("Invalid clipboard search");
      clipboardQueries = [...clipboardQueries, parsed.data.query];
      if (clipboardListDelayMs > 0)
        await new Promise((resolve) =>
          setTimeout(resolve, clipboardListDelayMs),
        );
      const wanted = parsed.data.query.trim();
      const items = clips
        .filter(
          (clip) =>
            wanted === "" ||
            [clip.text ?? "", clip.sourceApp ?? ""].some((text) =>
              fakeMatches(wanted, text),
            ),
        )
        .slice(0, MAX_CLIPBOARD_ITEMS);
      items.forEach((item) => issuedClips.add(item.id));
      return {
        items,
        recording: settings.clipboard.enabled,
      };
    },
    // As in the core: once the item is copied the panel closes; nothing is pasted.
    copyClip: async (id) => {
      // Nothing copied: the panel stays open to show the error.
      const clip = issuedClip(id);
      putBack(clip);
      hidden += 1;
    },
    deleteClip: async (id) => {
      const clip = issuedClip(id);
      clips = clips.filter((item) => item.id !== clip.id);
      issuedClips.delete(clip.id);
      clipsDeleted = [...clipsDeleted, clip.id];
    },
    clearClipboard: async () => {
      if (nextClearError !== null) {
        const error = nextClearError;
        nextClearError = null;
        throw error;
      }
      clips = [];
      issuedClips.clear();
      clipboardCleared += 1;
    },
    setClipboardRecording: async (enabled) => saveRecording(enabled),
    chooseScriptFolder: async () => choose(FAKE_CHOSEN_FOLDER),
    chooseExcludedApp: async () =>
      choose(platform === "macos" ? "com.example.Vault" : "Vault.exe"),
    openScriptFolder: async () => {
      throwChoiceError();
      scriptFolderOpens += 1;
    },
    listInputSources: async () => [...inputSources],
    accessibilityStatus: async () => {
      accessibilityChecks += 1;
      return accessibilityGranted;
    },
    openAccessibilitySettings: async () => {
      permissionRequests += 1;
    },
    closePermissionWindow: async () => {
      permissionWindowCloses += 1;
    },
    bookmarkAccessStatus: async () => {
      bookmarkAccessChecks += 1;
      return !bookmarkAccessBlocked;
    },
    openFullDiskAccessSettings: async () => {
      if (nextFullDiskAccessError !== null) {
        const error = nextFullDiskAccessError;
        nextFullDiskAccessError = null;
        throw error;
      }
      fullDiskAccessRequests += 1;
    },
    restartApp: async () => {
      restarts += 1;
    },
    onSettingsChanged: async (listener) => listenTo(settingsChannel, listener),
    onPanelShown: async (listener) => listenTo(panelChannel, listener),
    onPanelModeRequested: async (listener) => listenTo(modeChannel, listener),
    onSearchUpdated: async (listener) => listenTo(updatedChannel, listener),
    onWindowCommandFailed: async (listener) =>
      listenTo(windowFailedChannel, listener),
  };
}
