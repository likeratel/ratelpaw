export const en = {
  "app.name": "ratelpaw",
  "common.errorWithDetail": "{summary} {detail}",

  "panel.label": "ratelpaw",
  "panel.search": "Search",
  "panel.placeholder": "Search apps and commands…",
  "panel.filesMode": "Files",
  "panel.filesSearch": "Search files",
  "panel.filesPlaceholder": "Search files by name…",
  "panel.filesHint": "Type to search files.",
  "panel.results": "Results",
  "panel.empty": "Nothing matches; try a shorter word.",
  "panel.loading": "Searching…",
  "panel.searchFailed": "Couldn't search.",
  "panel.runFailed": "Couldn't run “{title}”.",
  "panel.hideFailed": "Couldn't close the panel.",
  "panel.hint.run": "Run",
  "panel.hint.close": "Close",
  "panel.kind.command": "Command",
  "panel.kind.app": "App",
  "panel.kind.file": "File",
  "panel.hint.revealFinder": "Show in Finder",
  "panel.hint.revealExplorer": "Show in Explorer",
  "panel.revealFailed": "Couldn't show “{title}” in its folder.",
  "panel.windowFailed": "Couldn't arrange the window.",
  "panel.windowMissed": "The last window command didn't work: {detail}",
  "panel.kind.script": "Script",
  "panel.kind.quicklink": "Quicklink",
  "panel.kind.web": "Web",
  "panel.kind.setting": "Setting",
  "panel.kind.translate": "Translation",
  "panel.section.web": "Web search",
  "panel.section.app": "Apps",
  "panel.section.file": "Files",
  "panel.section.command": "Commands",
  "panel.section.script": "Scripts",
  "panel.section.quicklink": "Quicklinks",
  "panel.section.setting": "Settings",
  "panel.section.settingMac": "System Settings",
  "panel.section.translate": "Translate",
  "panel.noLocal": "Nothing on this computer matches; search the web below.",
  "panel.hint.quickRun": "Quick run",
  "panel.hint.clipboard": "Clipboard history",
  "panel.hint.argument": "Argument",
  "panel.hint.back": "Back",
  "panel.hint.copy": "Copy",
  "panel.argumentFor": "Argument for {title}",
  "panel.argumentNeeded": "Type something to open “{title}”.",
  "panel.scriptRunning": "Running “{title}”…",
  "panel.scriptMissed": "The last script didn't succeed: {detail}",
  "output.label": "Output of {title}",

  "permission.title": "Allow ratelpaw to move windows",
  "permission.why":
    "Window shortcuts and commands move other apps' windows, which macOS allows only for apps turned on under Privacy & Security › Accessibility.",
  "permission.note":
    "If ratelpaw is already on the list but still can't, remove it with − and add the ratelpaw app again with + (needed after installing a new build).",
  "permission.open": "Open System Settings",
  "permission.close": "Close",
  "permission.granted": "Allowed. You can move windows now.",
  "permission.openFailed": "Couldn't open System Settings.",
  "permission.closeFailed": "Couldn't close this window.",
  "output.exitCode": "Exit code {code}",
  "output.timedOut": "Stopped after {seconds} seconds",
  "output.signal": "Ended by a signal",
  "output.empty": "No output.",
  "output.truncated": "Only the first 64 KB of output is shown.",
  "output.copy": "Copy output",
  "output.copied": "Output copied.",
  "output.copyFailed": "Couldn't copy the output.",

  "clipboard.label": "Clipboard history",
  "clipboard.search": "Search clipboard history",
  "clipboard.placeholder": "Search clipboard history…",
  "clipboard.items": "Clipboard items",
  "clipboard.preview": "Preview",
  "clipboard.actions": "Item actions",
  "clipboard.loading": "Loading…",
  "clipboard.empty":
    "Nothing copied yet. Text and images you copy appear here.",
  "clipboard.noMatches": "No matching items",
  "clipboard.loadFailed": "Couldn't load clipboard history.",
  "clipboard.imageSize": "Image, {width}×{height}",
  "clipboard.characters": "{count} characters",
  "clipboard.truncated": "Showing the first {shown} of {count} characters.",
  "clipboard.unknownApp": "Unknown app",
  "clipboard.meta.source": "Copied from",
  "clipboard.meta.copied": "Copied",
  "clipboard.meta.content": "Content",
  "clipboard.pause": "Pause recording",
  "clipboard.resume": "Resume recording",
  "clipboard.paused": "Recording is paused: new copies are not saved.",
  "clipboard.recordingFailed": "Couldn't change recording.",
  "clipboard.hint.paste": "Paste",
  "clipboard.hint.copy": "Copy",
  "clipboard.hint.delete": "Delete",
  "clipboard.hint.clear": "Clear all",
  "clipboard.hint.close": "Close",
  "clipboard.action.paste": "Paste",
  "clipboard.action.delete": "Delete",
  "clipboard.action.clearAll": "Clear all…",
  "clipboard.confirmClear":
    "Delete every item in clipboard history? This can't be undone.",
  "clipboard.confirmClearAction": "Delete all",
  "clipboard.cancel": "Cancel",
  "clipboard.openAccessibility": "Open Accessibility settings",
  "clipboard.pasteNeedsPermission":
    "↵ only copies until ratelpaw has the Accessibility permission.",
  "clipboard.permissionFailed": "Couldn't open the Accessibility settings.",
  "clipboard.copyFailed": "Couldn't put the item on the clipboard.",
  "clipboard.deleteFailed": "Couldn't delete the item.",
  "clipboard.clearFailed": "Couldn't clear clipboard history.",

  "settings.title": "ratelpaw settings",
  "settings.loading": "Loading settings…",
  "settings.loadFailed": "Couldn't load settings.",
  "settings.unreadable":
    "Your settings file couldn't be read, so the defaults below are in use. Until you save, clipboard history keeps items for up to 365 days (5,000 items) instead of expiring them sooner.",
  "settings.save": "Save",
  "settings.saving": "Saving…",
  "settings.saved": "Settings saved.",
  "settings.saveFailed": "Settings were not saved.",
  "settings.unsaved": "Unsaved changes",

  "settings.shortcuts": "Shortcuts",
  "settings.shortcutsHint":
    "Press these anywhere to open the search panel, file search or clipboard history, or to arrange the window in front. Keys are read by position, so the input language doesn't matter.",
  "settings.shortcut.togglePanel": "Open ratelpaw",
  "settings.shortcut.disabled": "Disabled",
  "settings.shortcut.recording": "Press keys…",
  "settings.shortcut.clear": "Disable {name}",
  "settings.shortcut.needsModifier":
    "Add Command, Control or Option/Alt to the key.",
  "settings.shortcut.unsupported": "That key can't be used in a shortcut.",
  "settings.shortcut.unavailable":
    "{shortcut} isn't working: another app is using it, so ratelpaw couldn't register it. Open ratelpaw from the menu bar icon until this is fixed.",
  "settings.shortcut.spotlight":
    "Spotlight uses ⌘Space. To give it to ratelpaw, open System Settings › Keyboard › Keyboard Shortcuts › Spotlight, turn off “Show Spotlight search”, then press Save here.",
  "settings.shortcut.finderSearch":
    "Possibly Finder's search window shortcut, or another app. If it's Finder's, open System Settings › Keyboard › Keyboard Shortcuts › Spotlight, turn off “Show Finder search window”, then press Save here. Otherwise quit or reconfigure the app that uses it, or record a different shortcut.",
  "settings.shortcut.otherApp":
    "Quit or reconfigure the app that uses it, then press Save here, or record a different shortcut.",

  "settings.shortcut.clipboardHistory": "Open clipboard history",
  "settings.shortcut.unavailableClipboard":
    "{shortcut} isn't working: another app is using it, so ratelpaw couldn't register it. Until this is fixed, open clipboard history with the “Clipboard history” command in the search panel.",
  "settings.shortcut.fileSearch": "Search files",
  "settings.shortcut.unavailableFileSearch":
    "{shortcut} isn't working: another app is using it, so ratelpaw couldn't register it. Until this is fixed, search files with the “Search files” command in the search panel.",
  "settings.shortcut.windowLeftHalf": "Window: left half",
  "settings.shortcut.windowRightHalf": "Window: right half",
  "settings.shortcut.windowTopHalf": "Window: top half",
  "settings.shortcut.windowBottomHalf": "Window: bottom half",
  "settings.shortcut.windowMaximize": "Window: maximize",
  "settings.shortcut.windowCenter": "Window: center",
  "settings.shortcut.windowNextDisplay": "Window: next display",
  "settings.shortcut.windowTopLeftQuarter": "Window: top left quarter",
  "settings.shortcut.windowTopRightQuarter": "Window: top right quarter",
  "settings.shortcut.windowBottomLeftQuarter": "Window: bottom left quarter",
  "settings.shortcut.windowBottomRightQuarter": "Window: bottom right quarter",
  "settings.shortcut.windowFirstThird": "Window: first third",
  "settings.shortcut.windowCenterThird": "Window: center third",
  "settings.shortcut.windowLastThird": "Window: last third",
  "settings.shortcut.windowFirstTwoThirds": "Window: first two thirds",
  "settings.shortcut.windowLastTwoThirds": "Window: last two thirds",
  "settings.shortcut.unavailableWindow":
    "{shortcut} isn't working: another app is using it, so ratelpaw couldn't register it. Until this is fixed, use the window commands in the search panel.",
  "settings.windowManagerRunning":
    "{app} is running; the window shortcuts may overlap.",
  "settings.clipboard": "Clipboard history",
  "settings.clipboard.record": "Record clipboard history",
  "settings.clipboard.hint":
    "Text and images you copy are kept unencrypted in ratelpaw's data folder on this computer, for {days} days or the last {items} items. Copies the app marks as private, and copies made while an excluded app is in front, are not saved. Some passwords are still recorded, such as those copied from a browser extension or a command-line tool: see Limits in the README.",

  "settings.scripts": "Script commands",
  "settings.scripts.hint":
    "Scripts in this folder with a comment line like “# @ratelpaw.title My Script” near the top appear in the search panel. On macOS they must be executable (chmod +x) and not writable by other users.",
  "settings.scripts.folder": "Folder",
  "settings.scripts.shared":
    "This folder is inside Downloads, a synced folder (iCloud Drive, Dropbox, OneDrive, …) or a folder other accounts share. Files that arrive there could become commands; use a folder only you write to.",
  "settings.scripts.leftOut": "{count} files were left out: {files}.",
  "settings.scripts.leftOut.outsideFolder": "{file} (links outside the folder)",
  "settings.scripts.leftOut.unsafeFile": "{file} (chmod go-w needed)",
  "settings.scripts.leftOut.unsafeFolder":
    "{file} (a folder it links through needs chmod go-w)",
  "settings.quicklinks.dropped":
    "{count} quicklinks could not be loaded and were left out. They stay in the settings file until you save here; until then, pausing clipboard recording lasts for this session only.",
  "settings.quicklinks": "Quicklinks",
  "settings.quicklinks.hint":
    "Links you open from the search panel. Put {query} where the text you type should go; type the keyword, a space and the text to open it at once. Only http, https and mailto links are allowed.",
  "settings.quicklinks.empty": "No quicklinks yet.",
  "settings.quicklinks.list": "Your quicklinks",
  "settings.quicklinks.name": "Name",
  "settings.quicklinks.url": "URL",
  "settings.quicklinks.keyword": "Keyword (optional)",
  "settings.quicklinks.add": "Add quicklink",
  "settings.quicklinks.remove": "Remove {name}",
  "settings.quicklinks.problem.name": "Enter a name of up to 100 characters.",
  "settings.quicklinks.problem.scheme":
    "Only http://, https:// and mailto: links are allowed.",
  "settings.quicklinks.problem.invalid": "That isn't a valid link.",
  "settings.quicklinks.problem.host":
    "{query} can't be part of the link's address (host); put it in the path or after ?.",
  "settings.quicklinks.problem.spaces":
    "A link can't contain spaces; write them as %20.",
  "settings.quicklinks.problem.length":
    "Enter a link of up to 2048 characters.",
  "settings.quicklinks.problem.keyword":
    "A keyword is up to 32 characters without spaces, and two quicklinks can't share one.",
  "settings.quicklinks.problem.full": "You can have up to 100 quicklinks.",

  "settings.general": "General",
  "settings.launchAtLogin": "Open ratelpaw at login",
  "settings.language": "Language",
  "settings.language.system": "System language",
  "settings.inputSource": "Input source when the panel opens",
  "settings.inputSource.hint":
    "While the panel is open ratelpaw switches to this input source, and switches back to the one you used before when it closes.",
  "settings.inputSource.none": "Don't change",
  "settings.inputSource.goneOption": "{id} (not available)",
  "settings.inputSource.gone":
    "The input source you chose isn't available on this computer anymore, so ratelpaw leaves the input source alone. Choose another one or “Don't change”.",
  "settings.inputSource.loadFailed": "Couldn't list the input sources.",
  "settings.inputSource.empty":
    "There are no input sources to choose from on this computer.",
  "settings.sections": "Sections",
  "settings.invalid": "Fix the fields marked above before saving.",
  "settings.pending":
    "An excluded app or quicklink you typed hasn't been added yet. Before saving, add it or clear the fields; while editing a quicklink, finish or cancel the edit.",
  "settings.shortcut.reset": "Reset {name} to {shortcut}",
  "settings.shortcut.resetDisabled": "Reset {name} to its default",

  "settings.clipboard.retention": "Retention",
  "settings.clipboard.maxDays": "Keep items for (days)",
  "settings.clipboard.maxItems": "Keep at most (items)",
  "settings.clipboard.numberProblem":
    "Enter a whole number from {min} to {max}.",
  "settings.clipboard.excluded": "Excluded apps",
  "settings.clipboard.excludedHint.macos":
    "Copies made while one of these apps is in front are not saved. The app in front is checked every 500 ms, so a copy followed by a quick switch to another app may still be saved (see Limits in the README). Apps are listed by bundle ID (for example com.1password.1password).",
  "settings.clipboard.excludedHint.windows":
    "Copies made while one of these apps is in front are not saved. The app in front is checked every 500 ms, so a copy followed by a quick switch to another app may still be saved (see Limits in the README). Apps are listed by program file name (for example 1Password.exe).",
  "settings.clipboard.excludedList": "Excluded apps ({count})",
  "settings.clipboard.excludedEmpty": "No apps are excluded.",
  "settings.clipboard.excludedNew.macos": "Bundle ID",
  "settings.clipboard.excludedNew.windows": "Program file name",
  "settings.clipboard.excludedAdd": "Add",
  "settings.clipboard.excludedChoose": "Choose app…",
  "settings.clipboard.excludedReset": "Reset to defaults",
  "settings.clipboard.excludedRemove": "Remove {app}",
  "settings.clipboard.excludedProblem.invalid":
    "Enter an app identifier of up to 255 characters, without control characters.",
  "settings.clipboard.excludedProblem.duplicate":
    "{app} is already in the list.",
  "settings.clipboard.excludedProblem.full":
    "The list can hold up to 100 apps.",
  "settings.clipboard.chooseFailed": "Couldn't choose an app.",
  "settings.clipboard.chooseRefused": "Couldn't use that app.",
  "settings.clipboard.clear": "Clear clipboard history…",
  "settings.clipboard.confirmClear":
    "Delete every item in clipboard history now? This can't be undone and doesn't wait for Save.",
  "settings.clipboard.confirmClearAction": "Delete all",
  "settings.clipboard.cancel": "Cancel",
  "settings.clipboard.clearing": "Clearing…",
  "settings.clipboard.cleared": "Clipboard history was cleared.",
  "settings.clipboard.clearFailed": "Couldn't clear clipboard history.",

  "settings.scripts.default": "Default folder",
  "settings.scripts.custom": "Chosen folder",
  "settings.scripts.pending": "Takes effect when you save.",
  "settings.scripts.choose": "Choose folder…",
  "settings.scripts.openFinder": "Show in Finder",
  "settings.scripts.openExplorer": "Show in Explorer",
  "settings.scripts.openPending": "Save first to show the new folder.",
  "settings.scripts.useDefault": "Use default folder",
  "settings.scripts.chooseFailed": "Couldn't use that folder.",
  "settings.scripts.openFailed": "Couldn't show the script folder.",
  "settings.scripts.leftOutMore":
    "{count} files were left out: {files}, and {more} more.",

  "settings.quicklinks.edit": "Edit {name}",
  "settings.quicklinks.moveUp": "Move {name} up",
  "settings.quicklinks.moveDown": "Move {name} down",
  "settings.quicklinks.editing": "Editing “{name}”",
  "settings.quicklinks.newLink": "New quicklink",
  "settings.quicklinks.update": "Update quicklink",
  "settings.quicklinks.cancelEdit": "Cancel",

  "settings.webSearch": "Web search",
  "settings.webSearch.hint":
    "When you type in the search panel, web search items for your text follow the results: one for your default browser, then one for each other browser. Nothing is sent while you type; the search opens in the browser only when you run an item.",
  "settings.webSearch.engine": "Search engine",
  "settings.translator": "Translation site",
  "settings.translator.hint":
    "Type tr or 번역, a space and some text to translate it on this site: Korean into English, anything else into Korean. Nothing is sent until you run the row.",
  "settings.translator.google": "Google Translate",
  "settings.translator.papago": "Papago",
  "settings.translator.deepl": "DeepL",
  "settings.webSearch.engine.google": "Google",
  "settings.webSearch.engine.naver": "Naver",
  "settings.webSearch.engine.duckDuckGo": "DuckDuckGo",
  "settings.webSearch.engine.bing": "Bing",
  "settings.webSearch.engine.custom": "Custom URL",
  "settings.webSearch.engine.off": "Off",
  "settings.webSearch.customUrl": "Search URL",
  "settings.webSearch.problem.empty":
    "Enter a search URL with {query} where the text you type should go.",
  "settings.webSearch.problem.scheme":
    "A search URL must start with http:// or https://.",
  "settings.webSearch.problem.query":
    "Put {query} where the text you type should go.",
  "settings.webSearch.problem.length":
    "Enter a search URL of up to 2048 characters.",

  "settings.about": "About",
  "settings.about.version": "Version {version}",
  "settings.about.description":
    "A keyboard launcher that works offline. It uses the network only when you run a quicklink or a web search item.",
  "settings.about.license": "MIT License",
  "settings.about.copyright":
    "Copyright © 2026 likeratel and ratelpaw contributors",
  "settings.about.font":
    "Font: Pretendard, © 2021 Kil Hyung-jin, SIL Open Font License 1.1",
} as const;

export type MessageKey = keyof typeof en;
