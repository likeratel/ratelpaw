# ratelpaw IPC contract

The Rust core (`src-tauri`) owns windows, global shortcuts, the tray, settings persistence, result
providers, the app and file indexes, usage history, clipboard history, window management, script
commands, quicklinks, web search and everything a result does when it runs. The web UI (`src`) owns the search panel and the
settings form. They talk only through the commands and events below. All payloads are JSON with
camelCase keys.

## Windows

| Label | URL | Purpose |
| --- | --- | --- |
| `panel` | `index.html?view=panel` | The search panel. 680×440 logical px, borderless, transparent (on macOS with the native `popover` vibrancy material behind the page, corner radius 14 px), always on top, not in the taskbar or window cycle. Created hidden at launch. Shown centred on the monitor under the cursor; on macOS it opens on the current Space, also over full-screen apps. |
| `settings` | `index.html?view=settings` | Normal window, 820×640 (at least 680×480), created on demand. Titled "RatelPaw settings" / "RatelPaw 설정" by `Settings.language`, retitled when it is saved. |
| `permission` | `index.html?view=permission` | The Accessibility notice (macOS): a normal window, 420×280, not resizable, centred, created on demand and given the focus. Titled "Accessibility permission" / "손쉬운 사용 권한" by `Settings.language`, retitled when it is saved. See _Accessibility notice_. |
| `bookmark-access` | `index.html?view=permission&kind=bookmarks` | The bookmark access notice (macOS): a window like `permission`, of its own, so both notices can be open at once. Titled "Bookmark access" / "북마크 접근 권한". See _Bookmark access notice_. |

The app lives in the menu bar (macOS, no Dock icon) or the system tray (Windows). The tray menu has
_Open RatelPaw_ (shows the panel), _Settings…_ and _Quit RatelPaw_ (Korean: _RatelPaw 열기_, _설정…_,
_RatelPaw 종료_). Its language, the settings window's title and the titles of the core's file dialogs
follow `Settings.language` like the UI, and change as soon as the settings are saved. For `"system"`
it is the first of the system's preferred languages that is Korean or English, else English. A tag
counts only as a whole language code: `ko`, `ko-KR` and `ko_KR` (any case) are Korean, `kok`
(Konkani) is not. Closing the settings window never quits the app.

The web pages start in English and switch to `Settings.language` when `get_bootstrap` answers, and
again on every `settings-changed`; for `"system"` they read the browser's preferred languages
(`navigator.languages`) by the same rule. The panel sends the resulting locale with every `search`,
so built-in, window command, script and quicklink texts follow too (from the next search).

Only one instance runs. Launching the app again (a second process, or on macOS reopening the running
app from Finder or Spotlight) shows the panel, or the settings window while the `togglePanel` shortcut
is unavailable. If the stored shortcuts are invalid, or the `togglePanel` or `clipboardHistory`
shortcut cannot be registered at launch, the settings window also opens. A `fileSearch` or window
shortcut that cannot be registered is only listed in `unavailableShortcuts` and explained in the
settings window when the user opens it (the launcher's `builtin:file-search` and window commands
still work; macOS may give `fileSearch`'s default, ⌥⌘Space, to Finder's search window).

### Panel behaviour

- The panel has three modes (`PanelMode`): the `launcher` (apps, commands, settings panes, scripts,
  quicklinks, translation and web search; no files), `files` (file search: files only) and `clipboard` (clipboard history). Each
  has a global shortcut: `togglePanel`, `fileSearch` and `clipboardHistory`. While the panel is
  hidden, a mode's shortcut shows it in that mode (`panel-shown`). While it is in front, the core
  decides by the mode it knows the panel shows: another mode's shortcut sends
  `panel-mode-requested` with that mode, and the UI switches to it with an empty query; the shortcut
  of the mode on screen hides the panel (giving the previous app the focus back), except
  `clipboardHistory` less than 500 ms after the panel entered clipboard history (the same press
  arriving twice), which is ignored. So `togglePanel` still hides a launcher in front, and pressing
  `fileSearch` in the launcher (or `togglePanel` in file mode or clipboard history) switches modes.
  The core knows the mode because it chooses it: the UI never changes mode on its own (clipboard
  history has no way back to the launcher; `Esc` closes the panel).
- Before showing, the core remembers the app that was in front. Hiding by the shortcut, by
  `hide_panel` (Esc) or after running a result gives that app the focus back, except for results that
  open a window of their own: the settings window, an opened app or file, or a Finder/Explorer window
  (`reveal_result`). Window commands hide the panel and give the focus back themselves, before they
  arrange that app's window (see _Window management_). When the panel loses focus (the user clicked
  elsewhere) it hides and leaves the focus where it is.
- `panel-shown` (`{ mode }`) is sent just before the panel appears; the UI then starts fresh in that
  mode: it clears the query, selects the first row and focuses the input. The `togglePanel` shortcut,
  the tray's _Open RatelPaw_ and a second launch show the `launcher`; the `fileSearch` shortcut shows
  `files`; the `clipboardHistory` shortcut shows `clipboard`.
- Running the `builtin:clipboard-history` or `builtin:file-search` result sends
  `panel-mode-requested` (`{ mode: "clipboard" }` or `{ mode: "files" }`) and leaves the panel open.
  These commands never hide the panel: when it shows that mode already (the launcher's Enter
  pressed twice), nothing is sent.
- The UI searches with the scope of its mode (`SearchRequest.scope`): `"apps"` in the launcher,
  `"files"` in file mode. File mode marks the input with a "Files" / "파일" label and its own
  placeholder, and until the query has 2 characters (when files are looked up) shows "Type to
  search files." / "파일 이름을 입력하세요." instead of rows.
- When the panel appears (from hidden, by any path: the shortcuts, the tray, a second launch, coming
  back after a failed window command) it switches the input source to
  `Settings.inputSource`, and puts the previous one back when it hides (by any path). See _Input
  source_.
- Showing the panel also rebuilds the app index (and the Windows file index) in the background when it
  is older than 60 seconds. The index is first built at launch; searches made before it is ready simply
  have no app rows.

## Types

```ts
type Platform = "macos" | "windows" | "linux";
type Locale = "en" | "ko";
type ShortcutAction =
  | "togglePanel"
  | "clipboardHistory"
  | "fileSearch"
  | "windowLeftHalf"
  | "windowRightHalf"
  | "windowTopHalf"
  | "windowBottomHalf"
  | "windowMaximize"
  | "windowCenter"
  | "windowNextDisplay"
  | "windowPreviousDisplay"
  | "windowTopLeftQuarter"
  | "windowTopRightQuarter"
  | "windowBottomLeftQuarter"
  | "windowBottomRightQuarter"
  | "windowFirstThird"
  | "windowCenterThird"
  | "windowLastThird"
  | "windowFirstTwoThirds"
  | "windowLastTwoThirds";
type PanelMode = "launcher" | "files" | "clipboard";
// Which providers a search asks: "apps" every provider but files (the launcher), "files" only
// the file provider (file mode).
type SearchScope = "apps" | "files";
type ResultKind =
  | "command"
  | "app"
  | "file"
  | "folder"
  | "script"
  | "quicklink"
  | "setting"
  | "translate"
  | "calculator"
  | "url"
  | "bookmark"
  | "web";
type Translator = "google" | "papago" | "deepl";
type SearchEngine =
  "google" | "naver" | "duckDuckGo" | "bing" | "custom" | "off";
type Language = "system" | "en" | "ko";

interface Settings {
  // persisted as settings.json in the app config dir
  version: 1;
  shortcuts: {
    // Tauri accelerator strings; "" disables the shortcut
    togglePanel: string;              // default "CmdOrCtrl+Space" on macOS, "Alt+Space" elsewhere
    // Default "CmdOrCtrl+Shift+C" (⌘⇧C) on macOS, "Alt+Shift+V" elsewhere. Added in unit 3.
    clipboardHistory: string;
    // Opens the panel in file mode. Default "CmdOrCtrl+Alt+Space" (⌥⌘Space) on macOS,
    // "Alt+Shift+Space" elsewhere. Added after 0.1.0.
    fileSearch: string;
    // Window management, added in unit 4. Defaults (macOS / elsewhere), see _Window management_:
    windowLeftHalf: string;           // "CmdOrCtrl+Alt+Left"  / "Ctrl+Alt+Shift+Left"
    windowRightHalf: string;          // "CmdOrCtrl+Alt+Right" / "Ctrl+Alt+Shift+Right"
    windowTopHalf: string;            // "CmdOrCtrl+Alt+Up"    / "Ctrl+Alt+Shift+Up"
    windowBottomHalf: string;         // "CmdOrCtrl+Alt+Down"  / "Ctrl+Alt+Shift+Down"
    windowMaximize: string;           // "CmdOrCtrl+Alt+Enter" / "Ctrl+Alt+Shift+Enter"
    windowCenter: string;             // "CmdOrCtrl+Alt+C"     / "Ctrl+Alt+Shift+Home"
    windowNextDisplay: string;        // "CmdOrCtrl+Ctrl+Alt+Right" (⌃⌥⌘→) / "Ctrl+Alt+Shift+PageDown"
    // Added after file mode; files written before it get the default:
    windowPreviousDisplay: string;    // "CmdOrCtrl+Ctrl+Alt+Left" (⌃⌥⌘←) / "Ctrl+Alt+Shift+PageUp"
    // Quarters and thirds, added after 0.1.0 (⌥⌘ on macOS):
    windowTopLeftQuarter: string;     // "CmdOrCtrl+Alt+U" / "Ctrl+Alt+Shift+F1"
    windowTopRightQuarter: string;    // "CmdOrCtrl+Alt+I" / "Ctrl+Alt+Shift+F2"
    windowBottomLeftQuarter: string;  // "CmdOrCtrl+Alt+J" / "Ctrl+Alt+Shift+F3"
    windowBottomRightQuarter: string; // "CmdOrCtrl+Alt+K" / "Ctrl+Alt+Shift+F4"
    windowFirstThird: string;         // "CmdOrCtrl+Alt+D" / "Ctrl+Alt+Shift+F5"
    windowCenterThird: string;        // "CmdOrCtrl+Alt+F" / "Ctrl+Alt+Shift+F6"
    windowLastThird: string;          // "CmdOrCtrl+Alt+G" / "Ctrl+Alt+Shift+F7"
    windowFirstTwoThirds: string;     // "CmdOrCtrl+Alt+E" / "Ctrl+Alt+Shift+F8"
    windowLastTwoThirds: string;      // "CmdOrCtrl+Alt+T" / "Ctrl+Alt+Shift+F9"
    // A file without one of the fields above (other than togglePanel) gets its default, or "" if
    // that key combination is already used by a shortcut in the file (or one filled in before it,
    // in the order above), so older files keep loading and keep their own shortcuts.
  };
  launchAtLogin: boolean;
  // Added in unit 3. A file without it, or without some of its fields, gets the defaults.
  clipboard: {
    enabled: boolean;                 // false pauses recording; default true
    maxItems: number;                 // integer 1..5000; default 500
    maxDays: number;                  // integer 1..365; default 30
    // Bundle ids (macOS) or executable file names (Windows), compared case-insensitively.
    // At most 100 entries of 1..255 characters, without surrounding spaces or control
    // characters. Default: the password managers listed under _Clipboard history_.
    excludedApps: string[];
  };
  // Added in unit 5. A file without it, or without its field, gets the default.
  scripts: {
    // An absolute folder of at most 1024 characters without control characters, or null for
    // the default `<app data>/scripts`. See _Script commands_.
    folder: string | null;
  };
  // Added in unit 5. A file without it has none, which is also the default. See _Quicklinks_.
  quicklinks: Quicklink[];
  // Added after 0.1.0. A file without it, or without one of its fields, gets the default
  // { engine: "google", customUrl: "" }. See _Web search_.
  webSearch: {
    engine: SearchEngine;
    // The custom engine's URL template, kept while another engine is chosen (switching back
    // restores it). At most 2048 characters without control characters; while `engine` is
    // "custom" it must also be a valid web search template (see _Web search_).
    customUrl: string;
  };
  // Added after 0.1.0. A file without it gets "en". The language of ratelpaw's own text (the
  // panel, the settings window, the tray menu, dialog titles and the locale of every search);
  // "system" follows the system's preferred languages (see _Windows_).
  language: Language;
  // Added after 0.1.0. A file without it gets null. The input source selected while the panel is
  // open (see _Input source_), or null to leave it alone. 1..256 printable ASCII characters
  // (U+0020..U+007E) without surrounding spaces; an id the computer no longer has is accepted
  // (the switch is then skipped and the settings window warns).
  inputSource: string | null;
  // Added after 0.1.0. A file without it gets "google". The site `tr <text>` opens (see
  // _Translation_); nothing is sent until the row is run.
  translator: Translator;
}

interface InputSource {
  // list_input_sources
  id: string;                         // as Settings.inputSource; see _Input source_ for the forms
  // The system's name for it, with control, format, line and paragraph separator characters
  // removed and surrounding spaces trimmed, 1..100 characters (the id when nothing is left).
  name: string;
}

interface Quicklink {
  id: string;                         // 1..64 of A-Z a-z 0-9 - _; unique
  name: string;                       // 1..100 characters, no surrounding spaces or control characters
  // 1..2048 characters without spaces or control characters, starting with http://, https://
  // or mailto: (any case), a valid URL once {query} is filled in. {query} marks where the query
  // goes (any number of times), but never in a web link's authority (user, host, port), and the
  // link must lead to the same scheme, user, host and port whatever the query is.
  url: string;
  // 1..32 characters without spaces; unique after NFC normalization and lower-casing.
  keyword?: string;
}

interface Bootstrap {
  settings: Settings;
  platform: Platform;
  // Stored shortcuts the system refused to register (taken by another app, e.g. Spotlight).
  unavailableShortcuts: ShortcutAction[];
  // The settings file could not be used: `settings` are defaults until the user saves. The settings
  // window says so.
  settingsUnreadable: boolean;
  // Names of known window management apps running now (macOS: Rectangle, Rectangle Pro, Moom,
  // Amethyst, Loop, by bundle id); always [] on Windows. The settings window says their shortcuts
  // may overlap ratelpaw's window shortcuts. At most 16 names of at most 64 characters.
  windowManagers: string[];
  scriptFolder: string;               // the script folder in use (absolute); at most 4096 characters
  defaultScriptFolder: string;        // the folder used when `scripts.folder` is null; same limit
  // The script folder is inside Downloads, a folder every account shares (macOS /Users/Shared,
  // Windows %PUBLIC%) or a synced folder (~/Dropbox; macOS ~/Library/Mobile Documents and
  // ~/Library/CloudStorage; Windows %OneDrive%, %OneDriveConsumer%, %OneDriveCommercial%);
  // the settings window warns about it.
  scriptFolderShared: boolean;
  // Entries of the script folder the last scan refused without reading them, the first 50. The
  // settings window lists them ("2 files were left out: x.sh (chmod go-w needed), …"), with
  // control (Cc), format (Cf: bidi marks, zero-width and tag characters, …), line separator
  // (Zl) and paragraph separator (Zp) characters spelled out as `\u{202e}`, so a name cannot
  // hide what it is. The set is listed explicitly (Unicode 17), the same in the UI and the log.
  scriptsLeftOut: {
    fileName: string;
    reason: "outsideFolder" | "unsafeFile" | "unsafeFolder";
  }[];
  // How many entries were refused in all (at least scriptsLeftOut.length); past 50 the window
  // adds "and 7 more".
  scriptsLeftOutTotal: number;
  // Stored quicklinks left out at launch because they could not be used (see below); 0 once
  // the user saves settings. The settings window says how many.
  droppedQuicklinks: number;
}

interface SearchRequest {
  query: string;                      // at most 256 characters; "" asks for suggestions
  locale: Locale;                     // language of the titles to return
  // Integer 0..2^53-1. Grows with every search the panel page sends, also across openings;
  // the core cancels only searches with a smaller sequence (see _Searching_). A page starts at
  // its load time in ms × 1000, so a reloaded page starts above anything the previous one sent.
  sequence: number;
  // The panel's mode: "apps" in the launcher, "files" in file mode. Required; anything else is
  // rejected with `invalid_argument`.
  scope: SearchScope;
}

interface SearchResult {
  id: string;                         // "<provider>:<key>", at most 512 bytes; opaque to the UI
  title: string;
  subtitle: string | null;            // files: the folder, with the home folder shown as "~"
  kind: ResultKind;
  // The result's own icon (apps on macOS), or null for the kind's icon. Always one of
  // "ratelpaw-icon://localhost/<id>" (macOS) or "http://ratelpaw-icon.localhost/<id>" (Windows);
  // the browser preview also uses "data:image/…". The UI rejects any other URL.
  icon: string | null;
  revealable: boolean;                // reveal_result can show it in Finder/Explorer
  argument: ResultArgument | null;    // scripts that take one, quicklinks with {query}
}

interface ResultArgument {
  placeholder: string;                // at most 100 characters, shown in the empty argument field
  required: boolean;                  // quicklinks with {query}: cannot run without a non-blank one
  // The argument the query already holds (`g rust` → "rust", as typed), or null. At most 1024
  // characters.
  value: string | null;
}

interface ScriptOutput {
  // what an output-mode script answers (see _Script commands_)
  title: string;
  exitCode: number | null;            // null when stopped by the time limit or a signal
  timedOut: boolean;
  timeoutSeconds: number;             // the script's limit, 1..300
  output: string;                     // stdout and stderr in the order written, the first 64 KB
  truncated: boolean;                 // it printed more than that
  // The panel was closed (or reopened) while it ran. The UI keeps it and shows it the next time
  // the launcher opens.
  deferred: boolean;
}

interface SearchResponse {
  // Best match first, then the web search items (kind "web"); at most 50 in all.
  results: SearchResult[];
  // false while a slow source (Spotlight) is still searching this query; `search-updated`
  // follows if it finds more.
  complete: boolean;
}

interface SearchUpdated {
  query: string;                      // the query exactly as the UI sent it
}

interface PanelModePayload {
  mode: PanelMode;
} // panel-shown, panel-mode-requested

interface ClipboardQuery {
  query: string;                      // at most 256 characters; "" lists everything
}

interface ClipboardItem {
  id: string;                         // a positive decimal number (1–19 digits); opaque to the UI
  kind: "text" | "image";
  text: string | null;                // text items: the first 2000 characters
  textLength: number | null;          // text items: length in characters
  image: {
    // image items
    // Thumbnail (at most 480 px a side): "ratelpaw-clip://localhost/<id>" (macOS) or
    // "http://ratelpaw-clip.localhost/<id>" (Windows); the browser preview also uses
    // "data:image/…". The UI rejects any other URL.
    url: string;
    width: number;                    // of the stored image, in pixels
    height: number;
  } | null;
  sourceApp: string | null;           // name of the app in front when it was (last) copied
  copiedAt: number;                   // when it was last copied, ms since the Unix epoch
}

interface ClipboardPage {
  items: ClipboardItem[];             // most recently copied first, at most 200
  recording: boolean;                 // Settings.clipboard.enabled
}

interface IpcError {
  code: string;
  message: string;
} // rejected value of every command
```

A non-empty shortcut must include at least one of Command/Super, Control or Option/Alt (`CmdOrCtrl`
counts); a bare key or Shift plus a key (`Space`, `A`, `F5`, `Shift+A`) is rejected with
`invalid_settings`. Function keys get no exception.

Two actions may not share a shortcut. The clipboard ranges above are checked by the core
(`invalid_settings`).

Lengths are counted in characters (Unicode code points), not UTF-16 units: 100 emoji make a valid
name. "Spaces" are Unicode White_Space plus U+FEFF, as JavaScript's `\s` and `trim` see them.

Unknown fields in `Settings` (including `clipboard`, `scripts`, `webSearch` and each `Quicklink`),
`SearchRequest` and `ClipboardQuery` are rejected. `save_settings` refuses settings with any invalid
quicklink. Loading is more forgiving for quicklinks only: when `quicklinks` is a list, each entry is
checked on its own (malformed, breaking a rule, repeating an earlier id or keyword, or past the 100th)
and left out if it fails; the rest of the file still loads and is trusted. The log gets how many and
their positions, never their text. `Bootstrap.droppedQuicklinks` counts them until the user saves,
and only a save in the settings window writes the file without them: while any are left out,
pausing or resuming clipboard recording from the panel applies to the session only (as with an
unreadable file), and the settings window says so. A `quicklinks` that is not a list is a damaged file, as before. A settings file that fails to parse or
validate is replaced by defaults in memory and the reason is logged; it is not overwritten until the
user saves in the settings window. Until then clipboard history enforces only the largest retention
settings allow (365 days, 5000 items), since the user's own is unknown; `set_clipboard_recording`
changes recording for the session only; and `Bootstrap.settingsUnreadable` is true, so the settings
window explains this.

Error codes: `invalid_settings` (also malformed or duplicate shortcuts), `invalid_argument`,
`unknown_result`, `shortcut_unavailable`, `settings_save_failed`, `autostart_failed`, `window_failed`,
`open_failed` (the OS refused to open or reveal an item, or it no longer exists),
`clipboard_unavailable` (the history database could not be opened at launch), `clipboard_failed`
(reading or changing the history, or writing the clipboard failed, also for a calculator row), `accessibility_required` (macOS: a window command
needs the Accessibility permission; by the time the UI gets it, the core has hidden the panel and
opened the Accessibility notice, so the UI shows nothing of its own), `window_command_failed` (the window could not be arranged; the
message says why), `window_missed` (a window command failed after the panel had closed for it and
the user had moved on to another app, so the panel stayed closed), `script_failed` (a script was
refused or could not start, or a silent script failed or timed out; the message names the script and
says why), `script_missed` (a silent script failed after the panel had been closed or reopened, so
the panel was left alone), `script_running` (that script is still running from an earlier run).
`message` is safe to show; it never contains paths, OS error text or a script's output.

The settings window's own commands (`choose_script_folder`, `choose_excluded_app`,
`open_script_folder`) also use `invalid_argument` (a folder or app that cannot be used) and
`open_failed` (the dialog or the folder could not be shown, or the folder does not exist). The
settings window words the failure by code: for `choose_excluded_app`, `invalid_argument` says the
app couldn't be used, anything else that no app could be chosen.

## Commands (UI → core)

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `get_bootstrap` | – | `Bootstrap` | |
| `search` | `{ request: SearchRequest }` | `SearchResponse` | Panel only (`invalid_argument` from other windows). See _Searching_. |
| `run_result` | `{ id: string, argument?: string \|null }` | `ScriptOutput \|null` | Panel only. `invalid_argument` for a malformed id, an argument that is not a string of at most 1024 characters without control characters, or an argument the result does not take (see `ResultArgument`; a quicklink with `{query}` needs a non-blank one); `unknown_result` for an id that no recent `search` returned or that its provider no longer knows (an app that was removed, a file that is gone, a script no longer in the folder). Runs the result, counts the run for ranking, then hides the panel (except `builtin:clipboard-history` and `builtin:file-search`, which keep it open and send `panel-mode-requested`, and window commands and scripts, which decide themselves). On failure the panel stays open and the error is returned; for window commands see _Window management_, for scripts _Script commands_. Only an output-mode script answers with something other than null. |
| `reveal_result` | `{ id: string }` | – | Panel only. Same id rules as `run_result`; `invalid_argument` for a result that is not `revealable`. Shows the app, file or script selected in Finder (macOS) or Explorer (Windows), then hides the panel. Not counted for ranking. |
| `hide_panel` | – | – | Hides the panel and gives focus back to the previous app. |
| `save_settings` | `{ settings: Settings }` | `Settings` | Settings window only (`invalid_argument` from any other window: the panel has no reason to change the script folder). Validates, re-registers global shortcuts, applies launch at login, persists, emits `settings-changed`. Unchanged shortcuts that failed earlier are only retried and never fail the call, so saving unchanged settings is how the user retries. On a new or changed shortcut that cannot be registered: rejects with `shortcut_unavailable` and leaves the previous settings in force. |
| `open_settings` | – | – | Hides the panel (keeping focus) and shows the settings window. |
| `quit_app` | – | – | |
| `list_input_sources` | – | `InputSource[]` | Settings window only (`invalid_argument` from any other). The input sources the panel can switch to now, in the system's order, at most 200, ids unique and valid for `Settings.inputSource` (others are left out). Read on the main thread; `open_failed` if that does not answer. Always `[]` on other platforms. See _Input source_. |
| `clipboard_list` | `{ request: ClipboardQuery }` | `ClipboardPage` | Panel only. Items whose text or source app name contains the query (trimmed, NFC, case-insensitive), newest first. `clipboard_unavailable` if the database could not be opened. |
| `clipboard_copy` | `{ id: string }` | – | Panel only. See _Copying_. |
| `clipboard_delete` | `{ id: string }` | – | Panel only. Deletes the item from the database. |
| `clipboard_clear` | – | – | Panel or settings window (`invalid_argument` from any other). Deletes every item and compacts the database file (`VACUUM`). Each window asks for confirmation in place first (never `window.confirm`); clearing from the settings window happens at once, not on Save. |
| `set_clipboard_recording` | `{ enabled: boolean }` | `Settings` | Pauses (`false`) or resumes recording. Changes only `clipboard.enabled` (no shortcut or launch-at-login step runs), persists it and emits `settings-changed`; `settings_save_failed` if it cannot be written. While the settings are defaults standing in for an unusable file, it is not persisted (see above). |
| `choose_script_folder` | – | `string \| null` | Settings window only. The core shows the system's folder dialog (attached to the settings window, starting in the folder in use) and answers with the folder picked, or null if cancelled. Nothing is saved: the form puts it in `scripts.folder` and saves it with the rest. A path that is not UTF-8 or breaks the `scripts.folder` rules is refused with `invalid_argument`. |
| `choose_excluded_app` | – | `string \| null` | Settings window only. The core shows the system's file dialog for an app (macOS `.app`, starting in `/Applications`; Windows `.exe`) and answers with what `clipboard.excludedApps` holds for it: macOS the bundle's `CFBundleIdentifier` from `Contents/Info.plist` (read only if it is a regular file of at most 4 MiB, the app index's limit; opened without blocking, so a FIFO swapped in is refused rather than waited on), which must be reverse-DNS characters only (`A-Z a-z 0-9 . -`); Windows the file name, which must end in `.exe` (any characters before it; the UI's check matches line separators too). Either must also fit `excludedApps`. `invalid_argument` otherwise; null if cancelled. The UI accepts an answer that is either form. |
| `open_script_folder` | – | – | Settings window only. Shows the script folder in use (not the form's unsaved one): macOS `open -R <folder>` (selected in its parent's Finder window), Windows `explorer.exe "<folder>"` (passed raw in quotes, since Explorer splits its command line on commas; a path holding `"` is refused, as for reveal), macOS with an argument list. It is never opened with its default handler, since a folder named `….app` would be launched. `open_failed` if it does not exist or cannot be shown. |
| `accessibility_status` | – | `boolean` | Accessibility notice only (`invalid_argument` from any other window). Whether ratelpaw has the Accessibility permission now (`AXIsProcessTrusted`, never prompting); always true on Windows. |
| `open_accessibility_settings` | – | – | Accessibility notice only, and only when the user asks ("Open System Settings"). Asks macOS for Accessibility (`AXIsProcessTrustedWithOptions` with the prompt, which also lists ratelpaw in the pane) and opens System Settings › Privacy & Security › Accessibility (`x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility`); macOS may show its own Accessibility prompt on top. The notice stays open. `open_failed` if System Settings could not be opened, and always on other platforms (no permission is needed there). |
| `close_permission_window` | – | – | Either notice (`permission` or `bookmark-access`; `invalid_argument` from any other window). Closes the notice that asks. |
| `bookmark_access_status` | – | `boolean` | Bookmark access notice only (`invalid_argument` from any other window). Reads the installed browsers' bookmark files again now (see _Bookmarks_) and answers whether none was refused; when they can be read, the bookmarks are searchable at once. Always true on Windows. `open_failed` if the check itself failed. |
| `open_full_disk_access_settings` | – | – | Bookmark access notice only, and only when the user asks ("Open System Settings"). Opens System Settings › Privacy & Security › Full Disk Access (`x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles`); macOS has no prompt for it. The notice stays open. `open_failed` if System Settings could not be opened, and always on other platforms. |
| `restart_app` | – | – | Bookmark access notice only, and only when the user asks ("Restart RatelPaw"). Restarts the app like `builtin:restart`. |

The dialogs run in the core (`tauri-plugin-dialog`'s Rust API). No capability grants the plugin's
own commands, so the web UI cannot open a dialog or browse the disk itself; it only receives the one
folder or app the user picked. One dialog is open at a time; asking for another meanwhile answers
null. The turn ends as soon as the dialog closes, before the picked app is read. The dialog plugin
also replaces `window.alert`, `confirm` and `prompt` in the web views, so the UI never calls them
(a unit test checks `src/`).

Clipboard ids follow the same rule as result ids: `invalid_argument` for anything that is not a
string of 1–19 digits without a leading zero; `unknown_result` for an id that no recent
`clipboard_list` returned (about the last 2000) or whose item has been deleted or expired since.
Ids are never reused, so an id the UI still shows cannot name other content.

The UI drops a `search` answer when a newer `search` was sent meanwhile. Until the rows for the
current query arrive, the previous rows stay on screen (they are cleared when the panel reopens), but
`Enter`, `⌘Enter` and the quick-run keys never run them: the request waits and runs against the new
rows. It is dropped if the search fails, the query changes or the panel reopens before they arrive.

An incomplete answer (`complete: false`) still answers its query. The row a key aims at (the selected
row for `Enter`, `⌘Enter` and `Tab`, the numbered row for a quick-run key) is taken when the key is
pressed, while this query's rows are on screen:

- (a) If it is a web search item (kind `web`), that item runs at once, even while more rows are
  coming: the user sees what it searches and in which browser. It is never queued, and rows that
  arrive later never run in its place. This holds for the default browser's item selected because
  nothing else was found, a browser moved to with the arrow keys or the pointer, and a quick-run key
  on a web search item.
- (b) Any other row runs at once: the user is aiming at what they see.
- If the answer has no rows other than web search items and the key aims at no row (a quick-run key
  past the last row), the request waits like one pressed before the rows.
- An auto-repeated key (`KeyboardEvent.repeat`, a held-down key) never runs anything: `Enter`,
  `⌘Enter` and the quick-run keys act on their first press only, in every panel mode.

A request that waited for the answer (pressed before any row of the query was on screen: the screen
still showed an older query's rows, or none) is queued. It runs when the answer is complete, because
a late file may become the best match. Web search items do not count as rows for deciding this (they
are offered for any typed text), so an answer with only web search items is waited on like one with
no rows. A queued request aims at the settled rows: a quick-run key at its numbered row; `Enter`,
`⌘Enter` and `Tab` at the first row (the best match), or, if the user chose a row of this query
(see below), at that row wherever late rows moved it. It never aims at an index into older rows: a
move (arrow keys or the pointer; the pointer counts only when its screen position changed, so the
mousemove browsers send when the list scrolls under a resting pointer is not a move. The first event
inside the list after the pointer enters it, or after the panel opens, only records the position, so
entering the list in one step selects nothing until the pointer moves again) made while
older rows are on screen moves only the highlight. It
chooses nothing, and when the first rows of the new query arrive the first row is selected. A move
on this query's rows is a choice: late rows keep it selected, and it drops a queued request (the
user will press again on what they chose).

- (c) A queued request **never runs a web search item**: the user has not seen it, so what they typed
  is not sent anywhere unseen. If it aims at one (including through the fallback below), it is dropped
  and the default browser's item is selected, so the next `Enter` searches. If it aims at another row,
  that row runs.

If rows other than web search items are in but the answer is still incomplete 1.6 s after the key
press, a queued request runs against those rows. With no such rows the UI then sends the same `search`
once more (an announcement may have been lost or have overtaken its answer); if that answer is still
incomplete 1 s later, the UI treats it as complete and settles the request against its rows by the
rules above (with only web search items, that drops it and selects the default browser's item; with
web search off and no rows, it shows "No results" and drops the request). If no answer
arrives at all, the request is dropped 1 s after that, so a request never waits longer than about
3.6 s. More typing, a reopened panel or a failed
search drops it.

The 1.6 s starts at the key press, the core's 1.5 s Spotlight wait (below) when the search started,
which is never later. So by the time the UI acts, the core has normally completed the answer and
announced it; the 0.1 s margin covers IPC and rendering. The repeat search above covers the rest.

When the core sends `search-updated` for the query on screen, the UI sends the same `search` again and
replaces the rows. The event may overtake the answer it belongs to: the UI remembers it (per query, for
the current opening) and searches again as soon as that incomplete answer arrives. The UI decides from
what it has received, not from what it has rendered, so an event between an answer and its rendering
is not lost. The selected row stays selected wherever it moved; if it is no longer among the
rows, the first row is selected. A web search item counts as selected only if the user moved to it
(arrow keys or the pointer) on this query's rows; one that was selected because it was the first row yields
to the new first row. `search-updated` for any other query, or after the answer is
complete, is ignored.

### Searching

- `SearchRequest.scope` picks the providers: `"apps"` asks every provider but files (built-in
  commands, window commands, apps, settings panes, scripts, quicklinks, translation, calculator, web address, browser bookmarks, web search), `"files"` only files (see
  _Files_). Everything below holds for both; file mode simply has no other rows, no web search
  items and no leading group. Only file search answers late, so only `"files"` answers are ever
  incomplete. Both scopes share the `sequence` count and the remembered ids.
- The query is trimmed, compared in Unicode NFC (macOS file names are often NFD) and case-insensitively.
  An empty query lists the built-in commands only.
- Matching ranks an exact name over a prefix, a word prefix, a substring and scattered letters. It
  also understands Korean input: initial consonants (`ㅋㄹ` → 크롬, `ㄱㅅㄱ` → 계산기), a syllable still
  being composed (`계사` → 계산기), and text typed with the other keyboard layout, converted between
  the 2-set (두벌식) layout and QWERTY in both directions (`ㅊㅗㄱㅐㅡㄷ` or `초개ㅡㄷ` → Chrome,
  `rPtksrl` → 계산기). A converted reading ranks a little below the same literal match.
- Results the user ran before rank higher among results that match equally well: each run raises a
  result's boost (always below 150 points, less than the 200-point gap between two match levels),
  which halves every 14 days without use. Usage never lifts a weaker match over a better one: for
  `safari`, Safari (exact) stays above a much-used Safari Technology Preview (prefix). Counts are kept per
  result id in `usage.json` in the app data directory (at most 2000 ids; nothing about the query).
- Rows are ordered by match level first, then apps before every other kind within a level, then
  score plus usage. The levels, best first, by the score without usage: the calculator (1151, above
  an exact title with the largest boost); exact (901–1150: 1000, 950 in the other layout, and 999
  for a quicklink or translation called by its keyword and a web address); prefix (701–900); word
  prefix (501–700); substring (301–500); scattered letters (below 301). Each level spans 99 points
  under its match, so it holds the other-layout reading (−50) and a bookmark's title, folder and URL
  steps (see _Bookmarks_), and usage never moves a row to another level. So among rows that match
  equally well an app always comes first, however often the others were run; a better match of
  another kind still comes before it. Files and folders (file mode) are not split into levels:
  their scores are halved, so they rank by score plus usage alone.
- Apps first: the first rows in that order (at most as many as fit) are taken, whatever
  their kind. When many apps match at one level (one letter, say), they can fill the list and
  leave out rows of other kinds at that level and below; a row that matches better is never left
  out for them. Among them, when an app matches at least the start of its name or of a word in it
  (word prefix or better, also when typed with the other keyboard layout; usage does not count toward this), a leading group comes before the
  rest: those apps, any row whose title or keyword is exactly what was typed (in either layout), a quicklink
  filled in by its keyword (`g rust`, see _Quicklinks_), the translation row (`tr hello`, see
  _Translation_), the calculator row (see _Calculator_) and the web address row (see _Website_); the
  user named the last five. Bookmarks
  never join the group, not even with an exact title (see _Bookmarks_). Inside the
  group, and among the rest, the order above stays. An app that only matches inside
  a word or by scattered letters (`quit` in QuickTime Player) does not lead: it stays at its match
  level, above the other rows of that level (`creen` puts Screenshot above the screen saver
  command, both found inside a word) and below every better match. So `sc` puts Screenshot above the screen saver command, `quit` keeps Quit RatelPaw (its
  keyword) first, `settings` lists Open RatelPaw settings (keyword) then System Settings (a word)
  then rows that merely start with the text, and many apps matching one letter never push out a
  command that matches better. An empty query finds no app, so the list of built-in commands is
  unchanged.
- A run counts for ranking under its result id, except the translation, calculator and web address
  rows' (their keys come from the typed text, which must not end up in `usage.json`).
- Web search items (provider `web`) are not ranked: they follow every other row, in their own
  order, and get no usage boost. The other rows are cut so that the answer stays at 50 in all.
- Every provider runs at once on its own thread with a time budget. A provider that misses it is left
  out of the answer; Spotlight (budget 100 ms) may keep searching for up to 1.5 s. When it finishes,
  fails or runs out of time, the core sends `search-updated` and serves its rows (possibly none) to
  the repeated `search` from memory, so that answer is complete. Answers kept this way are forgotten
  after 30 s and whenever the panel opens. The empty answer kept after a failure or timeout serves
  one repeated `search` only; the next one asks Spotlight again.
- The core keeps the largest `sequence` it has seen. A search with a smaller sequence is cancelled
  (its slow work stops, no `search-updated` for it), whatever order the calls reach the core in; a
  search with an equal or larger one is not. The count restarts at 0 whenever the panel opens; a
  panel page reloaded without the panel reopening starts from its own load time, above the old
  count, so its searches are not cancelled either.
- The core remembers the ids of its recent answers (about the last 2000), including answers that were
  superseded, since the UI may still show them. `run_result` and `reveal_result` accept nothing else,
  so the UI cannot run a path or command it made up.

## Events (core → UI)

| Event | Payload | Target |
| --- | --- | --- |
| `settings-changed` | `Settings` | all windows |
| `panel-shown` | `PanelModePayload` | the panel |
| `panel-mode-requested` | `PanelModePayload` | the panel |
| `search-updated` | `SearchUpdated` | the panel |
| `window-command-failed` | `IpcError` | the panel |

## Built-in results (provider `builtin`)

| Id | Title (en / ko) | Runs |
| --- | --- | --- |
| `builtin:open-settings` | Open RatelPaw settings / RatelPaw 설정 열기 | shows the settings window |
| `builtin:restart` | Restart RatelPaw / RatelPaw 다시 시작 | restarts the app |
| `builtin:quit` | Quit RatelPaw / RatelPaw 종료 | quits the app |
| `builtin:clipboard-history` | Clipboard history / 클립보드 기록 | switches the panel to clipboard history (the panel stays open) |
| `builtin:file-search` | Search files / 파일 검색 (subtitle "Find files by name" / "이름으로 파일 찾기"; keywords files, find, documents, 파일, 찾기, 문서) | switches the panel to file mode (the panel stays open); the way into file mode when the `fileSearch` shortcut is empty or unavailable |
| `builtin:screen-saver` | Start screen saver / 화면 보호기 시작 | first checks that a screen saver exists (macOS: `ScreenSaverEngine.app`; Windows: `SCRNSAVE.EXE` under `HKCU\Control Panel\Desktop` or its policy key) and otherwise fails with `open_failed` while the panel stays open; then hides the panel giving the previous app the focus back, and starts the screen saver after 500 ms, so releasing Enter does not end it (macOS: `/usr/bin/open -a /System/Library/CoreServices/ScreenSaverEngine.app`; Windows: `WM_SYSCOMMAND` / `SC_SCREENSAVE` to the desktop window). A failure by then is only logged |

Each one is found by its title in either language and by a few keywords (`settings`, `설정`, `quit`,
`종료`, `screen saver`, `화면 보호기`, …). An empty query lists all of them.

## Window commands (provider `window`)

| Id | Title (en / ko) |
| --- | --- |
| `window:left-half` | Left Half / 왼쪽 절반 |
| `window:right-half` | Right Half / 오른쪽 절반 |
| `window:top-half` | Top Half / 위쪽 절반 |
| `window:bottom-half` | Bottom Half / 아래쪽 절반 |
| `window:maximize` | Maximize Window / 창 최대화 |
| `window:center` | Center Window / 창 가운데로 |
| `window:next-display` | Move to Next Display / 다음 디스플레이로 이동 |
| `window:previous-display` | Move to Previous Display / 이전 디스플레이로 이동 |
| `window:top-left-quarter` | Top Left Quarter / 왼쪽 위 1/4 |
| `window:top-right-quarter` | Top Right Quarter / 오른쪽 위 1/4 |
| `window:bottom-left-quarter` | Bottom Left Quarter / 왼쪽 아래 1/4 |
| `window:bottom-right-quarter` | Bottom Right Quarter / 오른쪽 아래 1/4 |
| `window:first-third` | First Third / 첫 1/3 |
| `window:center-third` | Center Third / 가운데 1/3 |
| `window:last-third` | Last Third / 마지막 1/3 |
| `window:first-two-thirds` | First Two Thirds / 첫 2/3 |
| `window:last-two-thirds` | Last Two Thirds / 마지막 2/3 |

Kind `command`, subtitle "Window management" / "창 관리", not revealable. Found by their titles in
either language, a few keywords (`left`, `왼쪽`, `maximize`, `모니터`, `quarter`, `1/4`, `third`,
`1/3`, `2/3`, …) and `window` / `창`, which lists all of them. An empty query does not list them. Running one is described under _Window
management_.

## Apps (provider `app`)

Id `app:<absolute path>`. Running opens the app (macOS `open <path>` with an argument list; Windows
`ShellExecuteW` "open" on the shortcut). Revealable.

- macOS: `.app` bundles in `/Applications`, `/System/Applications` and `~/Applications`, up to three
  folder levels deep (so `Utilities` and vendor folders are included), without entering bundles or
  following folder links, and the system's own apps in `/System/Library/CoreServices` the same way
  (Finder, Dock, Installer, Archive Utility, ...; search only, not browser detection). The title is the name Spotlight shows in the user's language
  (`kMDItemDisplayName`, e.g. 계산기), falling back to Finder's display name; the bundle file name,
  `CFBundleDisplayName`/`CFBundleName` and the English and Korean names from `InfoPlist.loctable` or
  `en`/`ko.lproj/InfoPlist.strings` also find it. Icons are rendered with `NSWorkspace` as 64×64 PNG
  the first time the panel asks for them and cached in `<app cache>/icons/<id>.png`; the id changes
  when the app's `Info.plist` changes.
- Windows: `.lnk` shortcuts in the Start Menu `Programs` folders of `%ProgramData%` and `%APPDATA%`,
  named like the shortcut file. A shortcut at the same place under `Programs` in both menus is listed
  once (the shared one); shortcuts that only share a name are all listed. No icons yet (`icon` is
  null).

### Icon scheme

`ratelpaw-icon://localhost/<id>` (`http://ratelpaw-icon.localhost/<id>` on Windows) answers `200
image/png` for an `<id>` (16 lower-case hex digits) of an indexed app or of a browser web search
or bookmarks found, and `404` for anything else; it never reads a path from the URL. The panel's CSP allows images from this scheme and the clipboard
thumbnail scheme only (besides `self` and `data:`).

## Files (provider `file`)

Searched only in the panel's file mode (`SearchRequest.scope` `"files"`, opened by the `fileSearch`
shortcut or `builtin:file-search`); the launcher lists no files. Id `file:<absolute path>`. Looked up only from 2 characters on; better matches come first (the match levels of
_Searching_), and among equal matches shallower paths come first. At most 30
per query. Running opens the file with its default app; revealable. Hidden items, the insides of app
bundles and `node_modules`/`__pycache__` folders are left out. A directory (following symbolic
links) has kind `folder` and everything else kind `file`; a macOS package (`.pages`, `.rtfd`,
`.key` and the like, as `NSWorkspace` reports, also through a link) opens as one document, so it
is a `file`, and so is a path whose metadata cannot be read. Only the rows returned are checked. The panel lists files
and folders under one heading.

- macOS: Spotlight (`MDQuery`, in-process; no `mdfind` process or shell) for names containing the
  query text literally (case-insensitive). Initial consonants and keyboard-layout readings are not
  sent to Spotlight, so `ㄱㅅㄱ` or `rPtksrl` find no files. It searches the
  visible folders in the home folder except `~/Library`, plus iCloud Drive; files directly in `~`
  itself are not searched. The query text is escaped for Spotlight's query language. It stops after
  1000 matches, after 1.2 s, or as soon as a newer search starts.
- Windows: an index of Desktop, Documents and Downloads, up to four folder levels and 20,000 files,
  built at launch and refreshed with the app index. Files deeper or past the limit are not found.
  Every indexed name is matched like apps (initials and layout readings included), and the best
  matches are kept. Only files are indexed, so no folders are found there.

## Keyboard (panel)

Keys are matched by physical key (`KeyboardEvent.code`), so they work with Korean input on.

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move the selection (wraps around) |
| `Enter` | Run the selected result |
| `⌘1`–`⌘9` (macOS), `Ctrl+1`–`9` or `Alt+1`–`9` (Windows) | Run the n-th result |
| `⌘Enter` (macOS), `Ctrl+Enter` or `Alt+Enter` (Windows) | Show the selected app, file or script in Finder/Explorer (`reveal_result`); nothing for commands. The footer shows the key while the selected row is revealable. |
| `Tab` | Type the selected result's argument (a script with `@ratelpaw.argument`, a quicklink with `{query}`), when the selected row answers the current query and takes one; the footer then shows the key. Otherwise `Tab` and `Shift+Tab` are left to the browser and move the focus, except that `Tab` while the rows for a typed (non-empty) query are still loading waits for them, like `Enter`, and then types the argument of the row it means if that row takes one. |
| `Esc` | Hide the panel (`hide_panel`) |

File mode uses the same keys (files take no argument, so `Tab` only moves the focus there).

`Enter` on a result whose argument is `required` and has no `value` also opens the argument field
instead of running it. A result with a `value` (`g rust`) runs with it at once.

In the argument field the search field shows the result's title in front and its placeholder;
the list shows only that result. `Enter` runs it with the text typed (a `required` argument that is
blank shows a notice instead); `Esc`, `Shift+Tab` or `⌫` on an empty field go back to the search as
it was. `Tab` does nothing there. The field follows the IME rules above. The row shows the text
being typed as its argument. An empty optional argument is sent as `null`.

While a script's output is shown (in place of the list), `Esc` and `Enter` go back to the list
(an `Enter` within 300 ms of an output arriving from the run is ignored, so a double press of the
`Enter` that ran the script does not close its output; an output shown later from the waiting
outputs below gets no such guard),
`⌘Enter` (macOS) or `Ctrl+Enter`/`Alt+Enter` (Windows) copies the output (as does the Copy button),
`↑`/`↓`, the quick-run keys and `Shift+Tab` do nothing (the list is hidden), `Tab` moves the focus
to the Copy button, and typing searches again.

Output that cannot be shown when it arrives waits: the panel was closed or reopened (`deferred`),
it shows clipboard history, another output is on screen, or the user is typing another result's
argument. Waiting outputs are shown one at a time, oldest first, whenever the launcher can show
one again: when it opens, when it comes back from clipboard history, and when the output view or
argument field closes. At most 5 wait; past that the oldest is dropped.

Results update on every input event, including while an IME is composing, so Hangul narrows the list
before a syllable is committed. While Hangul is being composed the keys above still work; `Enter` runs
the selection once the IME has committed the syllable. It is judged by the screen when it was pressed:
if the rows on screen then did not answer the query, or have been replaced since, it is a queued
request (see _Commands_, rule (c)), so it never runs a web search item that arrived after the press. A plain `Enter` that follows within 300 ms
(WebView2 sends the committing `Enter` twice) is ignored once, so the result runs once. A pending
`Enter` is forgotten when a new composition starts or the input loses focus, so a composition that
never ends cannot block later `Enter`s. While another IME (for example Japanese) is
composing, every key belongs to the IME.

The settings window records shortcuts the same way, so a shortcut recorded with Korean input on is the
same as one recorded with English input.

## Script commands (provider `script`)

Id `script:<file name>`. Kind `script`, subtitle the script's description or "Script" / "스크립트",
revealable (shows the file). Found by title, keywords and file name; an empty query does not list
them. The `argument` is `{ placeholder, required: false, value: null }` for a script that declares
one, else null.

### Folder and index

- One folder: `Settings.scripts.folder`, or by default `scripts` in the app data directory (macOS
  `~/Library/Application Support/dev.harry.ratelpaw/scripts`, Windows
  `%APPDATA%\dev.harry.ratelpaw\scripts`). The default folder is created at launch, readable and
  writable by the user only (0700 on macOS), so the user has a place to put scripts that already
  passes the permission rule below; ratelpaw already keeps its data next to it. A folder the user
  chose is never created: if it is missing, there are simply no scripts.
- Only the folder's own entries are scripts (no subfolders), hidden entries left out; the first 200
  by title are listed. On Windows only `.ps1`, `.bat`, `.cmd`, `.py`, `.js`, `.mjs` and `.cjs`
  files count.
- A scan is asked for every time the panel opens, at launch, and when the folder changes in the
  settings. One scan runs at a time; a request that arrives during a scan makes it scan once more.
  A scan first compares the folder's fingerprint (its own and each entry's change time, size and
  mode, and for a link those of its target and of every folder between the target and the script
  folder; on Windows the change time comes from `FILE_BASIC_INFO`) with the last one and reads no header when nothing changed. The UI's
  ids come only from the index: the core finds the file by name in it and never takes a path from
  the UI.
- Headers are read through a handle opened without following a link and without blocking (a FIFO
  is not read), checked again on the handle: a regular file the user owns that others cannot
  write. Entries that are refused (a link out of the folder, writable by others, a link through a
  folder writable by others) are left out of the index without reading them; the log says which,
  once, and `Bootstrap.scriptsLeftOut` names them with the reason for the settings window. A script that only lacks `chmod +x` is
  listed, so running it explains what to do.
- A script folder inside Downloads, a shared folder or a synced folder (see
  `Bootstrap.scriptFolderShared`) is logged and flagged; it still works. Files a sync service
  brings from other devices or shared folders could become commands.

### Header

Comment lines among the first 40 lines (of the first 8 KB) of the file; `#`, `//`, `--`, `::`,
`REM` and `@REM` start a comment. A UTF-8 byte order mark and CRLF line ends are fine; other bytes
are decoded lossily. A file without `@ratelpaw.title` is not a script command.

| Field | Value |
| --- | --- |
| `@ratelpaw.title` | Required; up to 100 characters (control characters dropped, longer cut) |
| `@ratelpaw.description` | Up to 200 characters; the subtitle |
| `@ratelpaw.mode` | `output` (the default, also for an unknown value) or `silent` |
| `@ratelpaw.argument` | The script takes one optional argument; the value is its placeholder (up to 60 characters, "Argument" if empty) |
| `@ratelpaw.keywords` | Up to 10 words of up to 32 characters, separated by commas or spaces |
| `@ratelpaw.timeout` | Whole seconds (a trailing `s` is allowed), 1–300; default 30, more than 300 is 300, anything else 30 |

The first occurrence of a field wins; unknown fields are ignored.

### Running

- Checked again right before every run, on the file as it is then:
  - A symbolic link in the folder is followed only if its target is inside the folder; otherwise it
    is not a script (left out of the index, refused if it changed since). The folder is the one
    place the user chose to trust; a link out of it would let anything able to write there point
    ratelpaw at any file.
  - macOS: the folder, every folder between it and a link's target, and the script must belong to
    the user (or root) and not be writable by group or others. Whoever can change a script or the
    folder decides what runs as the user at the next Enter, so ratelpaw refuses ("…can be changed by
    other users…chmod go-w").
  - macOS: every folder above the script folder up to `/` must belong to the user or root and not be
    writable by group or others, unless it is sticky (`/tmp`), as OpenSSH's `StrictModes`: whoever
    can rename a folder above could swap the script folder.
  - Windows: the script folder must be inside the user's profile folder (`%USERPROFILE%`), whose
    access list by default lets only the user, `SYSTEM` and Administrators write ("ratelpaw runs
    scripts only from a folder inside your user folder…"). Reading each folder's access list is left
    for a later version.
  - Consequences: on macOS any folder whose owners or permissions fail these rules is refused, which
    can include folders on some external disks (there is no file-system-specific check), and on
    Windows any folder outside the user's profile is refused, including other drives and network
    shares. Neither can be allowed in this version.
  - What remains is the moment between the last check and the system opening the file to run it.
  - macOS: the file must be executable ("…isn't executable. Make it executable with chmod +x.").
- Started with an argument list, never a shell command line; the working folder is the script
  folder; standard input is empty; the argument (if any) is the one argument.
  - macOS: the script itself is executed, so the system follows its `#!` line.
  - Windows: `.ps1` with `System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile
    -NonInteractive -ExecutionPolicy Bypass -File <script> [argument]` (Bypass applies to this one
    process only); `.bat`/`.cmd` as the program, which Rust runs as `cmd.exe /e:ON /v:OFF /d /c` with
    its own escaping for `cmd`; on top of that an argument holding `" % ! ^ & | < > ( )` is refused
    for batch files ("Batch files can't receive …"), since `cmd` parses its command line unlike any
    other program, and so is a batch file whose path holds `%`; `.py` with the Python launcher
    `py.exe` (which honours `#!`; plain `python` may be a Store stub that opens the Microsoft Store),
    taken from the Windows folder or `%LOCALAPPDATA%\Programs\Python\Launcher` when it is there, else
    `py` from `PATH`; `.js`/`.mjs`/`.cjs` with `node` from `PATH`. No console window. PowerShell
    binds an argument starting with `-` to the script's parameter of that name, as on its own
    command line; scripts that take free text should read `$args`.
  - The script inherits ratelpaw's environment (`PATH`, `HOME`, locale), as a script started from a
    terminal would; started from the Dock or Finder, `PATH` is the system's short default, so
    `#!/usr/bin/env node` may not find a `node` installed elsewhere. No variable is added or removed.
  - No other open file of ratelpaw's reaches the script: macOS marks every descriptor above standard
    error close-on-exec just before the script starts; Windows passes only inheritable handles,
    which ratelpaw never creates.
- Time limit: the header's (default 30 s, at most 300 s). The script runs in its own process tree
  (macOS a new process group; Windows a Job Object the process joins before it runs) and the whole
  tree is killed when time is up. Processes that leave the tree themselves (`setsid`, a job
  breakaway) are not reached. A script that ends on its own just as time is up counts as ended,
  not timed out. Processes a script leaves running when it ends normally are left alone; output is
  read for up to 0.3 s more. If they still hold the output then, a reading thread stays until they
  close it (dropping what it reads) and the log says so, with the script's file name.
- Scripts keep running if ratelpaw quits while they run; nothing kills them on exit.
- Output: stdout and stderr through one pipe (in the order written); the first 64 KB are kept,
  the rest is read and dropped. A UTF-8 character the cut splits is dropped whole.
- One run per script at a time: running it again while it runs fails with `script_running`. Other
  results and other scripts can run meanwhile; the panel's footer shows "Running “…”…".
- Output mode: the answer is `ScriptOutput` and the panel stays open; the UI shows the output, its
  exit code (or the time limit, or a signal) and a Copy button. Silent mode: success hides the panel
  and gives the previous app the focus back; a failure or timeout fails with `script_failed`
  ("“…” failed with exit code 2.", "“…” was stopped after 30 seconds.") and the panel stays open.
- If the panel was closed or reopened while the script ran, the core leaves it alone: output comes
  back `deferred` and the UI shows it the next time the launcher opens; a silent failure comes back
  as `script_missed` and the UI tells it at the next opening.
- The log gets the script's file name and its exit code (or that it timed out or could not start)
  only, never its output or argument. File names in the log have control, format, line and
  paragraph separator characters spelled out (`\u{000a}`, the same set as
  `Bootstrap.scriptsLeftOut`), so a name cannot start a new log line or reorder the text.

## Quicklinks (provider `quicklink`)

Id `quicklink:<Quicklink.id>`. Kind `quicklink`, subtitle the URL template, not revealable. Found by
name and keyword; an empty query does not list them. A link with `{query}` has `argument: {
placeholder: "Query" / "검색어", required: true, value }`; one without has none.

- `<keyword> <query>` (the keyword in any case, a space, then anything) offers that keyword's link
  with `value` set to the rest of the query as typed, ranked just below an exact title match, so a
  command, app or file named exactly what was typed stays first (usage still lifts what the user
  runs often). When the query also finds an app that leads, the filled-in link stays in the
  leading group with it (see _Searching_). `Enter` opens it at once. Links without `{query}`, and a query holding a control
  character (a tab), have no such form.
- Opening: `{query}` is replaced by the argument encoded as a URL component (as JavaScript's
  `encodeURIComponent`: everything but letters, digits and `-_.!~*'()` becomes `%XX` of its UTF-8
  bytes, so a space is `%20`), the result is parsed again and must still be an `http`, `https` or
  `mailto` URL (with a host for web links) leading to the same scheme, user, host and port as the
  template does; a query of `.` or `..` is refused where `{query}` is in a web link's path, since the
  parser would resolve it away (a `mailto:` address is not a path: `mailto:{query}` with `.` opens
  `mailto:.`). Then it is handed to the system: macOS `open -u <url>` with
  an argument list, Windows `ShellExecuteW` "open". The browser or mail app takes the focus. A link
  without `{query}` opens as it is.
- Schemes: only `http`, `https` and `mailto`, written out at the start of the template, so the
  query can never choose one. Other schemes (`file:`, `javascript:`, app schemes) are refused when
  the settings are validated: a custom scheme hands the text to whatever app registered it, which
  can start local actions. Allowing chosen ones explicitly is left for later.
- There is no default quicklink. Opening a quicklink, running a web search item (see _Web
  search_) and running a translation row (see _Translation_: the text goes to the site chosen in
  `Settings.translator` and is not stored) are the app's only network use, and only the user
  starts them: nothing is sent while typing.
- The settings window lists the quicklinks and can add, edit, remove and reorder them (the order
  is the order of `Settings.quicklinks`). Edits are checked against the rules above before they
  reach the list and are saved with the rest of the form.

## Web search (provider `web`)

For every typed query (not empty once trimmed) the answer ends with web search items, after every
other row, unless `Settings.webSearch.engine` is `off`. Kind `web`, not revealable, no argument,
subtitle the engine's name ("Google", "Naver", "DuckDuckGo", "Bing", or a custom template's host).
They take part in `↑`/`↓` and the quick-run keys like any row. When nothing else matches they are
the only rows, so the first (the default browser's) is selected and `Enter` runs it; otherwise the
top result stays selected. An empty query has none. A key aimed at a web search item on screen runs
it at once, and a request queued before the rows were on screen never runs one (see _Commands_,
rules (a) to (c) after `search`).

- Items, at most 9: first the default browser's, titled `Search “{query}” · {Browser}` /
  `“{query}” 검색 · {Browser}` with that browser's icon; then one for each other installed browser,
  the one last used through web search first (by when it was last run), browsers never used this
  way after them by name (ignoring case). `{query}` is the query trimmed and in NFC, as typed.
  `{Browser}` is the browser's name without control characters, format characters (such as bidi
  overrides and zero-width characters) or line and paragraph separators (the same set the script
  folder spells out in the log), at most 64 characters; a browser whose name is left empty, or whose
  id holds any of them, is not listed.
- If the default browser cannot be determined, the first item is `Search “{query}” · Default
  browser` / `“{query}” 검색 · 기본 브라우저` without an icon, which opens the URL like a quicklink
  (macOS `open -u`, Windows `ShellExecuteW`); the other browsers follow. Other platforms have no
  browsers and no items.
- The URL: the engine's template with `{query}` replaced by the query, encoded and checked exactly as
  a quicklink's (see _Quicklinks_). Templates: Google `https://www.google.com/search?q={query}`, Naver
  `https://search.naver.com/search.naver?query={query}`, DuckDuckGo `https://duckduckgo.com/?q={query}`,
  Bing `https://www.bing.com/search?q={query}`. A custom template follows the quicklink rules, starts
  with `http://` or `https://` (no `mailto:`) and must contain `{query}`; `save_settings` refuses
  anything else with `invalid_settings`.
- Id `web:<key>`, `<key>` 16 lower-case hex digits: a hash of the URL and the browser. The core
  builds the URL when it answers the search and binds it to the key (for as many keys as it
  remembers issued ids), so running the item opens exactly the URL it was shown for, in that browser,
  even if the settings or the query changed since; the UI never sends a URL or a query. The same text
  searched again gets the same ids, so a selected item stays selected when late rows arrive.
- Running one opens the URL in its browser (macOS `/usr/bin/open -a <app> <url>` with an argument
  list, from `/`, where `<app>` is the absolute path of the exact `.app` bundle found, which must
  still exist; the bundle id only keys the usage entry; Windows the browser's executable with the URL as its one argument), then
  hides the panel and leaves the focus with the browser. `open_failed` if the browser cannot be
  started. The run is counted for the browser (`usage.json` entry `web:browser/<id>`, which only
  orders the items), never for the item or the query.
- Browsers are found when the app index is built (at launch, and when the panel opens if the index is
  older than 60 seconds), at most 16:
  - macOS: Launch Services' apps for `https` URLs (`NSWorkspace.URLsForApplicationsToOpenURL:`) and
    the default one (`URLForApplicationToOpenURL:`), named and drawn like indexed apps. An app counts
    as a browser if its `Info.plist` declares the `http` and `https` URL schemes and an HTML document
    type (`public.html`, or the `html`/`htm` extension); apps known to declare that without being
    browsers (iTerm2), ratelpaw itself, and apps inside a hidden folder or a `Library/Caches` folder
    (test tools' browser builds) are left out, and so is any app not installed in an Applications
    folder (`/Applications`, `/System/Applications`, `~/Applications`, each with subfolders, or
    `/System/Volumes/Preboot/Cryptexes/App/System/Applications`, where Safari lives since macOS 13):
    a copy on a mounted disk (`/Volumes/…`), in `~/Downloads` or elsewhere is not listed. The default
    browser is always kept, wherever it is. Copies with the same bundle id are listed once.
  - Windows: `SOFTWARE\Clients\StartMenuInternet\*` in `HKEY_CURRENT_USER`, then
    `HKEY_LOCAL_MACHINE` (a key in both once): the name is the key's default value, the executable
    is read from `shell\open\command`: the quoted path, or unquoted up to the first `.exe` followed by
    whitespace or the end. It must be a `.exe` on a drive (`C:\…`). A network share (`\\server\…`,
    including `\\?\` and `\\.\` paths) is refused at discovery and again at launch, and so is a drive
    letter mapped to a network share (at launch). The default
    is the `ProgId` of `HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoiceLatest`
    (newer Windows 11 builds), else the `ProgId` value of its `ProgId` subkey, else that of
    `…\https\UserChoice`,
    matched against each browser's `Capabilities\URLAssociations\https`, else against the
    executable of that ProgId's own `shell\open\command`. No icons yet.

## Translation (provider `translate`)

`tr <text>` or `번역 <text>` (also `ㅅㄱ <text>`: `tr` typed with the Korean layout on) in the
launcher offers one row, kind `translate`, under the heading "Translate" / "번역": title
"Translate: <text>" / "번역: <text>", subtitle the site and the direction, e.g. "Google 번역 · 한국어 →
영어" or "Google Translate · Detect language → Korean". The keyword is compared case-insensitively
and must be followed by whitespace and some text (without control characters); the keyword alone
offers nothing. The query limit (256 characters) bounds the text. The row leads like a quicklink
filled in by its keyword (see _Searching_), and running it is not counted for ranking.

- Direction: text holding Hangul is translated into English, anything else into Korean. Google and
  Papago are told to detect the source (`auto`); the DeepL link names one, so it is guessed: `ko`
  for Hangul, `en` otherwise (other languages then rely on DeepL correcting it). The subtitle names
  Korean as the source for Hangul text even where the site detects it.
- URLs, with the text percent-encoded as a URL component (like `encodeURIComponent`: a space is
  `%20`, and `/`, `#`, `&`, `?`, `=` are encoded, so they stay part of the text, also in DeepL's
  fragment):
  - Google: `https://translate.google.com/?sl=auto&tl=<en|ko>&text=<text>&op=translate`
  - Papago: `https://papago.naver.com/?sk=auto&tk=<en|ko>&st=<text>`
  - DeepL: `https://www.deepl.com/translator#<ko|en>/<en|ko>/<text>`
- As with web search, the URL is built when the row is shown and bound to its key (a hash of the
  URL); running it opens exactly that URL with the system's default browser (checked again as an
  `http`/`https` link first), whatever the settings are by then. Nothing is sent before the row is
  run.
- A user's quicklink keeps its keyword: when a quicklink with `{query}` has the keyword typed
  (compared like quicklink keywords), no translation row is offered and the quicklink, filled in by its keyword, is the one that runs. A
  quicklink without `{query}` does not take a keyword this way. Quicklink keywords are matched
  without layout conversion, so a link named `tr` does not take `ㅅㄱ`, which still translates.

## Calculator (provider `calc`)

Arithmetic typed in the launcher offers one row, kind `calculator`, under the heading "Calculator" /
"계산기": title the result with commas between groups of three digits (`521,570`), subtitle the
query as typed (trimmed, e.g. `770000-173430-75000`). Its score is above an exact title with the
largest usage boost, and it joins the leading group (see _Searching_), so it comes first.

- Understood: `+`, `-`, `*` or `×`, `/` or `÷`, `%` (remainder, with the sign of the dividend; exact
  for whole numbers, while with decimals it can show binary floating-point error: `1%0.1` → `0.1`), `^`
  (power, right-associative and binding tighter than a sign: `-2^2` is -4, `2^3^2` is 512),
  parentheses, a leading `-` or `+` (also after an operator: `2*-3`), decimals (`.5`, `1.25`, not
  `1.`) and whitespace anywhere. A number may group its whole part with commas: one to three digits
  not starting with 0, then groups of exactly three (`1,000`, `12,345,678.5`); any other comma (`1,00`,
  `0,123`, `1, 000`) means no row. `x` is not a multiplication sign (it would take app names), and
  there is no implicit multiplication (`2(3)`).
- No row for: a lone number without an operator between two operands (`770000`, `-5`, `(3)`),
  anything incomplete or not understood, division or remainder by zero, a result that is not a
  number, and any number typed, intermediate value or result beyond ±9,007,199,254,740,991 (2^53 −
  1), past which `f64` no longer holds every whole number, so the digits shown could be wrong.
- The result is rounded half away from zero to at most 10 decimal places: the places shown are
  `min(10, 15 − digits of the whole part of the largest magnitude)`, and none once that whole part
  has 15 digits or more. The magnitudes counted are the result and, for every addition, subtraction
  and remainder (`%`), both operands and its result: these cancel leading digits. Numbers typed and
  the results of `*`, `/` and `^` count only through those (multiplying and dividing keep the
  relative error). `f64` holds about 15
  significant digits, so its error would show past them, also in a small difference of large numbers
  (`33000000/1.1` → `30000000`, `1234567.89*12` → `14814814.68`, `10000000.1-9999999.9` → `0.2`,
  `8366819-8816033.7` → `-449214.7`, `10000000.1%1` → `0.1`, `173430/770000` → `0.2252337662`,
  `1/3` → `0.3333333333`, `1/2048` → `0.0004882813`). Known limit: a small difference of large numbers
  multiplied or divided by a large factor can still show an error in its last digits
  (`(10000000.1-10000000)*1000` → `99.9999996`). Trailing zeros are dropped (`0.1+0.2` → `0.3`), and
  `-0` is shown as `0`. No exponent notation.
- The key is the plain result (`calc:521570`); the core checks it is digits with an optional `-` and
  fraction before using it. Running the row puts the plain result (no commas) on the clipboard as
  text and hides the panel, giving the previous app the focus back; nothing is pasted. Clipboard
  history records it like any other copy (see _Recording_): not while recording is paused, and not
  when an excluded app is in front when the watcher sees the change or was at the check before. The
  run is not counted for ranking.

## Website (provider `url`)

A web address typed in the launcher offers one row, kind `url`, under the heading "Website" /
"웹사이트": title `Open <query>` / `<query> 열기` (the query trimmed, e.g. `Open bbstudio.cc`),
subtitle the URL it opens (`https://bbstudio.cc`). Its score is just below an exact title (even
one never run) and above every other match, even with the largest usage boost, and it joins the
leading group (see _Searching_). So it comes first, unless a row is named exactly what was typed:
an app called `zoom.us`, `Notion.so` or `draw.io`, a command or a script keeps the first place and
the address comes second. No query is both arithmetic and an address.

- An address has no whitespace or control character. It is either:
  - `http://` or `https://` (any case) and a URL with a non-empty host: any host is taken
    (`http://intranet`, `https://[::1]:8443`, `https://node.js`), but not a user name or password
    (`https://user@host`) or port 0; or
  - without a scheme, a host, an optional `:port` (digits, 1–65535), then anything after the first
    `/`, `?` or `#`. The host is `localhost` (any case), an IPv4 address of exactly four decimal
    octets 0–255 without leading zeros (`192.168.0.1`; `3.14`, `1.2.3` and `192.168.0.01` are not), or
    a domain of two labels or more whose last label is in IANA's list of top-level domains (version
    2026120100, 1,435 domains, kept as `src-tauri/src/launcher/tlds-alpha-by-domain.txt`): each label
    1–63 ASCII letters, digits or hyphens, not starting or ending with a hyphen, at most 253
    characters in all, compared without case. A domain with other letters (`네이버.한국`) is converted
    to ASCII (IDNA, as URL parsers do) and checked as that.
- No row for: `file.txt` or `node.js` (not top-level domains), a single label (`bbstudio`), an empty
  label (`a..com`, `example.com.`), other schemes (`mailto:`, `ftp://`), user information before the
  path (`user@host`), an IPv6 address without a scheme, or a port of 0 or above 65535. Some file
  names do end in a top-level domain (`readme.md`, `main.rs`, `setup.py`, `archive.zip`) and are offered
  as addresses; a row named exactly so still comes first.
- Without a scheme, `localhost` and IPv4 addresses that reach only this computer or a local network
  (loopback `127.0.0.0/8`, private `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, link-local
  `169.254.0.0/16`, shared `100.64.0.0/10` and `0.0.0.0`) get `http://`; every other host gets
  `https://`.
- The URL opened is the WHATWG parse of the scheme and the query: the host in lower case and, for a
  non-ASCII domain, in its ASCII form (`https://xn--950bt9s8xi.xn--3e0b707e`, also in the subtitle),
  the path percent-encoded, a default port dropped, and `/` added when there is no path. The subtitle
  leaves out that added `/` (`https://bbstudio.cc`; it opens `https://bbstudio.cc/`).
- As with translation, the URL is bound to the row's key (a hash of it) when the row is shown.
  Running the row opens that URL (always `http` or `https`) in the default browser, checked again
  and handed to the system as a quicklink's (see _Quicklinks_; `open_failed` when it cannot be
  opened), and hides the panel. Nothing is sent
  while the user types. The run is not counted for ranking.

## Bookmarks (provider `bookmark`)

The bookmarks of Chromium-based browsers, kind `bookmark`, under the heading "Bookmarks" / "북마크":
title the bookmark's name (its URL when it has none), subtitle `<folder path> · <URL>`, e.g.
`Bookmarks bar/Work · https://github.com/pulls`, preceded by `<profile name> · ` when the browser has
more than one profile; icon the browser's icon (none on Windows yet). Not revealable, no argument.

- Browsers read, where `browsers::discover` (see _Web search_) found them installed (macOS by
  bundle id, Windows by `StartMenuInternet` key, also with a per-user `.<suffix>`): Google Chrome
  (`com.google.Chrome`, `Google Chrome`), Microsoft Edge (`com.microsoft.edgemac`, `Microsoft Edge`),
  Brave (`com.brave.Browser`, `Brave`), Vivaldi (`com.vivaldi.Vivaldi`, `Vivaldi`), Arc
  (`company.thebrowser.Browser`, macOS only) and Chromium (`org.chromium.Chromium`, `Chromium`).
  Data folders: macOS `~/Library/Application Support/` + `Google/Chrome`, `Microsoft Edge`,
  `BraveSoftware/Brave-Browser`, `Vivaldi`, `Arc/User Data`, `Chromium`; Windows `%LOCALAPPDATA%\` +
  `Google\Chrome\User Data`, `Microsoft\Edge\User Data`, `BraveSoftware\Brave-Browser\User Data`,
  `Vivaldi\User Data`, `Chromium\User Data`. Safari and Firefox are not read. Arc's sidebar
  (pinned tabs, spaces) is not in its `Bookmarks` file and is not found.
- Profiles: the keys of `profile.info_cache` in the data folder's `Local State`, named by their
  `name`; when that file is missing or cannot be used, the folders named `Default` or `Profile …`,
  named after the folder. A profile folder must be one plain name (no `/`, `\`, `:`, `..` or control
  and format characters). `Default` first, then `Profile 1`, `Profile 2`, … by number, then the
  rest by name; at most 32. Each profile's `Bookmarks` file and then its `AccountBookmarks` file
  (Chrome keeps the bookmarks of an account signed in without sync there; same format, same
  limits, re-read the same way), JSON: the roots `bookmark_bar`,
  `other` and `synced` in that order (named by the file, else "Bookmarks bar", "Other bookmarks",
  "Mobile bookmarks"), `url` and `folder` nodes, children in order. The folder path joins the
  folder names from the root down with `/`.
- Kept: `http` and `https` URLs with a host (as the URL parser writes them, at most 4096 bytes); a
  URL once per browser across all its profiles and both files, the first one found. Names drop control and format characters and are cut
  to 256 characters.
- Limits: a `Bookmarks` or `Local State` file over 16 MiB is not read; folders more than 32 levels
  below a root are not entered; at most 100,000 nodes are looked at per file and 20,000 bookmarks
  kept in all (browsers in the order above). A file that cannot be read or parsed is logged (as a
  warning, without its contents) and left out whole until it changes; this includes a file with
  folders nested more than 61 levels below a root, past the JSON parser's limit of 128 levels.
- Matching: the title, the folder path and the URL without `https://`/`http://` and `www.` (so
  `https` and `www` find nothing), its first 256 characters only, each scored like other rows, at least a substring (no scattered
  letters), minus 200 for a title, 220 for a folder path and 240 for a URL; the best of the three
  counts. 200 is the gap between two match levels, so every bookmark ranks exactly one level below
  its match (an exact title with prefix matches, in either layout), however often it was run: it
  stays below any row whose name is exactly what was typed, and a folder or URL match stays at the
  title's level, a little below it. A search returns up to 50
  bookmarks (best match first), and an answer keeps at most 10 of them, the first in the ranking
  order (see _Searching_), so a bookmark run often makes it in among many equal matches, and many bookmarks
  matching a short query never push out other rows. An empty query offers none.
- Reading: when the indexes are rebuilt (`refresh`, which also finds the browsers again) and, in
  the background, every time the panel opens; a file whose modification time and size are
  unchanged is not read again, and the rows are rebuilt only when something changed.
- The key is the first 16 hex digits of SHA-256 of the browser id, a zero byte and the URL, so a run
  counts for ranking (under `bookmark:<key>`) without the URL in `usage.json`. The URL and browser
  are bound to the key when the row is shown. Running it opens that URL (checked again as an
  `http`/`https` link) in that browser, like a web search item, or with the system's default
  browser if the browser is no longer found; the panel hides and the browser keeps the focus.
- Access (macOS): reading another app's data folder needs Full Disk Access. A read of an installed
  browser's `Local State`, data folder listing, `Bookmarks` or `AccountBookmarks` that the OS
  refuses (`PermissionDenied`: `EPERM` or `EACCES`, also when looking the file up) marks bookmark
  access as blocked until a read finds nothing refused; a missing file or folder (browser never
  run) is not refused. A refused file is logged once and read again on every reload even when its
  time and size are unchanged, so access granted later is noticed (and the rows rebuilt). Windows
  never counts as blocked.
- While blocked, a query of at least 2 characters that matches the start of a word (also typed
  with the other layout) of "Allow bookmark access" / "북마크 접근 허용" (both titles count in either
  language) or of a keyword (`bookmarks`, `permission`, `full disk access`, `권한`, `전체 디스크 접근`)
  adds the row `bookmark:allow-access`: kind `bookmark` (under "Bookmarks"), title in the UI
  language, subtitle "Turn on Full Disk Access so RatelPaw can read browser bookmarks" / "전체 디스크
  접근 권한을 켜야 브라우저 북마크를 읽을 수 있습니다", no icon, not revealable, no argument, scored
  like a bookmark title (minus 200). It is not offered for every query: the notice already opens on
  its own once per launch, and a row on every search would crowd out results for a user who chose
  not to allow access. Running it opens the bookmark access notice; the panel hides and the notice
  keeps the focus. Counted for ranking like a bookmark.
- The first read after launch (the launch `refresh`, not a panel-opening reload that came first)
  tells the core whether access is blocked. If it is, the core opens the bookmark access notice,
  once per run, unless the panel is on screen at that moment (the user is typing there): then the
  notice is not opened automatically in this run, and only the row opens it. The next launch
  checks again.

## Settings panes (provider `setting`)

A curated list of the system's settings pages, kind `setting`, under the heading "System Settings"
/ "시스템 설정" (macOS) or "Settings" / "설정" (Windows). Found by the English or Korean title or a
keyword in either language (e.g. Wi-Fi: wifi, wireless, 와이파이, 무선; Displays: display, monitor,
resolution, 모니터, 해상도), with the usual matching (initial consonants, the other keyboard layout);
titled in `Settings.language`. An empty query lists none. Rows rank with the others by match level
and score plus usage, after an app that matches as well; apps that match well lead (see _Searching_), and a pane named exactly what was typed joins them.

Running a row hands its fixed URI to the OS opener (macOS `open -u <uri>`, Windows
`ShellExecuteW`), never to a browser; the UI only sends the result id, so nothing else can be
opened. The panel then hides without giving the previous app the focus back (System Settings takes
it).

- macOS (System Settings, macOS 13 and later): `x-apple.systempreferences:` alone (System Settings
  itself) and `x-apple.systempreferences:<id>` for: Wi-Fi `com.apple.wifi-settings-extension`,
  Bluetooth `com.apple.BluetoothSettings`, Network `com.apple.Network-Settings.extension`, Displays
  `com.apple.Displays-Settings.extension`, Sound `com.apple.Sound-Settings.extension`, Notifications
  `com.apple.Notifications-Settings.extension`, Focus `com.apple.Focus-Settings.extension`, Screen
  Time `com.apple.Screen-Time-Settings.extension`, General
  `com.apple.systempreferences.GeneralSettings`, Appearance `com.apple.Appearance-Settings.extension`,
  Accessibility `com.apple.Accessibility-Settings.extension`, Control Center
  `com.apple.ControlCenter-Settings.extension`, Siri `com.apple.Siri-Settings.extension`, Spotlight
  `com.apple.Spotlight-Settings.extension`, Privacy & Security
  `com.apple.settings.PrivacySecurity.extension`, Desktop & Dock `com.apple.Desktop-Settings.extension`,
  Wallpaper `com.apple.Wallpaper-Settings.extension`, Battery `com.apple.Battery-Settings.extension`,
  Lock Screen `com.apple.Lock-Screen-Settings.extension`, Touch ID & Password
  `com.apple.Touch-ID-Settings.extension`, Users & Groups `com.apple.Users-Groups-Settings.extension`,
  Internet Accounts `com.apple.Internet-Accounts-Settings.extension`, Game Center
  `com.apple.Game-Center-Settings.extension`, Game Controllers
  `com.apple.Game-Controller-Settings.extension`, Wallet & Apple Pay `com.apple.WalletSettingsExtension`,
  Keyboard `com.apple.Keyboard-Settings.extension`, Mouse `com.apple.Mouse-Settings.extension`,
  Trackpad `com.apple.Trackpad-Settings.extension`, Printers & Scanners
  `com.apple.Print-Scan-Settings.extension`, Date & Time `com.apple.Date-Time-Settings.extension`,
  Language & Region `com.apple.Localization-Settings.extension`, Sharing
  `com.apple.Sharing-Settings.extension`, AirDrop & Handoff `com.apple.AirDrop-Handoff-Settings.extension`,
  Software Update `com.apple.Software-Update-Settings.extension`, Storage `com.apple.settings.Storage`,
  Startup Disk `com.apple.Startup-Disk-Settings.extension`, Time Machine
  `com.apple.Time-Machine-Settings.extension`, Login Items & Extensions
  `com.apple.LoginItems-Settings.extension`, Transfer or Reset
  `com.apple.Transfer-Reset-Settings.extension`, Family `com.apple.Family-Settings.extension`, About
  `com.apple.SystemProfiler.AboutExtension`. Each id is the bundle id of an extension in
  `/System/Library/ExtensionKit/Extensions` (checked on macOS 27).
- Windows: `ms-settings:` (Settings itself) and `ms-settings:<page>` for network-wifi, bluetooth,
  network-status, display, nightlight, sound, notifications, powersleep, batterysaver,
  storagesense, multitasking, clipboard, about, personalization-background, colors, lockscreen,
  taskbar, appsfeatures, defaultapps, startupapps, yourinfo, signinoptions, otherusers,
  emailandaccounts, dateandtime, regionlanguage, typing, mousetouchpad, devices-touchpad, printers,
  gaming-gamebar, easeofaccess, privacy, windowsdefender and windowsupdate.

## Clipboard history

The default `clipboardHistory` shortcut is ⌘⇧C on macOS (a few apps bind it, such as Chrome
DevTools' element picker; the global shortcut takes it while ratelpaw runs, and it can be changed in
settings) and Alt+Shift+V on Windows (Win+V is the system's own history, Ctrl+Shift+V pastes plain
text in browsers, Ctrl+Shift+C opens browser DevTools, Ctrl+Alt is AltGr on many layouts). A shortcut
that cannot be registered is handled like `togglePanel`: listed in `unavailableShortcuts`, explained
in the settings window, which also opens at launch. A second launch still shows the panel while only the
clipboard shortcut is unavailable; the `builtin:clipboard-history` command still works.

### Recording

- A watcher thread checks the clipboard's change counter every 500 ms (`NSPasteboard.changeCount` on
  macOS, `GetClipboardSequenceNumber` on Windows) and reads the clipboard only when it changed. What
  was on the clipboard when ratelpaw started is not recorded. While recording is paused, changes are
  noted but never recorded, also not after resuming.
- If the change counter moves while the clipboard is read (another copy landed), the reading is
  dropped and the clipboard is read again at the next check.
- Text (plain text only; rich text is kept as its plain text) wins over an image. Images are taken as
  PNG (macOS `public.png`, Windows' registered `PNG` format), else converted to PNG (macOS TIFF,
  Windows `CF_DIB`). ratelpaw decodes every image itself, never through AppKit, with limits: at most
  16384 pixels a side and 256 MB of decoded pixels; a larger image is skipped. A 32-bit `CF_DIB`
  without an alpha mask is read as opaque. Copied files are not recorded. Text over 1 MB (UTF-8),
  images over 10 MB (as PNG) and TIFF or bitmap data over 64 MB are skipped; the log says so with the
  size only.
- Never recorded, by default and always:
  - macOS: items carrying `org.nspasteboard.ConcealedType`, `org.nspasteboard.TransientType` or
    `org.nspasteboard.AutoGeneratedType` (and the older `de.petermaurer.TransientPasteboardType`,
    `com.typeit4me.clipping`, `Pasteboard generator type`, `com.agilebits.onepassword`,
    `net.antelle.keeweb`).
  - Windows: clipboards with the `ExcludeClipboardContentFromMonitorProcessing` or
    `Clipboard Viewer Ignore` format, or `CanIncludeInClipboardHistory` = 0.
  - Copies made while an app in `excludedApps` was in front, either when the change was seen or at
    the check before it (a copy made just before switching apps). Default list: macOS
    `com.1password.1password`, `com.agilebits.onepassword7`, `com.agilebits.onepassword-osx`,
    `com.bitwarden.desktop`, `com.apple.keychainaccess`, `com.apple.Passwords`,
    `org.keepassx.keepassxc`, `org.keepassxc.keepassxc`, `com.dashlane.dashlanephonefinal`,
    `com.lastpass.LastPass`, `com.lastpass.lastpassmacdesktop`, `in.sinew.Enpass-Desktop`,
    `com.hicknhacksoftware.MacPass`, `me.proton.pass.electron`, `com.nordsec.nordpass`,
    `com.keepersecurity.passwordmanager`, `com.sibersystems.RoboFormMac`, `com.markmcguill.strongbox`,
    `com.markmcguill.strongbox.pro`, `com.markmcguill.strongbox.mac`,
    `com.markmcguill.strongbox.graphene`, `com.outercorner.Secrets`; Windows `1Password.exe`,
    `Bitwarden.exe`, `KeePassXC.exe`, `KeePass.exe`, `Dashlane.exe`, `LastPass.exe`.
- An item added by a change (not one that only moved up) is deleted again if the next change clears
  the clipboard within 120 s: password managers clear the clipboard about 90 s after copying a
  password, and this catches the ones that do not mark their copies. Cleared means the clipboard is
  really empty (macOS: no types; Windows: `CountClipboardFormats()` = 0 with the clipboard open), or
  holds the text "" or only NUL characters (some browser extensions clear that way). An empty
  clipboard is confirmed by reading it again at the next check under the same change count before
  anything is deleted (macOS clears the pasteboard and then fills it under one change count, so a
  read in between sees it empty); what that second read finds is handled as the change. Any other
  change ends the window without deleting anything: text that is only whitespace (a blank line, a
  tab, an empty cell) is a copy, though not recorded; unsupported content (an app's own objects, a
  PDF selection), an image that cannot be converted, a concealed item, or a clipboard that could not
  be read (Windows `OpenClipboard` failing) is unknown.
- Copying content that is already stored (same text, or byte-identical image data as found on the
  clipboard, compared before decoding) moves that item to the top instead of adding another; its
  source app becomes the latest one.
- What ratelpaw itself puts on the clipboard (`clipboard_copy`) is recognized by
  the change count it produced and only moves the existing item to the top.
- Clipboard content is never written to the log.

Limits of recording (also for the README):

- Passwords copied from a password manager's **browser extension or command-line tool** are
  recorded: the app in front is the browser or terminal, and such copies usually carry no marker.
  Only the auto-clear rule above removes them, and only if the tool empties the clipboard; a tool
  that restores the previous clipboard content instead is not caught. Pause recording before
  copying secrets this way, or delete the item afterwards.
- The app in front is sampled at each check (every 500 ms), not tracked between checks. A copy made
  in an excluded app followed by switching through two other apps within one interval is attributed
  to the last of them. Tracking every activation would need an `NSWorkspace` notification observer
  on the main run loop (macOS) and a `SetWinEventHook` message loop thread (Windows); that is left
  for later.
- Windows: exclusions match the executable of the foreground window's process. Store (UWP) apps all
  run in front as `ApplicationFrameHost.exe`, so they cannot be excluded by name. Of the default
  Windows names, only 1Password, Bitwarden and KeePassXC were checked against shipping desktop apps;
  the default list covers those, and the other names are kept as they may still match.
- Images are decoded by the `image` and `tiff` crates inside the app process. The release build
  aborts on a panic (`panic = "abort"`), so a decoder bug that panics on a crafted image (a TIFF
  copied on macOS, a bitmap on Windows) would quit ratelpaw; the size and memory limits above do not
  prevent that. This is accepted for now: run `cargo audit` (and keep these crates current) before
  each release. Isolating decoding would need a child process or unwinding panics for the whole app.

### Storage

- `clipboard.sqlite3` in the app data directory (macOS
  `~/Library/Application Support/dev.harry.ratelpaw/`, Windows `%APPDATA%\dev.harry.ratelpaw\`).
  **It is not encrypted**: anyone who can read the user's files can read the history. On macOS the
  file is created readable by the user only (mode 0600).
- Images are stored in the same database as BLOBs (the PNG and a thumbnail), not as separate files,
  so adding, merging, deleting and expiring an item is one transaction and no file can be left
  behind.
- Items older than `maxDays` (by last copy) or beyond the newest `maxItems` are deleted at launch,
  whenever an item is added, when the settings change, and hourly. While the settings file could not
  be used (see _Types_), the limits are 365 days and 5000 items until the user saves settings.
- Clear All is final: a change read before it but stored after it is dropped, so no item can appear
  in the history after clearing that was copied before.
- Deleting uses SQLite's `secure_delete`, which overwrites the freed space in the file; clearing
  everything also runs `VACUUM` (if it fails, the items are still gone and clearing succeeds; the
  failure is logged). Copies the operating system or file system may keep elsewhere are out of
  ratelpaw's reach: the rollback journal (`clipboard.sqlite3-journal`) and the temporary file
  `VACUUM` writes are deleted after use, but their old blocks are not overwritten and may stay on
  disk until reused, as may backups and SSD blocks.
- If the database cannot be opened, the app still runs; `clipboard_list` fails with
  `clipboard_unavailable`, nothing is recorded, and the file is left as it is.

### Thumbnail scheme

`ratelpaw-clip://localhost/<id>` (`http://ratelpaw-clip.localhost/<id>` on Windows) answers `200
image/png` with the thumbnail of an image item whose id a recent `clipboard_list` returned, and `404`
for anything else; it never reads a path from the URL. Responses carry `Cache-Control: no-store`, so a
deleted item does not stay in the web view's cache. The panel's CSP allows images from this scheme.

### Copying

`clipboard_copy` puts the item on the clipboard and moves it to the top, then closes the panel,
giving the previous app the focus back. It never pastes or sends keystrokes, so it needs no
permission: the user pastes the item wherever they want. The UI shows nothing about it.

- Copying fails (the item is gone, or the clipboard cannot be written; rarely, the clipboard was written but the
  history could not be updated): the error is logged and returned and the panel stays open. Clipboard history shows it as an alert
  ("Couldn't put the item on the clipboard. <message>" / "항목을 클립보드에 넣지 못했습니다.
  <message>") and keeps the list.
- If the panel cannot be hidden after copying, the item stays on the clipboard and the failure is
  only logged (best effort).

### Keyboard (clipboard history)

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move the selection (wraps around) |
| `Enter` | Copy the selected item to the clipboard (`clipboard_copy`) and close the panel; nothing is pasted |
| `⌘⌫` (macOS), `Ctrl+Backspace` or `Alt+Backspace` (Windows) | Delete the selected item |
| `⌘⇧⌫` (macOS), `Ctrl+Shift+Backspace` or `Alt+Shift+Backspace` (Windows) | Clear all, after a confirmation in the panel (Cancel is focused; `Esc` cancels) |
| `Esc` | Close the panel (`hide_panel`), giving the previous app the focus back |

Keys are matched by physical key and follow the IME rules of the launcher. Until the rows for the
current query (after the latest reload) have arrived, `Enter` and the other item keys wait and act on
the new rows; typing more or a failed list drops them, and nothing waits while the list has failed.
This includes keys typed ahead after the `clipboardHistory` shortcut opened the panel, before its
first rows arrive. When the view was opened from the launcher (by `builtin:clipboard-history`, or the
shortcut while the launcher is shown), item keys pressed before the first rows arrive or within
400 ms of opening are dropped instead, so the launcher's Enter pressed twice does not copy. The
auto-repeat of a held `Enter`, `⌘⌫` or `⌘⇧⌫` (`Ctrl`/`Alt` on Windows) is ignored. `Enter` with a
modifier does nothing, and there is no way back to the launcher from the view (`⌫` on an empty input does nothing);
the `togglePanel` or `fileSearch` shortcut switches modes (see _Panel behaviour_). An `Enter` pressed
mid-syllable copies once the IME has committed the text, and closes the panel too. A key typed ahead after the shortcut acts on the
selection when the rows arrive, which is the first row (the newest item). The list, preview and buttons also work with the
mouse.

## Window management

Arranges the focused window of an app: the left, right, top or bottom half of the display's visible
area, a quarter (top left, top right, bottom left, bottom right), a third (first, center, last) or
two thirds (first, last), the whole visible area (maximize; not the native full screen), centred
(same size, shrunk to the visible area if larger), or the next or previous display (same position
and size relative to the visible area). The visible area leaves out the menu bar and Dock (macOS
`NSScreen.visibleFrame`) or the taskbar (Windows `rcWork`). A window is on the display it overlaps
most (the nearest one if it overlaps none); "next" goes through the displays left to right (top to
bottom for a column) and wraps around, and "previous" goes through the same order backwards. Edges are rounded to whole device pixels, so two halves, or a
third and the two thirds beside it, meet without a gap.

Thirds depend on the shape: on a visible area at least as wide as it is tall they are columns (first =
left), on a taller one (a display turned on its side) rows (first = top). Halves and quarters keep
their sides whatever the shape.

### Repeating a half

Pressing a half's global shortcut again changes its size: left half → left 2/3 →
left 1/3 → left half, and the same for the right, top and bottom halves along their side. A press
counts as a repeat only when the last window arrangement ratelpaw made was the same preset, on the
same window, and that window's frame is still the one the arrangement left it with (read back
after it was applied, within 1 point or pixel). Anything else starts at 1/2: another preset in
between, another window, a window moved or resized by hand, or a failed arrangement (which is
forgotten). There is no time limit. A launcher command always places 1/2 but is remembered, so the
shortcut pressed afterwards continues with 2/3; a shortcut pressed while the panel is in front
cycles like any other press. "The same window" is macOS the app's process id and the
`AXUIElement`'s `CFHash` (which agrees with `CFEqual`), Windows the window handle and its process
id. Arrangements run one at a time, so presses in quick succession each see what the previous one
left. The memory lives in the core only and is lost when ratelpaw quits.

### Which window

- Launcher command: the focused window of the app that was in front before the panel opened.
- Global shortcut: the focused window of the frontmost app. While the panel is in front, the
  shortcut acts like the launcher command (the app the panel was opened over).
- macOS: `AXFocusedWindow` of the app (by process id), through the Accessibility API; the value
  must be an `AXUIElement` and positions and sizes must be `AXValue`s of the expected type.
  Windows: the foreground window itself (`GetForegroundWindow`). ratelpaw's own windows are never
  arranged.
- The target is recorded together with its app's identity when the panel opens (or the shortcut
  is pressed): macOS the process id with the app's bundle id and launch time
  (`NSRunningApplication.launchDate`; the launch time alone for an app without a bundle id),
  Windows the window handle with the id of the process that owned it. Before the frame is read
  or set, the identity is compared again; if the process or window was replaced (an id reused),
  nothing is changed and the command fails with "There is no window to arrange." If the panel
  closed back to a different app than the one checked (it was reopened over another meanwhile),
  nothing is changed either, and the failure follows step 5.
- Accessibility (macOS) is the permission that lets ratelpaw read and set other apps' window
  frames. It is used for nothing else.

### Steps and failures

1. macOS without Accessibility (`AXIsProcessTrusted`, checked every time, never prompting): the
   core opens the Accessibility notice (see _Accessibility notice_), hides the panel (keeping the
   focus where it is, on the notice) and answers `accessibility_required`; the UI adds nothing. If
   the notice cannot be opened, the panel stays open and the call fails with
   `window_command_failed` and the same reason instead. When macOS refuses with "API disabled"
   although `AXIsProcessTrusted` says ratelpaw is trusted (typically a stale entry after a new
   build was installed), the notice would only say "Allowed" and close, so the core reports an
   ordinary `window_command_failed` instead, whose message says to remove ratelpaw with − and add
   it again with +.
2. Launcher command: while the panel is still open, the core checks that there is a window and
   that the preset can apply: no app was in front, no focused window, a full-screen or minimized
   window, a sheet or other non-standard window (macOS role other than `AXWindow`, or subrole
   `AXSystemDialog`), a half, quarter, third or maximize for a dialog (macOS subrole `AXDialog`,
   Windows class `#32770`; dialogs may only be centred or moved to the next or previous display), a window
   whose position cannot be set, a preset that resizes for a window whose size cannot be set, a
   frame that is not
   finite or has no size, or "next display" or "previous display" with one display fail with `window_command_failed` and
   the panel stays open with the reason. Windows also refuses the desktop, taskbar and other shell
   surfaces, tool windows (`WS_EX_TOOLWINDOW` without `WS_EX_APPWINDOW`), and windows the system reports as hung
   (`IsHungAppWindow`, "The app didn't respond."). A Windows window counts as full screen when it
   covers its whole monitor without a title bar and is not maximized.
3. The panel hides and the previous app gets the focus back (up to 0.5 s is allowed for it to come
   to the front; the window is arranged anyway after that).
4. The frame is set as position, size, position, and read back. Apps may keep a minimum size or
   resize in steps (terminals); the window is then kept against the edge it was meant for (the
   right half stays at the right edge) or centred on the planned centre, and inside the visible
   area when it fits (a larger window is placed at the area's top-left corner). A window that
   stays where it was, although the preset would move it and it is not already where the preset
   puts a window of its size, is a failure (so the same preset applied twice to a window with a
   minimum size or size steps succeeds). macOS turns the app's
   `AXEnhancedUserInterface` off while arranging (apps animate frame changes while it is on) and
   back on afterwards (tried once more after 50 ms if that fails); every call waits at most 1 s for the app, which otherwise fails with "The
   app didn't respond."
   Windows checks the preset first (also for a shortcut), then restores a maximized or minimized
   window, adds back the invisible resize borders
   DWM draws around windows (`DWMWA_EXTENDED_FRAME_BOUNDS`) and uses `SetWindowPos` without
   activating or reordering; windows of apps running as administrator cannot be changed.
5. A failure after the panel hid follows the rule of pasting: if ratelpaw or the previous app is in
   front, the panel comes back as it was with the error (`window_command_failed`); otherwise it
   stays closed, the call fails with `window_missed`, and the UI says what happened the next time
   the panel opens.

A global shortcut that fails (any of the reasons above) opens the panel (`panel-shown` with the
launcher) and then sends `window-command-failed` with the error, so the failure is seen. The
panel shows it in its footer (in clipboard history too, when the panel was already in front).
Without Accessibility it opens the Accessibility notice instead (hiding the panel if it was in
front) and sends nothing to the panel; only if the notice cannot be opened does the panel show the
reason as `window_command_failed`.

### Accessibility notice

The `permission` window (macOS; the permission is never missing elsewhere). It follows
`Settings.language` (on `get_bootstrap` and every `settings-changed`, like the other pages) and the
system's light or dark appearance, with the settings window's colours and buttons. It shows:

- the title "Allow RatelPaw to move windows" / "RatelPaw가 창을 옮기도록 허용해 주세요";
- why: window shortcuts and commands move other apps' windows, which macOS allows only for apps
  turned on under Privacy & Security › Accessibility;
- "Open System Settings" / "시스템 설정 열기" (focused; `open_accessibility_settings`);
- the note "If ratelpaw is already on the list but still can't, remove it with − and add the
  ratelpaw app again with + (needed after installing a new build)." (Korean alike);
- "Close" / "닫기" (`close_permission_window`).

While open it asks `accessibility_status` at once and then every second (a failed check is logged
and tried again). Once the permission is granted it stops asking, shows "Allowed. You can move
windows now." / "허용되었습니다. 이제 창을 옮길 수 있습니다." in place of the explanation and button,
and closes itself 1.5 s later. Closing the window stops the checks. Opening it again while it is
open brings it to the front; opening is serialized, so two quick presses create one notice. The window command that needed the permission is not run again;
the user repeats it. Pasting keeps its own guidance in clipboard history (see _Pasting_).

### Bookmark access notice

The `bookmark-access` window (macOS), opened when bookmark access is blocked (see _Bookmarks_): on
its own once after launch, or by the panel's `bookmark:allow-access` row. The same page as the
Accessibility notice (`view=permission`, `kind=bookmarks`), with its language, appearance, focus,
serialized opening and 420×280 size. It shows:

- the title "Allow RatelPaw to read browser bookmarks" / "RatelPaw가 브라우저 북마크를 읽도록 허용해
  주세요";
- why: "On macOS only apps turned on under Privacy & Security › Full Disk Access can read other
  apps' data folders. RatelPaw reads only the bookmark files and never sends them anywhere."
  (Korean alike);
- "Open System Settings" / "시스템 설정 열기" (focused; `open_full_disk_access_settings`);
- the same note as the Accessibility notice (remove with − and add again with + after a new build);
- "Close" / "닫기" (`close_permission_window`);
- after 10 s without access, also "Restart RatelPaw" / "RatelPaw 다시 시작" (`restart_app`), as
  macOS may apply the permission only to a new process.

While open it asks `bookmark_access_status` at once and then every second, one check at a time
(the next 1 s after the previous one answered; the Accessibility notice does the same; a failed
check is logged and tried again); each check reads the files again, so the bookmarks are searchable as soon
as access is allowed. Then it stops asking, shows "Allowed. You can search bookmarks now." /
"허용되었습니다. 이제 북마크를 검색할 수 있습니다." in place of the explanation and buttons, and
closes itself 1.5 s later.

### Shortcuts

One global shortcut per preset (`Settings.shortcuts.window*`), registered like the others: one
that cannot be registered is listed in `unavailableShortcuts` and explained in the settings window
(the launcher commands still work).

- macOS defaults: ⌥⌘. ⌥⌘←/→/↑/↓ for the halves, ⌥⌘↩ maximize, ⌥⌘C center,
  ⌃⌥⌘→ next display, ⌃⌥⌘← previous display, ⌥⌘U/I/J/K for the top left, top right, bottom left and bottom right quarters,
  ⌥⌘D/F/G for the first, center and last thirds, ⌥⌘E/T for the first and last two thirds. Being
  global, they take these keys from other apps while ratelpaw runs (⌥⌘←/→ switches tabs in Chrome
  and VS Code, ⌥⌘I/J and ⌥⌘C open Chrome's developer tools, ⌥⌘U shows its page source, ⌥⌘F is find and
  replace in many editors). ⌥⌘D is also the system's Dock show/hide shortcut; macOS registers it
  for ratelpaw anyway, so it is not listed in `unavailableShortcuts`. macOS may not detect conflicts with window-management apps, and both
  apps may respond; the settings window names the known ones that are running
  (`Bootstrap.windowManagers`).
- Windows defaults: Ctrl+Alt+Shift with ←/→/↑/↓, Enter (maximize), Home (center), PageDown
  (next display), PageUp (previous display), F1–F4 (quarters, in the order above), F5–F7 (thirds) and F8–F9 (two thirds).
  Win+arrows are the system's Snap keys; Ctrl+Alt is AltGr on many layouts, and AltGr+Shift with a
  letter types a character on some of them, so only keys that type no character are used (no
  letters); Shift keeps them clear of the Ctrl+Alt+arrow keys some graphics drivers use
  to rotate the screen. The numeric keypad is avoided: with Num Lock on, Shift turns its keys into
  Home, End and the arrows. Visual Studio Code's column selection (Ctrl+Shift+Alt+arrows) is taken
  over while ratelpaw runs.

### Coordinates

macOS: Accessibility frames are in points with the origin at the top-left of the primary display
(y down); AppKit's screen frames have their origin at its bottom-left (y up) and are flipped
against the primary display's height. Displays to the left of or above the primary have negative
coordinates. Windows: physical pixels of the virtual screen; ratelpaw is per-monitor DPI aware, so
windows on monitors with different scales are measured in the same pixels.

## Input source

`Settings.inputSource` names the input source the panel types with. The core keeps one remembered
source (or none) and acts on the main thread, in the order the panel is shown and hidden:

- When the panel appears (it was hidden), after it has the focus and only if it is still visible
  then: if the setting is not null, the source in use is remembered (unless one is remembered
  already, so a reopening without a hide never remembers the panel's own source), and the chosen
  one is selected if it differs. A source already in use is remembered without selecting anything.
  A chosen source that is not available, a source in use that cannot be read, or a refused
  selection changes nothing and remembers nothing (logged).
- When the panel hides, by any path (Esc, the toggle shortcut, a result that ran, a copied clipboard item, a window
  command, opening settings, losing focus): if a source is remembered, it is selected again if it
  is not in use, even if the user changed the source while the panel was open, and forgotten. This
  is scheduled before the previous app gets the focus back. With the setting null nothing is
  remembered, so nothing is restored.
- When the app exits (Quit, Restart, the tray's Quit) the remembered source is put back the same
  way, at once on the main thread (`RunEvent::Exit`). Taking the remembered source forgets it, so it
  is restored once whichever comes first.

Platforms:

- macOS: Text Input Sources (`TISCreateInputSourceList` of enabled sources, kept when the category
  is `kTISCategoryKeyboardInputSource` and `kTISPropertyInputSourceIsSelectCapable` is true, so an
  input method with modes lists its modes; `kTISPropertyInputSourceID` is the id,
  `kTISPropertyLocalizedName` the name; `TISCopyCurrentKeyboardInputSource`,
  `TISSelectInputSource`). Input sources are system-wide (unless the user turned on _Automatically
  switch to a document's input source_), so the switch applies to every app until the panel hides.
- Windows (experimental, never run on Windows): the intent is to switch the panel's own window only
  (the layout of the main thread, which owns it, and the IME mode of its input context) and to put
  back only those. Whether this reaches the panel's text field is unverified: the web view's input
  window belongs to the WebView2 browser process, whose thread and input context are not the
  panel's. Whether other apps are affected is unverified too: since Windows 8 the input method is
  shared by all apps unless the user turns on per-app input methods, so the switch may apply
  everywhere until the panel hides. Ids:
  - `hkl:<8 lower-case hex digits>`: a keyboard layout, the low 32 bits of its `HKL` from
    `GetKeyboardLayoutList` (`hkl:04090409`, US English). Named by the language's localized display
    name (`LOCALE_SLOCALIZEDDISPLAYNAME`), with the hex digits added for a layout that is not the
    language's default one.
  - A Korean layout (primary language 0x12) is listed as its IME's two modes instead:
    `hkl:<hex>:hangul` ("한국어 (한글)", `IME_CMODE_NATIVE` on) and `hkl:<hex>:alpha` ("한국어 (영문)",
    off). Any other suffix, a mode on a non-Korean layout or a Korean layout without a mode is not an
    id of this form.
  - Selecting: `ActivateKeyboardLayout` with the installed layout, then for a Korean mode
    `ImmSetOpenStatus` and `ImmSetConversionStatus` on the panel window's input context, changing
    only the `IME_CMODE_NATIVE` bit. The source in use is `GetKeyboardLayout(0)` plus that bit.
- Other platforms: nothing is listed or switched.

## Settings window

A sidebar of links to its sections, in this order, and one section at a time beside it; the URL
hash (`#general`, `#shortcuts`, `#clipboard`, `#scripts`, `#quicklinks`, `#web-search`, `#about`)
picks it, and none (or an unknown one) means General. Only the section scrolls, starting at its top;
the save bar stays at the bottom of the window. Sections not shown stay in the form, so unsaved edits
and text typed but not added are kept while moving between them. Each section is groups of rows,
label on the left and control on the right, with no explanatory text beyond a few format notes.
Everything except clearing clipboard history and showing the script folder is saved with the form's
Save button.

When Save is refused, the window shows the section that says why and focuses its first invalid
field, or its heading: the section holding a field that stopped the form, or Shortcuts when the core
refused the save for a shortcut (`shortcut_unavailable`, or `invalid_settings` while the shortcuts
are what changed). While `unavailableShortcuts` is not empty, the Shortcuts link is marked (named
"Shortcuts (needs attention)") and every other section starts with a notice linking to it; a window
opened with no section in its URL (as the core opens it at launch) shows Shortcuts.

- **General**: launch at login; **Language** (_System language_ / _시스템 언어_ in the window's
  language, then _English_ and _한국어_, each in its own language); **Input source when the panel
  opens**: _Don't change_ (null) and the sources of `list_input_sources`. A stored source the list
  does not have is still shown ("… (not available)") with a warning that the switch is skipped;
  while the list loads or if it fails, the stored id is shown as it is (a failure says so).
  The window's own language follows the saved setting, not the unsaved choice.
- **Shortcuts**: every global shortcut, in five groups: Search (`togglePanel`, `fileSearch`,
  `clipboardHistory`), halves with maximize and center, moving to the next or previous display,
  quarters, and thirds. Rows under a group show a short label ("Bottom right"); the field's
  accessible name stays the full one ("Window: bottom right quarter"). Each field records a key
  combination by physical key; ✕ disables it and the reset button puts back the platform's default. A shortcut in
  `unavailableShortcuts` shows why and how to free it (Spotlight for ⌘Space); running window
  managers (`windowManagers`) are named.
- **Clipboard history**: recording on or off, `maxDays` (1–365) and `maxItems` (1–5000), and
  `excludedApps`: remove an entry, add one by typing (trimmed; the same entry in any case once), pick
  an app with `choose_excluded_app`, or reset to the defaults. A retention field holding anything but
  a whole number in range says so, and Save sends nothing until it is fixed. Likewise an app
  typed but not added, or a quicklink typed or being edited but not added or updated: Save says
  so and sends nothing, rather than saving without it. _Clear clipboard
  history…_ asks in place (Cancel focused, Esc cancels) and calls `clipboard_clear`.
- **Script commands**: the folder in use, or the form's unsaved choice with "Takes effect when you
  save"; _Choose folder…_ (`choose_script_folder`), _Show in Finder/Explorer_ (`open_script_folder`,
  disabled while a new folder is unsaved; see `open_script_folder`) and _Use default folder_. The shared-folder warning and the
  left-out files.
- **Quicklinks**: the list with move up and down, edit and remove; one form adds a link or, after
  Edit, changes that one (Esc cancels). Links left out at launch (`droppedQuicklinks`) are counted at
  the top of the window.
- **Web search**: the engine (Google, Naver, DuckDuckGo, Bing, Custom URL or Off). Custom URL shows
  a field for the template, checked as you type; Save sends nothing while the custom engine is
  chosen and its URL is not valid. Below it, **Translation site** (`translator`: Google Translate /
  Google 번역, Papago / 파파고, DeepL) with a hint on `tr` and `번역`.
- **About**: the version (from `package.json`, kept equal to `tauri.conf.json` and `Cargo.toml` by
  a test) and the MIT license.

The form follows saves from elsewhere field by field (`rebaseDraft`): fields the user has not edited
take the new values, edits stay.
