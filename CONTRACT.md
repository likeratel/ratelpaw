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
| `settings` | `index.html?view=settings` | Normal window, 600×640 (at least 420×360), created on demand. Titled "ratelpaw settings" / "ratelpaw 설정" by the system language. |

The app lives in the menu bar (macOS, no Dock icon) or the system tray (Windows). The tray menu has
_Open ratelpaw_ (shows the panel), _Settings…_ and _Quit ratelpaw_ (Korean: _ratelpaw 열기_, _설정…_,
_ratelpaw 종료_). Its language is chosen at launch like the UI's: the first of the system's preferred
languages that is Korean or English, else English. A tag counts only as a whole language code:
`ko`, `ko-KR` and `ko_KR` (any case) are Korean, `kok` (Konkani) is not. Closing the settings window never quits the app.

Only one instance runs. Launching the app again (a second process, or on macOS reopening the running
app from Finder or Spotlight) shows the panel, or the settings window while the `togglePanel` shortcut
is unavailable. If the stored shortcuts are invalid, or the `togglePanel` or `clipboardHistory`
shortcut cannot be registered at launch, the settings window also opens. A window shortcut that
cannot be registered is only listed in `unavailableShortcuts` and explained in the settings window
when the user opens it (the launcher's window commands still work).

### Panel behaviour

- The `togglePanel` global shortcut shows the panel, or hides it when the panel is in front.
- Before showing, the core remembers the app that was in front. Hiding by the shortcut, by
  `hide_panel` (Esc) or after running a result gives that app the focus back, except for results that
  open a window of their own: the settings window, an opened app or file, or a Finder/Explorer window
  (`reveal_result`). Window commands hide the panel and give the focus back themselves, before they
  arrange that app's window (see _Window management_). When the panel loses focus (the user clicked
  elsewhere) it hides and leaves the focus where it is.
- `panel-shown` (`{ mode }`) is sent just before the panel appears; the UI then starts fresh in that
  mode: it clears the query, selects the first row and focuses the input. The `togglePanel` shortcut
  and a second launch show the `launcher`; the `clipboardHistory` shortcut shows `clipboard`.
- The `clipboardHistory` shortcut while the panel is in front sends `panel-mode-requested`
  (`{ mode: "clipboard" }`) instead: the UI switches to clipboard history, or hides the panel
  (`hide_panel`) if it shows clipboard history already. Running the `builtin:clipboard-history`
  result sends the same event and leaves the panel open. A request for the mode the UI entered less
  than 500 ms earlier is ignored rather than closing the panel (the launcher's Enter pressed twice).
- Showing the panel also rebuilds the app index (and the Windows file index) in the background when it
  is older than 60 seconds. The index is first built at launch; searches made before it is ready simply
  have no app rows.

## Types

```ts
type Platform = "macos" | "windows" | "linux";
type Locale = "en" | "ko";
type ShortcutAction =
  | "togglePanel" | "clipboardHistory"
  | "windowLeftHalf" | "windowRightHalf" | "windowTopHalf" | "windowBottomHalf"
  | "windowMaximize" | "windowCenter" | "windowNextDisplay";
type PanelMode = "launcher" | "clipboard";
type ResultKind = "command" | "app" | "file" | "script" | "quicklink" | "web";
type SearchEngine = "google" | "naver" | "duckDuckGo" | "bing" | "custom" | "off";

interface Settings {                  // persisted as settings.json in the app config dir
  version: 1;
  shortcuts: {                        // Tauri accelerator strings; "" disables the shortcut
    togglePanel: string;              // default "CmdOrCtrl+Space" on macOS, "Alt+Space" elsewhere
    // Default "CmdOrCtrl+Shift+C" (⌘⇧C) on macOS, "Alt+Shift+V" elsewhere. Added in unit 3.
    clipboardHistory: string;
    // Window management, added in unit 4. Defaults (macOS / elsewhere), see _Window management_:
    windowLeftHalf: string;           // "Ctrl+Alt+Left"  / "Ctrl+Alt+Shift+Left"
    windowRightHalf: string;          // "Ctrl+Alt+Right" / "Ctrl+Alt+Shift+Right"
    windowTopHalf: string;            // "Ctrl+Alt+Up"    / "Ctrl+Alt+Shift+Up"
    windowBottomHalf: string;         // "Ctrl+Alt+Down"  / "Ctrl+Alt+Shift+Down"
    windowMaximize: string;           // "Ctrl+Alt+Enter" / "Ctrl+Alt+Shift+Enter"
    windowCenter: string;             // "Ctrl+Alt+C"     / "Ctrl+Alt+Shift+Home"
    windowNextDisplay: string;        // "CmdOrCtrl+Ctrl+Alt+Right" (⌃⌥⌘→) / "Ctrl+Alt+Shift+PageDown"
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
  scriptsLeftOut: { fileName: string; reason: "outsideFolder" | "unsafeFile" | "unsafeFolder" }[];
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

interface ScriptOutput {              // what an output-mode script answers (see _Script commands_)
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

interface PanelModePayload { mode: PanelMode; }   // panel-shown, panel-mode-requested

interface ClipboardQuery {
  query: string;                      // at most 256 characters; "" lists everything
}

interface ClipboardItem {
  id: string;                         // a positive decimal number (1–19 digits); opaque to the UI
  kind: "text" | "image";
  text: string | null;                // text items: the first 2000 characters
  textLength: number | null;          // text items: length in characters
  image: {                            // image items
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
  pasteAllowed: boolean;              // macOS: Accessibility is granted; always true on Windows
}

interface PasteOutcome {
  pasted: boolean;
  // Why the item was only copied: "accessibility" (macOS permission missing), "noTarget" (no app
  // was in front before the panel opened) or "focusLost" (pasting failed after the panel closed,
  // and the user had moved on to another app, so the panel stayed closed). null when pasted.
  reason: "accessibility" | "noTarget" | "focusLost" | null;
}

interface IpcError { code: string; message: string; }   // rejected value of every command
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
(reading or changing the history, writing the clipboard or opening the Accessibility settings failed;
also a paste whose keystroke could not be sent), `accessibility_required` (macOS: a window command
needs the Accessibility permission), `window_command_failed` (the window could not be arranged; the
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
| `run_result` | `{ id: string, argument?: string \| null }` | `ScriptOutput \| null` | Panel only. `invalid_argument` for a malformed id, an argument that is not a string of at most 1024 characters without control characters, or an argument the result does not take (see `ResultArgument`; a quicklink with `{query}` needs a non-blank one); `unknown_result` for an id that no recent `search` returned or that its provider no longer knows (an app that was removed, a file that is gone, a script no longer in the folder). Runs the result, counts the run for ranking, then hides the panel (except `builtin:clipboard-history`, which keeps it open and sends `panel-mode-requested`, and window commands and scripts, which decide themselves). On failure the panel stays open and the error is returned; for window commands see _Window management_, for scripts _Script commands_. Only an output-mode script answers with something other than null. |
| `reveal_result` | `{ id: string }` | – | Panel only. Same id rules as `run_result`; `invalid_argument` for a result that is not `revealable`. Shows the app, file or script selected in Finder (macOS) or Explorer (Windows), then hides the panel. Not counted for ranking. |
| `hide_panel` | – | – | Hides the panel and gives focus back to the previous app. |
| `save_settings` | `{ settings: Settings }` | `Settings` | Settings window only (`invalid_argument` from any other window: the panel has no reason to change the script folder). Validates, re-registers global shortcuts, applies launch at login, persists, emits `settings-changed`. Unchanged shortcuts that failed earlier are only retried and never fail the call, so saving unchanged settings is how the user retries. On a new or changed shortcut that cannot be registered: rejects with `shortcut_unavailable` and leaves the previous settings in force. |
| `open_settings` | – | – | Hides the panel (keeping focus) and shows the settings window. |
| `quit_app` | – | – | |
| `clipboard_list` | `{ request: ClipboardQuery }` | `ClipboardPage` | Panel only. Items whose text or source app name contains the query (trimmed, NFC, case-insensitive), newest first. `clipboard_unavailable` if the database could not be opened. |
| `clipboard_paste` | `{ id: string }` | `PasteOutcome` | Panel only. See _Pasting_. |
| `clipboard_copy` | `{ id: string }` | – | Panel only. Puts the item on the clipboard, moves it to the top, then hides the panel and gives the previous app the focus back. |
| `clipboard_delete` | `{ id: string }` | – | Panel only. Deletes the item from the database. |
| `clipboard_clear` | – | – | Panel or settings window (`invalid_argument` from any other). Deletes every item and compacts the database file (`VACUUM`). Each window asks for confirmation in place first (never `window.confirm`); clearing from the settings window happens at once, not on Save. |
| `set_clipboard_recording` | `{ enabled: boolean }` | `Settings` | Pauses (`false`) or resumes recording. Changes only `clipboard.enabled` (no shortcut or launch-at-login step runs), persists it and emits `settings-changed`; `settings_save_failed` if it cannot be written. While the settings are defaults standing in for an unusable file, it is not persisted (see above). |
| `choose_script_folder` | – | `string \| null` | Settings window only. The core shows the system's folder dialog (attached to the settings window, starting in the folder in use) and answers with the folder picked, or null if cancelled. Nothing is saved: the form puts it in `scripts.folder` and saves it with the rest. A path that is not UTF-8 or breaks the `scripts.folder` rules is refused with `invalid_argument`. |
| `choose_excluded_app` | – | `string \| null` | Settings window only. The core shows the system's file dialog for an app (macOS `.app`, starting in `/Applications`; Windows `.exe`) and answers with what `clipboard.excludedApps` holds for it: macOS the bundle's `CFBundleIdentifier` from `Contents/Info.plist` (read only if it is a regular file of at most 4 MiB, the app index's limit; opened without blocking, so a FIFO swapped in is refused rather than waited on), which must be reverse-DNS characters only (`A-Z a-z 0-9 . -`); Windows the file name, which must end in `.exe` (any characters before it; the UI's check matches line separators too). Either must also fit `excludedApps`. `invalid_argument` otherwise; null if cancelled. The UI accepts an answer that is either form. |
| `open_script_folder` | – | – | Settings window only. Shows the script folder in use (not the form's unsaved one): macOS `open -R <folder>` (selected in its parent's Finder window), Windows `explorer.exe "<folder>"` (passed raw in quotes, since Explorer splits its command line on commas; a path holding `"` is refused, as for reveal), macOS with an argument list. It is never opened with its default handler, since a folder named `….app` would be launched. `open_failed` if it does not exist or cannot be shown. |
| `request_paste_permission` | – | – | Panel only, and only when the user asks (a button in clipboard history, or next to a window command's `accessibility_required` error). Hides the panel (keeping focus), asks macOS for Accessibility (`AXIsProcessTrustedWithOptions` with the prompt, which also lists ratelpaw in the pane) and opens System Settings › Privacy & Security › Accessibility. Pasting and window commands share this permission. Does nothing on Windows. |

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
| `builtin:open-settings` | Open ratelpaw settings / ratelpaw 설정 열기 | shows the settings window |
| `builtin:restart` | Restart ratelpaw / ratelpaw 다시 시작 | restarts the app |
| `builtin:quit` | Quit ratelpaw / ratelpaw 종료 | quits the app |
| `builtin:clipboard-history` | Clipboard history / 클립보드 기록 | switches the panel to clipboard history (the panel stays open) |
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

Kind `command`, subtitle "Window management" / "창 관리", not revealable. Found by their titles in
either language, a few keywords (`left`, `왼쪽`, `maximize`, `모니터`, …) and `window` / `창`, which
lists all of them. An empty query does not list them. Running one is described under _Window
management_.

## Apps (provider `app`)

Id `app:<absolute path>`. Running opens the app (macOS `open <path>` with an argument list; Windows
`ShellExecuteW` "open" on the shortcut). Revealable.

- macOS: `.app` bundles in `/Applications`, `/System/Applications` and `~/Applications`, up to three
  folder levels deep (so `Utilities` and vendor folders are included), without entering bundles or
  following folder links. The title is the name Spotlight shows in the user's language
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
found, and `404` for anything else; it never reads a path from the URL. The panel's CSP allows images from this scheme and the clipboard
thumbnail scheme only (besides `self` and `data:`).

## Files (provider `file`)

Id `file:<absolute path>`. Looked up only from 2 characters on; scores are halved so files rank below
apps and commands that match as well, and among equal matches shallower paths come first. At most 30
per query. Running opens the file with its default app; revealable. Hidden items, the insides of app
bundles and `node_modules`/`__pycache__` folders are left out.

- macOS: Spotlight (`MDQuery`, in-process; no `mdfind` process or shell) for names containing the
  query text literally (case-insensitive). Initial consonants and keyboard-layout readings are not
  sent to Spotlight, so `ㄱㅅㄱ` or `rPtksrl` find apps and commands but no files. It searches the
  visible folders in the home folder except `~/Library`, plus iCloud Drive; files directly in `~`
  itself are not searched. The query text is escaped for Spotlight's query language. It stops after
  1000 matches, after 1.2 s, or as soon as a newer search starts.
- Windows: an index of Desktop, Documents and Downloads, up to four folder levels and 20,000 files,
  built at launch and refreshed with the app index. Files deeper or past the limit are not found.
  Every indexed name is matched like apps (initials and layout readings included), and the best
  matches are kept.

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
  runs often). `Enter` opens it at once. Links without `{query}`, and a query holding a control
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
- There is no default quicklink. Opening a quicklink and running a web search item (see _Web
  search_) are the app's only network use, and only the user starts them: nothing is sent while
  typing.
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
- What ratelpaw itself puts on the clipboard (`clipboard_paste`, `clipboard_copy`) is recognized by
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

### Pasting

`clipboard_paste` puts the item on the clipboard first (a failure is returned and the panel stays
open), then:

- macOS without Accessibility (`AXIsProcessTrusted`, checked on every call, never prompting; the
  same permission also lets ratelpaw move other apps' windows, see _Window management_): the
  panel stays open and the answer is `{ pasted: false, reason: "accessibility" }`. The UI says the
  item was copied and must be pasted by hand, and offers a button for `request_paste_permission`.
- No app was in front before the panel opened: the panel stays open, `reason: "noTarget"`.
- Otherwise the panel hides, the previous app gets the focus back, and once it is in front (within
  1 s) the core presses ⌘V (macOS, a Quartz keyboard event; needs Accessibility) or Ctrl+V (Windows,
  `SendInput`). Just before the keystroke the core checks again that the previous app is in front.
  If the app does not come back in time, another app came to the front, or the keystroke cannot be
  sent, the item stays on the clipboard and:
  - if ratelpaw or the previous app is in front, the panel is shown again as it was (no
    `panel-shown`, so the UI keeps its view and shows the error) and the call fails with
    `clipboard_failed`;
  - otherwise the user has moved on and the panel does not take the focus from them: it stays
    hidden, the reason is logged, and the answer is `{ pasted: false, reason: "focusLost" }`. The
    UI says the item was copied but not pasted the next time the panel opens.

The UI ties each paste answer to the clipboard-history session that asked for it (one view, from
opening until the panel is reopened or the mode changes). If that session is still open the answer
shows there; otherwise it shows at once in the panel's current view (the launcher's footer or
clipboard history), and `focusLost` at the next opening.

⌘V is sent as the V key of the ANSI layout, so with a layout that moves V (Dvorak) it is not ⌘V.
Windows cannot send keystrokes to apps running as administrator.

### Keyboard (clipboard history)

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move the selection (wraps around) |
| `Enter` | Paste the selected item into the previous app (`clipboard_paste`) |
| `⌘Enter` (macOS), `Ctrl+Enter` or `Alt+Enter` (Windows) | Copy only (`clipboard_copy`) |
| `⌘⌫` (macOS), `Ctrl+Backspace` or `Alt+Backspace` (Windows) | Delete the selected item |
| `⌘⇧⌫` (macOS), `Ctrl+Shift+Backspace` or `Alt+Shift+Backspace` (Windows) | Clear all, after a confirmation in the panel (Cancel is focused; `Esc` cancels) |
| `Esc`, or `⌫` on an empty input | Back to the launcher |

Keys are matched by physical key and follow the IME rules of the launcher. Until the rows for the
current query (after the latest reload) have arrived, `Enter` and the other item keys wait and act on
the new rows; typing more or a failed list drops them, and nothing waits while the list has failed.
This includes keys typed ahead after the `clipboardHistory` shortcut opened the panel, before its
first rows arrive. When the view was opened from the launcher (by `builtin:clipboard-history`, or the
shortcut while the launcher is shown), item keys pressed before the first rows arrive or within
400 ms of opening are dropped instead, so the launcher's Enter pressed twice does not paste. The
auto-repeat of a held `Enter` or `⌫` is ignored. A key typed ahead after the shortcut acts on the
selection when the rows arrive, which is the first row (the newest item). The list, preview and buttons also work with the
mouse.

## Window management

Arranges the focused window of an app: the left, right, top or bottom half of the display's visible
area, the whole visible area (maximize; not the native full screen), centred (same size, shrunk to
the visible area if larger), or the next display (same position and size relative to the visible
area). The visible area leaves out the menu bar and Dock (macOS `NSScreen.visibleFrame`) or the
taskbar (Windows `rcWork`). A window is on the display it overlaps most (the nearest one if it
overlaps none); "next" goes through the displays left to right (top to bottom for a column) and
wraps around. Edges are rounded to whole device pixels, so two halves meet without a gap.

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
- Accessibility (macOS) is the permission ratelpaw already asks for to paste; with it, ratelpaw can
  also read and set other apps' window frames. It is used for nothing else.

### Steps and failures

1. macOS without Accessibility (`AXIsProcessTrusted`, checked every time, never prompting):
   `accessibility_required`. The panel says so and offers a button for `request_paste_permission`.
2. Launcher command: while the panel is still open, the core checks that there is a window and
   that the preset can apply: no app was in front, no focused window, a full-screen or minimized
   window, a sheet or other non-standard window (macOS role other than `AXWindow`, or subrole
   `AXSystemDialog`), a half or maximize for a dialog (macOS subrole `AXDialog`, Windows class
   `#32770`; dialogs may only be centred or moved to the next display), a window whose position
   cannot be set, a half or maximize for a window whose size cannot be set, a frame that is not
   finite or has no size, or "next display" with one display fail with `window_command_failed` and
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
panel shows it in its footer (in clipboard history too, when the panel was already in front), with
the Accessibility button for `accessibility_required`.

### Shortcuts

One global shortcut per preset (`Settings.shortcuts.window*`), registered like the others: one
that cannot be registered is listed in `unavailableShortcuts` and explained in the settings window
(the launcher commands still work).

- macOS defaults: ⌃⌥←/→/↑/↓ for the halves, ⌃⌥↩ maximize, ⌃⌥C center, ⌃⌥⌘→ next display. macOS may not detect conflicts with other
  window-management apps, and both apps may respond; the settings window names the known ones
  that are running (`Bootstrap.windowManagers`). VoiceOver uses ⌃⌥ with the arrows while it is on.
- Windows defaults: Ctrl+Alt+Shift with ←/→/↑/↓, Enter (maximize), Home (center) and PageDown
  (next display). Win+arrows are the system's Snap keys; Ctrl+Alt is AltGr on many layouts, so
  only keys that type no character are used; Shift keeps them clear of the Ctrl+Alt+arrow keys
  some graphics drivers use to rotate the screen. Visual Studio Code's column selection
  (Ctrl+Shift+Alt+arrows) is taken over while ratelpaw runs.

### Coordinates

macOS: Accessibility frames are in points with the origin at the top-left of the primary display
(y down); AppKit's screen frames have their origin at its bottom-left (y up) and are flipped
against the primary display's height. Displays to the left of or above the primary have negative
coordinates. Windows: physical pixels of the virtual screen; ratelpaw is per-monitor DPI aware, so
windows on monitors with different scales are measured in the same pixels.

## Settings window

One scrolling page with a sidebar of links to its sections (the one at the top of the window is marked), in this order. Everything except clearing clipboard
history and showing the script folder is saved with the form's Save button.

- **General**: launch at login.
- **Shortcuts**: all nine global shortcuts. Each field records a key combination by physical key;
  ✕ disables it and the reset button puts back the platform's default. A shortcut in
  `unavailableShortcuts` shows why and how to free it (Spotlight for ⌘Space); running window
  managers (`windowManagers`) are named.
- **Clipboard history**: recording on or off, `maxDays` (1–365) and `maxItems` (1–5000), and
  `excludedApps`: remove an entry, add one by typing (trimmed; the same entry in any case once), pick
  an app with `choose_excluded_app`, or reset to the defaults. A retention field holding anything but
  a whole number in range says so, and Save sends nothing until it is fixed. Likewise an app
  typed but not added, or a quicklink typed or being edited but not added or updated: Save says
  so and sends nothing, rather than saving without it. _Clear clipboard
  history…_ asks in place (Cancel focused, Esc cancels) and calls `clipboard_clear`. The hint says
  the history is unencrypted.
- **Script commands**: the folder in use, or the form's unsaved choice with "Takes effect when you
  save"; _Choose folder…_ (`choose_script_folder`), _Show in Finder/Explorer_ (`open_script_folder`,
  disabled while a new folder is unsaved; see `open_script_folder`) and _Use default folder_. The shared-folder warning and the
  left-out files.
- **Quicklinks**: the list with move up and down, edit and remove; one form adds a link or, after
  Edit, changes that one (Esc cancels). Links left out at launch (`droppedQuicklinks`) are counted at
  the top of the window.
- **Web search**: the engine (Google, Naver, DuckDuckGo, Bing, Custom URL or Off). Custom URL shows
  a field for the template, checked as you type; Save sends nothing while the custom engine is
  chosen and its URL is not valid.
- **About**: the version (from `package.json`, kept equal to `tauri.conf.json` and `Cargo.toml` by
  a test) and the MIT license.

The form follows saves from elsewhere field by field (`rebaseDraft`): fields the user has not edited
take the new values, edits stay. Below 520 px wide, the sidebar becomes a strip of links above the page and labels go above their fields.
