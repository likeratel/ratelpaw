import type {
  ClipboardItem,
  InputSource,
  Locale,
  Platform,
  Quicklink,
} from "./types";

// Sample results for the browser preview and Playwright: the core's built-in
// commands plus a few apps and files that look like a real Mac's.

export interface FakeCommand {
  readonly key: string;
  readonly titles: Readonly<Record<Locale, string>>;
  readonly keywords: readonly string[];
}

/** A built-in command, with what it does under its title. */
export interface FakeBuiltinCommand extends FakeCommand {
  readonly subtitles: Readonly<Record<Locale, string>>;
}

export interface FakeApp {
  readonly path: string;
  /** The name Finder shows (the system language's). */
  readonly title: string;
  readonly aliases: readonly string[];
  readonly color: string;
}

export interface FakeFile {
  readonly path: string;
  readonly folder: string;
  /** A directory (not a package), shown as a folder. */
  readonly isFolder?: boolean;
}

export const FAKE_COMMANDS: readonly FakeBuiltinCommand[] = [
  {
    key: "open-settings",
    titles: { en: "Open RatelPaw settings", ko: "RatelPaw 설정 열기" },
    subtitles: {
      en: "Change shortcuts, clipboard, scripts and more",
      ko: "단축키, 클립보드, 스크립트 등 설정 바꾸기",
    },
    keywords: ["settings", "preferences", "shortcut", "설정", "단축키"],
  },
  {
    key: "restart",
    titles: { en: "Restart RatelPaw", ko: "RatelPaw 다시 시작" },
    subtitles: { en: "Quit and start again", ko: "종료한 뒤 다시 실행" },
    keywords: ["restart", "reload", "재시작"],
  },
  {
    key: "quit",
    titles: { en: "Quit RatelPaw", ko: "RatelPaw 종료" },
    subtitles: {
      en: "Stop RatelPaw until you open it again",
      ko: "다시 열 때까지 RatelPaw 끄기",
    },
    keywords: ["quit", "exit", "종료"],
  },
  {
    key: "clipboard-history",
    titles: { en: "Clipboard history", ko: "클립보드 기록" },
    subtitles: { en: "Search what you copied", ko: "복사한 내용 검색" },
    keywords: ["clipboard", "paste", "history", "클립보드", "붙여넣기"],
  },
  {
    key: "file-search",
    titles: { en: "Search files", ko: "파일 검색" },
    subtitles: { en: "Find files by name", ko: "이름으로 파일 찾기" },
    keywords: ["files", "find", "documents", "파일", "찾기", "문서"],
  },
  {
    key: "screen-saver",
    titles: { en: "Start screen saver", ko: "화면 보호기 시작" },
    subtitles: { en: "Show the screen saver now", ko: "지금 화면 보호기 켜기" },
    keywords: ["screen saver", "screensaver", "화면 보호기", "화면보호기"],
  },
];

/** The window management commands (provider `window`), as in the core. */
export const FAKE_WINDOW_COMMANDS: readonly FakeCommand[] = [
  {
    key: "left-half",
    titles: { en: "Left Half", ko: "왼쪽 절반" },
    keywords: ["left", "snap", "왼쪽"],
  },
  {
    key: "right-half",
    titles: { en: "Right Half", ko: "오른쪽 절반" },
    keywords: ["right", "snap", "오른쪽"],
  },
  {
    key: "top-half",
    titles: { en: "Top Half", ko: "위쪽 절반" },
    keywords: ["top", "위쪽"],
  },
  {
    key: "bottom-half",
    titles: { en: "Bottom Half", ko: "아래쪽 절반" },
    keywords: ["bottom", "아래쪽"],
  },
  {
    key: "maximize",
    titles: { en: "Maximize Window", ko: "창 최대화" },
    keywords: ["maximize", "fill", "최대화"],
  },
  {
    key: "center",
    titles: { en: "Center Window", ko: "창 가운데로" },
    keywords: ["center", "middle", "가운데"],
  },
  {
    key: "next-display",
    titles: { en: "Move to Next Display", ko: "다음 디스플레이로 이동" },
    keywords: ["display", "monitor", "디스플레이", "모니터"],
  },
  {
    key: "previous-display",
    titles: { en: "Move to Previous Display", ko: "이전 디스플레이로 이동" },
    keywords: [
      "display",
      "monitor",
      "previous",
      "디스플레이",
      "모니터",
      "이전",
    ],
  },
  {
    key: "top-left-quarter",
    titles: { en: "Top Left Quarter", ko: "왼쪽 위 1/4" },
    keywords: ["quarter", "corner", "1/4", "모서리", "4분할"],
  },
  {
    key: "top-right-quarter",
    titles: { en: "Top Right Quarter", ko: "오른쪽 위 1/4" },
    keywords: ["quarter", "corner", "1/4", "모서리", "4분할"],
  },
  {
    key: "bottom-left-quarter",
    titles: { en: "Bottom Left Quarter", ko: "왼쪽 아래 1/4" },
    keywords: ["quarter", "corner", "1/4", "모서리", "4분할"],
  },
  {
    key: "bottom-right-quarter",
    titles: { en: "Bottom Right Quarter", ko: "오른쪽 아래 1/4" },
    keywords: ["quarter", "corner", "1/4", "모서리", "4분할"],
  },
  {
    key: "first-third",
    titles: { en: "First Third", ko: "첫 1/3" },
    keywords: ["third", "1/3", "3분할"],
  },
  {
    key: "center-third",
    titles: { en: "Center Third", ko: "가운데 1/3" },
    keywords: ["third", "1/3", "3분할"],
  },
  {
    key: "last-third",
    titles: { en: "Last Third", ko: "마지막 1/3" },
    keywords: ["third", "1/3", "3분할"],
  },
  {
    key: "first-two-thirds",
    titles: { en: "First Two Thirds", ko: "첫 2/3" },
    keywords: ["two thirds", "2/3", "3분할"],
  },
  {
    key: "last-two-thirds",
    titles: { en: "Last Two Thirds", ko: "마지막 2/3" },
    keywords: ["two thirds", "2/3", "3분할"],
  },
];

/** Words every window command answers to. */
export const FAKE_WINDOW_KEYWORDS: readonly string[] = ["window", "창"];

export const FAKE_WINDOW_SUBTITLES: Readonly<Record<Locale, string>> = {
  en: "Window management",
  ko: "창 관리",
};

/** A system settings pane (provider `setting`), as in the core. */
export interface FakeSettingsPane extends FakeCommand {
  /** What the OS opener gets, per platform. */
  readonly targets: Readonly<Record<"macos" | "windows", string>>;
}

/** A few of the core's settings panes. */
export const FAKE_SETTINGS_PANES: readonly FakeSettingsPane[] = [
  {
    key: "wifi",
    titles: { en: "Wi-Fi", ko: "Wi-Fi" },
    keywords: ["wifi", "wireless", "와이파이", "무선"],
    targets: {
      macos: "x-apple.systempreferences:com.apple.wifi-settings-extension",
      windows: "ms-settings:network-wifi",
    },
  },
  {
    key: "bluetooth",
    titles: { en: "Bluetooth", ko: "Bluetooth" },
    keywords: ["bluetooth", "블루투스"],
    targets: {
      macos: "x-apple.systempreferences:com.apple.BluetoothSettings",
      windows: "ms-settings:bluetooth",
    },
  },
  {
    key: "displays",
    titles: { en: "Displays", ko: "디스플레이" },
    keywords: ["display", "monitor", "resolution", "모니터", "해상도", "화면"],
    targets: {
      macos: "x-apple.systempreferences:com.apple.Displays-Settings.extension",
      windows: "ms-settings:display",
    },
  },
  {
    key: "sound",
    titles: { en: "Sound", ko: "사운드" },
    keywords: ["volume", "audio", "소리", "볼륨"],
    targets: {
      macos: "x-apple.systempreferences:com.apple.Sound-Settings.extension",
      windows: "ms-settings:sound",
    },
  },
  {
    key: "keyboard",
    titles: { en: "Keyboard", ko: "키보드" },
    keywords: ["input sources", "shortcuts", "입력 소스", "단축키"],
    targets: {
      macos: "x-apple.systempreferences:com.apple.Keyboard-Settings.extension",
      windows: "ms-settings:typing",
    },
  },
];

/** The built-in command that switches the panel to clipboard history. */
export const FAKE_CLIPBOARD_COMMAND_ID = "builtin:clipboard-history";
/** The built-in command that switches the panel to file mode. */
export const FAKE_FILE_SEARCH_COMMAND_ID = "builtin:file-search";

export const FAKE_APPS: readonly FakeApp[] = [
  {
    path: "/Applications/Safari.app",
    title: "Safari",
    aliases: [],
    color: "#1b8cf2",
  },
  {
    path: "/Applications/Google Chrome.app",
    title: "Google Chrome",
    aliases: [],
    color: "#e8453c",
  },
  {
    path: "/System/Applications/Calculator.app",
    title: "계산기",
    aliases: ["Calculator"],
    color: "#7a7a7a",
  },
  {
    path: "/Applications/KakaoTalk.app",
    title: "카카오톡",
    aliases: ["KakaoTalk"],
    color: "#f5c900",
  },
  {
    path: "/Applications/Visual Studio Code.app",
    title: "Visual Studio Code",
    aliases: [],
    color: "#2a7bd3",
  },
  {
    path: "/Applications/Slack.app",
    title: "Slack",
    aliases: [],
    color: "#4a154b",
  },
  {
    path: "/System/Library/CoreServices/Applications/Print Center.app",
    title: "Print Center",
    aliases: [],
    color: "#6b7b8c",
  },
  {
    path: "/System/Applications/Utilities/Screenshot.app",
    title: "Screenshot",
    aliases: ["스크린샷"],
    color: "#5e5e63",
  },
];

export const FAKE_FILES: readonly FakeFile[] = [
  {
    path: "/Users/me/Documents/Quarterly Report.pdf",
    folder: "~/Documents",
  },
  { path: "/Users/me/Downloads/report-draft.docx", folder: "~/Downloads" },
  {
    path: "/Users/me/Documents/세금계산서-2026.xlsx",
    folder: "~/Documents",
  },
  { path: "/Users/me/Desktop/safari-bookmarks.html", folder: "~/Desktop" },
  { path: "/Users/me/Downloads/disk-usage.csv", folder: "~/Downloads" },
  {
    path: "/Users/me/Projects/ratelpaw/README.md",
    folder: "~/Projects/ratelpaw",
  },
  {
    path: "/Users/me/Documents/Invoices",
    folder: "~/Documents",
    isFolder: true,
  },
  { path: "/Users/me/Downloads/invoice-1042.pdf", folder: "~/Downloads" },
];

/**
 * Sample quicklinks for the preview. The core ships none by default; the
 * fake starts with these so the panel has some to show.
 */
export const FAKE_QUICKLINKS: readonly Quicklink[] = [
  {
    id: "google",
    name: "Google Search",
    url: "https://www.google.com/search?q={query}",
    keyword: "g",
  },
  {
    id: "naver-dict",
    name: "네이버 사전",
    url: "https://dict.naver.com/search.dict?query={query}",
    keyword: "nd",
  },
  {
    id: "github",
    name: "GitHub Notifications",
    url: "https://github.com/notifications",
  },
];

/** What a fake script does when it runs. */
export type FakeScriptBehavior =
  | {
      readonly kind: "succeed";
      readonly output: (argument: string | null) => string;
    }
  | {
      readonly kind: "fail";
      readonly exitCode: number;
      readonly output: string;
    }
  | { readonly kind: "timeout"; readonly output: string }
  | { readonly kind: "notExecutable" };

export interface FakeScript {
  readonly file: string;
  readonly title: string;
  readonly description: string | null;
  readonly mode: "output" | "silent";
  /** The argument placeholder, if it takes one. */
  readonly argument: string | null;
  readonly keywords: readonly string[];
  readonly timeoutSeconds: number;
  readonly behavior: FakeScriptBehavior;
}

/** Sample scripts in `<app data>/scripts`, with what they do. */
export const FAKE_SCRIPTS: readonly FakeScript[] = [
  {
    file: "say-hello.sh",
    title: "Say Hello",
    description: "Greets someone",
    mode: "output",
    argument: "Name",
    keywords: ["greet", "인사"],
    timeoutSeconds: 30,
    behavior: {
      kind: "succeed",
      output: (argument) => `Hello, ${argument ?? "world"}!\n`,
    },
  },
  {
    file: "disk-usage.sh",
    title: "Disk Usage",
    description: null,
    mode: "output",
    argument: null,
    keywords: ["df", "storage"],
    timeoutSeconds: 30,
    behavior: {
      kind: "fail",
      exitCode: 1,
      output:
        "Filesystem   Size  Used\n/dev/disk3s1  460G  301G\ndf: /Volumes/Backup: No such file\n",
    },
  },
  {
    file: "clean-downloads.sh",
    title: "Clean Downloads",
    description: "Moves old downloads to the Trash",
    mode: "silent",
    argument: null,
    keywords: ["tidy"],
    timeoutSeconds: 30,
    behavior: { kind: "succeed", output: () => "" },
  },
  {
    file: "deploy-site.sh",
    title: "Deploy Site",
    description: null,
    mode: "silent",
    argument: "Branch",
    keywords: ["publish"],
    timeoutSeconds: 30,
    behavior: { kind: "fail", exitCode: 2, output: "rejected\n" },
  },
  {
    file: "backup-photos.sh",
    title: "Backup Photos",
    description: null,
    mode: "silent",
    argument: null,
    keywords: [],
    timeoutSeconds: 30,
    behavior: { kind: "timeout", output: "" },
  },
  {
    file: "nightly-build.sh",
    title: "Nightly Build",
    description: null,
    mode: "output",
    argument: null,
    keywords: [],
    timeoutSeconds: 10,
    behavior: { kind: "timeout", output: "step 1\nstep 2\n" },
  },
  {
    file: "draft.sh",
    title: "Draft Script",
    description: null,
    mode: "output",
    argument: null,
    keywords: [],
    timeoutSeconds: 30,
    behavior: { kind: "notExecutable" },
  },
];

/** The default script folder the fake reports. */
export const FAKE_SCRIPT_FOLDER =
  "/Users/me/Library/Application Support/dev.harry.ratelpaw/scripts";

/**
 * The input sources the fake lists: a Mac's keyboard layout and Korean
 * input modes, or a Windows layout and the Korean IME's two modes (the
 * contract's `hkl:` ids).
 */
export function fakeInputSources(platform: Platform): InputSource[] {
  return platform === "macos"
    ? [
        { id: "com.apple.keylayout.ABC", name: "ABC" },
        {
          id: "com.apple.inputmethod.Korean.2SetKorean",
          name: "2-Set Korean",
        },
      ]
    : [
        { id: "hkl:04090409", name: "English (United States)" },
        { id: "hkl:04120412:hangul", name: "한국어 (한글)" },
        { id: "hkl:04120412:alpha", name: "한국어 (영문)" },
      ];
}

interface FakeClip {
  readonly text?: string;
  readonly image?: {
    readonly color: string;
    readonly width: number;
    readonly height: number;
  };
  readonly sourceApp: string | null;
  readonly minutesAgo: number;
}

const FAKE_CLIPS: readonly FakeClip[] = [
  {
    text: 'git commit -m "feat: clipboard history"',
    sourceApp: "Terminal",
    minutesAgo: 1,
  },
  {
    image: { color: "#3a7bd5", width: 1280, height: 800 },
    sourceApp: "Screenshot",
    minutesAgo: 5,
  },
  {
    text: "https://example.com/ratelpaw/docs",
    sourceApp: "Safari",
    minutesAgo: 20,
  },
  {
    text: "회의록: 다음 주 화요일 오후 2시, 3층 회의실",
    sourceApp: "메모",
    minutesAgo: 60,
  },
  {
    text: '{\n  "name": "ratelpaw",\n  "private": true,\n  "version": "0.1.0"\n}',
    sourceApp: "Visual Studio Code",
    minutesAgo: 180,
  },
];

const MS_PER_MINUTE = 60_000;

function fakeThumbnail(color: string, width: number, height: number): string {
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}">` +
    `<rect width="${width}" height="${height}" fill="${color}"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** Sample clipboard history, newest first, as the core would list it. */
export function fakeClipboardItems(now: number): ClipboardItem[] {
  return FAKE_CLIPS.map((clip, index) => ({
    id: String(FAKE_CLIPS.length - index),
    kind: clip.image ? "image" : "text",
    text: clip.text ?? null,
    textLength: clip.text === undefined ? null : Array.from(clip.text).length,
    image: clip.image
      ? {
          url: fakeThumbnail(
            clip.image.color,
            clip.image.width,
            clip.image.height,
          ),
          width: clip.image.width,
          height: clip.image.height,
        }
      : null,
    sourceApp: clip.sourceApp,
    copiedAt: now - clip.minutesAgo * MS_PER_MINUTE,
  }));
}

/** A rounded square with the app's initial, standing in for its icon. */
/** A browser the fake core "found" for web search. */
export interface FakeBrowser {
  /** The bundle id, as the core's `Browser.id` on macOS. */
  readonly id: string;
  readonly app: FakeApp;
}

/** Safari is the default; Chrome and Firefox are the others. */
export const FAKE_BROWSERS: readonly FakeBrowser[] = [
  { id: "com.apple.Safari", app: FAKE_APPS[0] },
  { id: "com.google.Chrome", app: FAKE_APPS[1] },
  {
    id: "org.mozilla.firefox",
    app: {
      path: "/Applications/Firefox.app",
      title: "Firefox",
      aliases: [],
      color: "#ff7139",
    },
  },
];
export const FAKE_DEFAULT_BROWSER = "com.apple.Safari";

export interface FakeBookmark {
  /** The id of the browser it was read from (`FAKE_BROWSERS`). */
  readonly browser: string;
  readonly title: string;
  /** The folders from the root down, as the core joins them. */
  readonly folder: string;
  readonly url: string;
}

/** Chrome's bookmarks; Chrome has one profile, so no profile name shows. */
export const FAKE_BOOKMARKS: readonly FakeBookmark[] = [
  {
    browser: "com.google.Chrome",
    title: "Pull requests",
    folder: "Bookmarks bar/Work",
    url: "https://github.com/pulls",
  },
  {
    browser: "com.google.Chrome",
    title: "Standup notes",
    folder: "Other bookmarks",
    url: "https://notes.example.com/standup",
  },
];

/**
 * The row the core offers while macOS refuses the bookmark files
 * (`bookmark:allow-access`): its titles, subtitles and the keywords that
 * find it besides the titles.
 */
export const FAKE_ALLOW_BOOKMARK_ACCESS = {
  id: "bookmark:allow-access",
  titles: { en: "Allow bookmark access", ko: "북마크 접근 허용" },
  subtitles: {
    en: "Turn on Full Disk Access so RatelPaw can read browser bookmarks",
    ko: "전체 디스크 접근 권한을 켜야 브라우저 북마크를 읽을 수 있습니다",
  },
  keywords: [
    "bookmarks",
    "permission",
    "full disk access",
    "권한",
    "전체 디스크 접근",
  ],
} as const;

export function fakeIcon(app: FakeApp): string {
  const letter = Array.from(app.title)[0] ?? "?";
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">` +
    `<rect width="64" height="64" rx="14" fill="${app.color}"/>` +
    `<text x="32" y="43" font-size="30" font-family="sans-serif" ` +
    `text-anchor="middle" fill="#fff">${letter}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export function fileName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

const SYLLABLE_FIRST = 0xac00;
const SYLLABLE_LAST = 0xd7a3;
const SYLLABLES_PER_INITIAL = 21 * 28;
const INITIALS = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";

function initialOf(character: string): string | null {
  const code = character.codePointAt(0) ?? 0;
  if (code < SYLLABLE_FIRST || code > SYLLABLE_LAST) return null;
  return INITIALS[Math.floor((code - SYLLABLE_FIRST) / SYLLABLES_PER_INITIAL)];
}

/**
 * Whether `query` matches the start of `text` or of a word in it, the
 * weakest match that lets an app lead in the core (`WORD_PREFIX`). A
 * capital after a lower-case letter starts a word too (`Git` in RatelGit).
 */
export function fakeMatchesWordStart(query: string, text: string): boolean {
  const length = Array.from(query.normalize("NFC")).length;
  if (length === 0) return true;
  return text
    .replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2")
    .split(/\s+/u)
    .concat(text)
    .some((word) =>
      fakeMatches(query, Array.from(word).slice(0, length).join("")),
    );
}

/**
 * A small stand-in for the core's matcher: case-insensitive substring, where
 * a lone initial consonant also matches a syllable starting with it
 * (`ㄱㅅㄱ` → 계산기). Layout conversion and ranking are the core's job.
 */
export function fakeMatches(query: string, text: string): boolean {
  const wanted = Array.from(query.normalize("NFC").toLowerCase());
  const found = Array.from(text.normalize("NFC").toLowerCase());
  if (wanted.length === 0) return true;
  for (let start = 0; start + wanted.length <= found.length; start += 1) {
    const matches = wanted.every((character, offset) => {
      const candidate = found[start + offset];
      return (
        candidate === character ||
        (INITIALS.includes(character) && initialOf(candidate) === character)
      );
    });
    if (matches) return true;
  }
  return false;
}
