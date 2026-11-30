# ratelrun

English · [한국어](README.ko.md)

CI: pending. The repository has a `verify.yml` workflow for macOS and Windows, but it has not run yet (nothing has been published), so there is no build badge.

<img src="src-tauri/icons/128x128@2x.png" alt="ratelrun icon (placeholder): a yellow magnifying glass on a dark square" width="120" />

> **Made with AI.** I wrote the requirements and decide what goes in. Everything else, meaning all of the code, the tests and this documentation, was written by AI in sessions with [Claude Code](https://claude.com/claude-code).

ratelrun is a keyboard launcher for macOS. Press one shortcut, type a few letters, and open an app, a file, a script of your own or a web search; it also keeps a clipboard history and moves windows to halves of the screen. Search understands Korean: initial consonants (`ㅋㄹ`), syllables still being typed, and text typed with the wrong keyboard layout (`ㅊㅗㄱㅐㅡㄷ` for chrome). It lives in the menu bar (system tray on Windows), needs no account, and uses the network only when you open a quicklink. Built with Tauri 2, React, TypeScript, and Rust.

> **Verification status.** Checked by unit tests (Rust and TypeScript), browser tests of the UI against an in-memory stand-in for the core, and a local macOS debug build of the app. The real shortcuts, pasting, window moves and the settings window have **not yet been tried by hand** in the app: that review is pending. Windows has never been built or run; the Windows code is only type-checked on a Mac. See [Limits](#limits).

## Contents

- [Why I built this](#why-i-built-this)
- [Install](#install)
- [Quick start](#quick-start)
- [Features](#features)
- [Shortcuts](#shortcuts)
- [Permissions (macOS)](#permissions-macos)
- [Privacy](#privacy)
- [Limits](#limits)
- [Development](#development)
- [License](#license)

## Why I built this

_Draft: the author will revise this section._

Two things. First, the launchers I tried did not get along with Korean input: a shortcut pressed while the Korean input source was on did nothing or typed a letter, and searching meant switching to English first. ratelrun reads shortcuts by physical key and matches Korean the way it is typed, so the input source does not matter. Second, I wanted something local, free and light: no account, no subscription, no cloud, nothing sent anywhere, and a small native app rather than a large one.

## Install

**No release has been published yet.** For now ratelrun has to be built from source (macOS 12 or later; see [Development](#development) for the tools):

```sh
pnpm install --frozen-lockfile
pnpm tauri build --bundles app
```

The app is written to `src-tauri/target/release/bundle/macos/ratelrun.app`. Move it to `/Applications` and open it. A local build is not signed with a Developer ID or notarized. Keep only that one copy: a second copy (including the one left in `target/`) shows up in Spotlight and in ratelrun's own app search.

## Quick start

1. Open ratelrun. An icon appears in the menu bar; there is no Dock icon.
2. The panel's shortcut is **⌘Space**, which macOS gives to Spotlight. While Spotlight holds it, ratelrun cannot register it and opens the settings window at launch, explaining how to turn Spotlight's shortcut off (System Settings › Keyboard › Keyboard Shortcuts › Spotlight). Do that and press **Save**, or record a different shortcut. Until then, open the panel from the menu bar icon.
3. Type to search, move with **↑ ↓**, press **↩** to open. **Esc** or clicking elsewhere hides the panel.
4. Press **⌘⌃V** for clipboard history, and **⌃⌥←/→** to put the front window on a half of the screen. Opening clipboard history needs no permission; pasting an item into the previous app and moving windows need Accessibility ([Permissions](#permissions-macos)).

The menu bar icon offers _Open ratelrun_, _Settings…_ and _Quit ratelrun_ (in Korean when the system language is Korean).

## Features

### Search

- **Apps** in `/Applications`, `/System/Applications` and `~/Applications` (three folder levels deep), found by the name Spotlight shows in your language, the bundle name, and their English and Korean names when the app provides them. On Windows: the Start menu's shortcuts.
- **Files** through Spotlight, from two characters on: your home folder's visible folders (not `~/Library`) and iCloud Drive. On Windows: files in Desktop, Documents and Downloads (four folder levels, 20,000 files).
- **Korean.** Initial consonants (`ㄱㅅㄱ` → 계산기), a syllable still being composed (`계사` → 계산기), and text typed with the other layout, both ways (`ㅊㅗㄱㅐㅡㄷ` → Chrome, `rPtksrl` → 계산기). Results update while a syllable is being composed.
- **Ranking.** Better matches first; among equally good matches, what you open often (the boost halves every two weeks without use).
- **⌘↩** shows the selected app, file or script in Finder.

### Clipboard history

- Text and images, kept for 30 days or 500 items by default (both can be changed). Search, preview, paste into the app you were using, copy, delete, clear all, and pause recording.
- Copies marked private by password managers, and copies made while an excluded app is in front, are not saved. The default exclusions are common password managers; the list can be edited in Settings. See [Privacy](#privacy) for what this does and does not catch.

### Window management

Left, right, top or bottom half, maximize, center, or move to the next display, for the front window. From the launcher (type `window` or `창`) or with the global shortcuts below.

### Script commands

Put a script with a header comment in the script folder and it becomes a command:

```sh
#!/bin/sh
# @ratelrun.title Say Hello
# @ratelrun.argument Name
echo "Hello, ${1:-world}!"
```

Other fields: `@ratelrun.description`, `@ratelrun.mode` (`output`, the default, shows what it printed; `silent` just runs), `@ratelrun.keywords` and `@ratelrun.timeout` (seconds, 1–300, default 30). Scripts run directly, never through a shell command line, with the argument as one argument. The default folder is `~/Library/Application Support/dev.harry.ratelrun/scripts`.

Safety rules, checked again right before every run:

- macOS: the script and the script folder must belong to you (or root) and not be writable by group or others (`chmod go-w`), and the script must be executable (`chmod +x`). Every folder above the script folder, up to `/`, must also belong to you (or root) and not be writable by group or others, unless it is sticky like `/tmp`; otherwise someone could swap the folder.
- Windows: the script folder must be inside your user folder (`%USERPROFILE%`).
- A link in the folder is followed only if it stays inside the folder.
- A script folder inside Downloads, a synced folder (iCloud Drive, Dropbox, OneDrive) or a folder other accounts share is **not refused**, but Settings warns about it: files that arrive there could become commands.
- Files that fail these checks are listed in Settings. File names shown there and written to the log have control and invisible formatting characters spelled out (`\u{202e}`), so a name cannot disguise itself or forge a log line.

### Quicklinks

A name, an `http`, `https` or `mailto` URL with `{query}` where your text goes, and an optional keyword: `g rust` opens `https://www.google.com/search?q=rust`. There are none by default.

### Settings

Open **Settings…** from the menu bar icon, or with the `settings` (or `설정`) command.

- **General**: open at login.
- **Shortcuts**: all nine global shortcuts. Click a field and press the keys; ✕ turns a shortcut off, the arrow puts back the default. A shortcut another app holds is marked with what to do.
- **Clipboard history**: recording, how long and how many items to keep, the excluded apps (type a bundle ID, or _Choose App…_ to pick one in a file dialog), and _Clear Clipboard History…_.
- **Script commands**: choose the folder in a folder dialog, show it in Finder, or go back to the default.
- **Quicklinks**: add, edit, remove and reorder.
- **About**: version and license.

The interface is in English or Korean, following the system language.

## Shortcuts

### Anywhere

These can be changed or turned off in Settings.

| Action | macOS | Windows |
| --- | --- | --- |
| Open or hide the search panel | `⌘Space` | `Alt+Space` |
| Clipboard history | `⌘⌃V` | `Alt+Shift+V` |
| Window: left / right half | `⌃⌥←` / `⌃⌥→` | `Ctrl+Alt+Shift+←` / `→` |
| Window: top / bottom half | `⌃⌥↑` / `⌃⌥↓` | `Ctrl+Alt+Shift+↑` / `↓` |
| Window: maximize | `⌃⌥↩` | `Ctrl+Alt+Shift+Enter` |
| Window: center | `⌃⌥C` | `Ctrl+Alt+Shift+Home` |
| Window: next display | `⌃⌥⌘→` | `Ctrl+Alt+Shift+PageDown` |

### In the panel

Keys work by physical position, so they do the same with the Korean input source on.

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move the selection |
| `↩` | Open the selection |
| `⌘1`–`⌘9` | Open the n-th result |
| `⌘↩` | Show in Finder (apps, files, scripts) |
| `Tab` | Type an argument for a script or quicklink that takes one |
| `Esc` | Hide the panel |

### In clipboard history

| Key | Action |
| --- | --- |
| `↩` | Paste into the previous app |
| `⌘↩` | Copy only |
| `⌘⌫` | Delete the item |
| `⌘⇧⌫` | Clear all (asks first) |
| `Esc` | Back to the launcher |

On Windows, `Ctrl` or `Alt` takes the place of `⌘`.

## Permissions (macOS)

| Permission | Used for | Without it |
| --- | --- | --- |
| Accessibility | Pasting a clipboard item into the previous app (ratelrun presses ⌘V for you), and moving and resizing other apps' windows | `↩` in clipboard history only copies, and window commands fail with a message; everything else works |

- ratelrun never asks on its own. Clipboard history and a failed window command offer an **Open Accessibility Settings** button; turn ratelrun on under System Settings › Privacy & Security › Accessibility.
- The permission is used only for those two things. ratelrun does not read keystrokes.
- macOS ties the permission to the app's code signature, so a rebuilt local app may need it granted again.

## Privacy

- **No network.** ratelrun sends nothing anywhere. The one exception is opening a quicklink, which hands the URL (with what you typed) to your browser or mail app; there is no quicklink by default.
- **Clipboard history is stored unencrypted** in a local SQLite database: `~/Library/Application Support/dev.harry.ratelrun/clipboard.sqlite3` (Windows `%APPDATA%\dev.harry.ratelrun\clipboard.sqlite3`). On macOS the file is readable by your account only, but anyone or anything that can read your files can read your history. Deleting uses SQLite's secure delete and clearing compacts the file; copies the system keeps elsewhere (backups, freed disk blocks) are out of ratelrun's reach.
- **What is not recorded:** copies marked concealed or transient by the app that made them (macOS) or excluded from clipboard history (Windows), and copies made while an app in your exclusion list is in front. **Limits of these rules:**
  - Passwords copied from a password manager's **browser extension or command-line tool** are recorded, because the app in front is the browser or terminal and such copies usually carry no marker. ratelrun deletes an item again if the clipboard is emptied within 120 seconds, which catches tools that clear the clipboard; a tool that restores the previous content instead is not caught. Pause recording before copying secrets this way, or delete the item afterwards.
  - The app in front is checked every 500 ms, not followed continuously. A copy in an excluded app followed by switching through two other apps within half a second is attributed to the last of them.
  - Windows: Store (UWP) apps all appear as `ApplicationFrameHost.exe`, so they cannot be excluded by name.
- Clipboard contents, script output and arguments are never written to the log.
- Settings are in `settings.json` in the same folder; launch counts used for ranking in `usage.json` (result ids and counts, no queries).

## Limits

**Not verified**

- **The GUI has not been tried by hand yet (review pending).** The panel and settings window are covered by browser tests against a stand-in core; real shortcuts, pasting, window moves and the settings window's dialogs still need a person at the keyboard.
- **Windows** has never been built or run. A CI workflow for macOS and Windows exists but has not run yet; on a Mac the Windows code is only type-checked (`cargo clippy --target x86_64-pc-windows-msvc`).

**Known behaviour**

- macOS cannot tell ratelrun when another app such as Rectangle, Moom or Loop uses the same window shortcut; both may respond. Settings names the known window managers that are running.
- macOS file search matches the literal text only: initial consonants and wrong-layout readings find apps and commands but no files.
- Google Chrome has no Korean name in its bundle, so `크롬` does not find it (`chrome` and `ㅊㅗㄱㅐㅡㄷ` do).
- Pasting sends the ⌘V of the US layout's V key; with Dvorak and similar layouts the key pressed is not ⌘V, so paste yourself.
- Scripts started while ratelrun was opened from Finder or the Dock get the system's short `PATH`, so `#!/usr/bin/env node` may not find a `node` installed elsewhere (Homebrew, nvm). Use the full path in the `#!` line.
- Script folder rules: on macOS a folder whose owners or permissions don't meet the safety rules above is refused, which can include folders on some external disks; on Windows only folders inside your user folder are allowed. Windows access lists (DACL/ACL) are not checked.
- Images are decoded inside the app; a decoder bug that panics on a crafted image would quit ratelrun (the release build aborts on a panic).
- Scripts keep running if ratelrun quits while they run.
- The icon is a placeholder; ratel artwork comes later.
- Linux is not supported.

## Development

Prerequisites: Node.js 22, pnpm 10, and a current stable Rust toolchain.

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` alone opens the UI in a browser against an in-memory stand-in for the core (`http://localhost:1420/?view=panel` and `?view=settings`), which is what the browser tests use.

### Checks

```sh
pnpm check
pnpm test
pnpm exec playwright install chromium
pnpm test:e2e
pnpm build
pnpm format:check
cd src-tauri
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

The UI and the Rust core talk only through the commands and events in [CONTRACT.md](CONTRACT.md), which also describes every rule above in detail.

## License

[MIT](LICENSE)
