import { describe, expect, it, vi } from "vitest";
import {
  createFakeBridge,
  FAKE_CHOSEN_FOLDER,
  FAKE_TAKEN_SHORTCUTS,
} from "./fakeBridge";
import { fakeMatches, fakeMatchesWordStart } from "./fakeData";
import type { Bridge } from "./bridge";
import type {
  Locale,
  SearchResponse,
  SearchResult,
  SearchScope,
} from "./types";

let sequence = 0;

/** The rows other than the web search items, which follow every query. */
function found(results: readonly SearchResult[]): SearchResult[] {
  return results.filter((result) => result.kind !== "web");
}

/** A search as the panel sends it, with the next sequence. */
function find(
  bridge: Bridge,
  query: string,
  locale: Locale,
  scope: SearchScope = "apps",
): Promise<SearchResponse> {
  sequence += 1;
  return bridge.search({ query, locale, sequence, scope });
}

/** A search as the panel's file mode sends it. */
function findFiles(bridge: Bridge, query: string): Promise<SearchResponse> {
  return find(bridge, query, "en", "files");
}
import {
  bootstrapSchema,
  clipboardPageSchema,
  defaultSettings,
  type Settings,
} from "./types";

describe("fake bridge", () => {
  it("lists the built-in commands for an empty query", async () => {
    const bridge = createFakeBridge();
    const { results, complete } = await find(bridge, "", "en");
    expect(complete).toBe(true);
    expect(results.map((result) => result.id)).toEqual([
      "builtin:open-settings",
      "builtin:restart",
      "builtin:quit",
      "builtin:clipboard-history",
      "builtin:file-search",
      "builtin:screen-saver",
    ]);
  });

  it("finds commands in either language and titles them in the UI's", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "설정", "en");
    expect(found(results).map((result) => result.title)).toEqual([
      "Open RatelPaw settings",
    ]);
    const korean = await find(bridge, "quit", "ko");
    expect(korean.results[0].title).toBe("RatelPaw 종료");
  });

  it("says what each built-in command does, in the UI's language", async () => {
    const bridge = createFakeBridge();
    const subtitles = async (locale: Locale) =>
      (await find(bridge, "", locale)).results.map((result) => [
        result.id,
        result.subtitle,
      ]);
    expect(await subtitles("en")).toEqual([
      [
        "builtin:open-settings",
        "Change shortcuts, clipboard, scripts and more",
      ],
      ["builtin:restart", "Quit and start again"],
      ["builtin:quit", "Stop RatelPaw until you open it again"],
      ["builtin:clipboard-history", "Search what you copied"],
      ["builtin:file-search", "Find files by name"],
      ["builtin:screen-saver", "Show the screen saver now"],
    ]);
    expect(await subtitles("ko")).toEqual([
      ["builtin:open-settings", "단축키, 클립보드, 스크립트 등 설정 바꾸기"],
      ["builtin:restart", "종료한 뒤 다시 실행"],
      ["builtin:quit", "다시 열 때까지 RatelPaw 끄기"],
      ["builtin:clipboard-history", "복사한 내용 검색"],
      ["builtin:file-search", "이름으로 파일 찾기"],
      ["builtin:screen-saver", "지금 화면 보호기 켜기"],
    ]);
  });

  it("finds apps with icons in the launcher and files in file mode", async () => {
    const bridge = createFakeBridge();
    const results = found((await find(bridge, "safari", "en")).results);
    expect(results.map((result) => [result.kind, result.title])).toEqual([
      ["app", "Safari"],
    ]);
    expect(results[0].icon).toMatch(/^data:image\/svg\+xml,/);
    expect(results[0].revealable).toBe(true);
    const files = (await findFiles(bridge, "safari")).results;
    // File mode: files only, without web search items.
    expect(files.map((result) => [result.kind, result.title])).toEqual([
      ["file", "safari-bookmarks.html"],
    ]);
    expect(files[0].subtitle).toBe("~/Desktop");
    expect(files[0].revealable).toBe(true);
    expect(bridge.controls.snapshot().scopes).toEqual(["apps", "files"]);
    const initials = await find(bridge, "ㄱㅅㄱ", "ko");
    expect(found(initials.results).map((result) => result.title)).toEqual([
      "계산기",
    ]);
  });

  it("marks directories as folders in file mode", async () => {
    const bridge = createFakeBridge();
    const results = (await findFiles(bridge, "invoice")).results;
    expect(results.map((result) => [result.kind, result.title])).toEqual([
      ["folder", "Invoices"],
      ["file", "invoice-1042.pdf"],
    ]);
    expect(results[0].revealable).toBe(true);
  });

  it("looks for files only from two characters on, in file mode only", async () => {
    const bridge = createFakeBridge();
    expect((await findFiles(bridge, "")).results).toEqual([]);
    expect((await findFiles(bridge, "r")).results).toEqual([]);
    const two = await findFiles(bridge, "re");
    expect(two.results.some((result) => result.kind === "file")).toBe(true);
    const launcher = await find(bridge, "report", "en");
    expect(launcher.results.some((result) => result.kind === "file")).toBe(
      false,
    );
  });

  it("never answers the launcher late, even while files are slow", async () => {
    const bridge = createFakeBridge();
    bridge.controls.setFileDelay(100);
    expect((await find(bridge, "report", "en")).complete).toBe(true);
    expect((await findFiles(bridge, "report")).complete).toBe(false);
  });

  it("refuses a search without a known scope", async () => {
    const bridge = createFakeBridge();
    await expect(
      bridge.search({
        query: "x",
        locale: "en",
        sequence: 1,
        scope: "everything" as SearchScope,
      }),
    ).rejects.toMatchObject({ code: "invalid_argument" });
  });

  it("announces late files and returns them when asked again", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      const first = await findFiles(bridge, "report");
      expect(first.complete).toBe(false);
      expect(first.results).toEqual([]);
      await vi.advanceTimersByTimeAsync(100);
      expect(updates).toEqual(["report"]);
      const second = await findFiles(bridge, "report");
      expect(second.complete).toBe(true);
      expect(second.results.map((result) => result.kind)).toEqual([
        "file",
        "file",
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("holds late files until released, announcing only the newest query", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.holdLateFiles();
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      expect((await findFiles(bridge, "re")).complete).toBe(false);
      expect((await findFiles(bridge, "report")).complete).toBe(false);
      await vi.advanceTimersByTimeAsync(10_000);
      expect(updates).toEqual([]);
      bridge.controls.releaseLateFiles();
      expect(updates).toEqual(["report"]);
      expect((await findFiles(bridge, "report")).complete).toBe(true);
      // Once released, later queries are late at first and follow at once.
      expect((await findFiles(bridge, "repor")).complete).toBe(false);
      await vi.advanceTimersByTimeAsync(0);
      expect(updates).toEqual(["report", "repor"]);
      // A delay replaces the gate.
      bridge.controls.setFileDelay(0);
      expect((await findFiles(bridge, "rep")).complete).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("holds searches until released, answering them in order", async () => {
    const bridge = createFakeBridge();
    bridge.controls.holdSearches();
    const answered: string[] = [];
    const first = find(bridge, "saf", "en").then(() => answered.push("saf"));
    const second = find(bridge, "safa", "en").then(() => answered.push("safa"));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(answered).toEqual([]);
    bridge.controls.releaseSearches();
    await Promise.all([first, second]);
    expect(answered).toEqual(["saf", "safa"]);
    await find(bridge, "safari", "en");
    expect(answered).toHaveLength(2);
  });

  it("does not announce late files of an abandoned query", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      await findFiles(bridge, "report");
      await findFiles(bridge, "reports");
      await vi.advanceTimersByTimeAsync(200);
      expect(updates).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("can announce late files before the answer they belong to", async () => {
    const bridge = createFakeBridge();
    bridge.controls.setFileDelay(100);
    bridge.controls.setLateTiming("before");
    const events: string[] = [];
    await bridge.onSearchUpdated(({ query }) => events.push(`event:${query}`));
    const answer = findFiles(bridge, "report").then((response) => {
      events.push(`answer:${response.complete}`);
      return response;
    });
    await answer;
    expect(events).toEqual(["event:report", "answer:false"]);
    expect((await findFiles(bridge, "report")).complete).toBe(true);
  });

  it("can lose the announcement, leaving the answer incomplete", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      bridge.controls.setLateTiming("never");
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      expect((await findFiles(bridge, "report")).complete).toBe(false);
      await vi.advanceTimersByTimeAsync(500);
      expect(updates).toEqual([]);
      expect((await findFiles(bridge, "report")).complete).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("announces by sequence, not by arrival", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      await bridge.search({
        query: "report",
        locale: "en",
        sequence: 9,
        scope: "files",
      });
      // An older request arriving late does not cancel the newer one.
      await bridge.search({
        query: "repo",
        locale: "en",
        sequence: 8,
        scope: "files",
      });
      await vi.advanceTimersByTimeAsync(200);
      expect(updates).toEqual(["report"]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("runs only results a search returned", async () => {
    const bridge = createFakeBridge();
    await expect(bridge.runResult("builtin:quit")).rejects.toMatchObject({
      code: "unknown_result",
    });
    await expect(
      bridge.runResult("file:/Users/me/Documents/Quarterly Report.pdf"),
    ).rejects.toMatchObject({ code: "unknown_result" });
    await find(bridge, "", "en");
    await bridge.runResult("builtin:quit");
    expect(bridge.controls.snapshot().ran).toEqual(["builtin:quit"]);
    await expect(bridge.runResult("builtin:nope")).rejects.toMatchObject({
      code: "unknown_result",
    });
  });

  it("reveals apps and files but not commands", async () => {
    const bridge = createFakeBridge();
    await find(bridge, "safari", "en");
    await bridge.revealResult("app:/Applications/Safari.app");
    expect(bridge.controls.snapshot().revealed).toEqual([
      "app:/Applications/Safari.app",
    ]);
    await find(bridge, "", "en");
    await expect(bridge.revealResult("builtin:quit")).rejects.toMatchObject({
      code: "invalid_argument",
    });
  });

  it("fails the next run when asked", async () => {
    const bridge = createFakeBridge();
    await find(bridge, "", "en");
    bridge.controls.failNextRun("window_failed", "No window.");
    await expect(bridge.runResult("builtin:quit")).rejects.toMatchObject({
      code: "window_failed",
    });
    await bridge.runResult("builtin:quit");
    expect(bridge.controls.snapshot().ran).toEqual(["builtin:quit"]);
  });

  it("rejects a taken shortcut and keeps the previous settings", async () => {
    const bridge = createFakeBridge("macos");
    const taken: Settings = {
      ...defaultSettings("macos"),
      shortcuts: {
        ...defaultSettings("macos").shortcuts,
        togglePanel: FAKE_TAKEN_SHORTCUTS[0],
      },
    };
    await expect(bridge.saveSettings(taken)).rejects.toMatchObject({
      code: "shortcut_unavailable",
    });
    expect(bridge.controls.snapshot().settings).toEqual(
      defaultSettings("macos"),
    );
  });

  it("rejects a shortcut without Command, Control or Alt", async () => {
    const bridge = createFakeBridge("macos");
    for (const togglePanel of ["Space", "Shift+A", "F5"]) {
      await expect(
        bridge.saveSettings({
          ...defaultSettings("macos"),
          shortcuts: { ...defaultSettings("macos").shortcuts, togglePanel },
        }),
      ).rejects.toMatchObject({ code: "invalid_settings" });
    }
  });

  it("reports launch-time unavailable shortcuts until a save succeeds", async () => {
    const bridge = createFakeBridge("macos", { unavailable: ["togglePanel"] });
    expect((await bridge.getBootstrap()).unavailableShortcuts).toEqual([
      "togglePanel",
    ]);
    await bridge.saveSettings(defaultSettings("macos"));
    expect((await bridge.getBootstrap()).unavailableShortcuts).toEqual([]);
  });

  it("reports an unusable settings file until a save succeeds", async () => {
    const bridge = createFakeBridge("macos", { settingsUnreadable: true });
    expect((await bridge.getBootstrap()).settingsUnreadable).toBe(true);
    await bridge.saveSettings(defaultSettings("macos"));
    expect((await bridge.getBootstrap()).settingsUnreadable).toBe(false);
  });

  it("tells listeners the panel was shown, and in which mode", async () => {
    const bridge = createFakeBridge();
    const shown: string[] = [];
    await bridge.onPanelShown(({ mode }) => {
      shown.push(mode);
    });
    bridge.controls.emitPanelShown();
    bridge.controls.emitPanelShown("clipboard");
    expect(shown).toEqual(["launcher", "clipboard"]);
  });

  it("rejects two actions sharing a shortcut", async () => {
    const bridge = createFakeBridge("macos");
    await expect(
      bridge.saveSettings({
        ...defaultSettings("macos"),
        shortcuts: {
          ...defaultSettings("macos").shortcuts,
          togglePanel: "Alt+K",
          windowCenter: "Alt+K",
        },
      }),
    ).rejects.toMatchObject({ code: "invalid_settings" });
  });
});

describe("fake ranking", () => {
  it("puts apps first when the query finds one", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "sc", "en");
    const ids = found(results).map((r) => r.id);
    expect(ids[0]).toBe("app:/System/Applications/Utilities/Screenshot.app");
    expect(ids).toContain("builtin:screen-saver");
    // Without an app, a command named exactly comes first as before.
    const quit = await find(bridge, "quit RatelPaw", "en");
    expect(found(quit.results)[0].id).toBe("builtin:quit");
  });

  it("lets only apps matching a word's start lead", async () => {
    const bridge = createFakeBridge();
    // "creen" is inside Screenshot's name: the app does not lead, but it
    // comes before a command that also matches only inside a word.
    const inside = await find(bridge, "creen", "en");
    expect(found(inside.results).map((r) => r.id)).toEqual([
      "app:/System/Applications/Utilities/Screenshot.app",
      "builtin:screen-saver",
    ]);
    // "center": Center Window by its keyword, then Print Center by a word.
    const center = await find(bridge, "center", "en");
    const ids = found(center.results).map((r) => r.id);
    expect(ids.slice(0, 2)).toEqual([
      "window:center",
      "app:/System/Library/CoreServices/Applications/Print Center.app",
    ]);
    expect(ids).toContain("window:center-third");
    expect(ids.indexOf("window:center-third")).toBeGreaterThan(1);
  });

  it("treats a capital inside a name as the start of a word", () => {
    expect(fakeMatchesWordStart("git", "RatelGit")).toBe(true);
    expect(fakeMatchesWordStart("hub", "GitHub Desktop")).toBe(true);
    expect(fakeMatchesWordStart("elg", "RatelGit")).toBe(false);
    expect(fakeMatchesWordStart("git", "ratelgit")).toBe(false);
    expect(fakeMatchesWordStart("ml", "HTML")).toBe(false);
  });

  it("puts apps before scripts, windows and commands", async () => {
    const bridge = createFakeBridge();
    // "g": Google Chrome, then the scripts and commands with a g.
    const { results } = await find(bridge, "g", "en");
    const kinds = found(results).map((r) => r.kind);
    expect(kinds[0]).toBe("app");
    expect(kinds.slice(1)).not.toContain("app");
    expect(kinds).toContain("command");
  });
});

describe("fake window commands", () => {
  it("finds them by typing, in either language", async () => {
    const bridge = createFakeBridge();
    const empty = await find(bridge, "", "en");
    expect(empty.results.some((r) => r.id.startsWith("window:"))).toBe(false);
    const english = await find(bridge, "left half", "ko");
    expect(
      found(english.results).map((r) => [r.id, r.title, r.subtitle]),
    ).toEqual([["window:left-half", "왼쪽 절반", "창 관리"]]);
    const korean = await find(bridge, "최대화", "en");
    expect(found(korean.results).map((r) => r.title)).toEqual([
      "Maximize Window",
    ]);
    expect(found((await find(bridge, "window", "en")).results)).toHaveLength(
      17,
    );
    const previous = await find(bridge, "previous display", "ko");
    expect(found(previous.results).map((r) => [r.id, r.title])).toEqual([
      ["window:previous-display", "이전 디스플레이로 이동"],
    ]);
    const quarters = await find(bridge, "quarter", "ko");
    const windowRows = quarters.results.filter((r) =>
      r.id.startsWith("window:"),
    );
    expect(windowRows.map((r) => r.title)).toEqual([
      "왼쪽 위 1/4",
      "오른쪽 위 1/4",
      "왼쪽 아래 1/4",
      "오른쪽 아래 1/4",
    ]);
    const thirds = await find(bridge, "two thirds", "en");
    expect(found(thirds.results).map((r) => r.id)).toEqual([
      "window:first-two-thirds",
      "window:last-two-thirds",
    ]);
  });

  it("arranges, or fails the way the core does", async () => {
    const bridge = createFakeBridge();
    await find(bridge, "window", "en");
    await bridge.runResult("window:center");
    expect(bridge.controls.snapshot()).toMatchObject({
      windowsArranged: ["window:center"],
      hidden: 1,
    });

    bridge.controls.failNextWindowCommand("beforeHide");
    await expect(bridge.runResult("window:center")).rejects.toMatchObject({
      code: "window_command_failed",
    });
    expect(bridge.controls.snapshot().hidden).toBe(1);

    bridge.controls.failNextWindowCommand("focusLost");
    await expect(bridge.runResult("window:center")).rejects.toMatchObject({
      code: "window_missed",
    });
    expect(bridge.controls.snapshot().hidden).toBe(2);

    bridge.controls.setAccessibilityGranted(false);
    await expect(bridge.runResult("window:maximize")).rejects.toMatchObject({
      code: "accessibility_required",
    });
    // As the core: the panel hid for the Accessibility notice.
    const after = bridge.controls.snapshot();
    expect(after.windowsArranged).toEqual(["window:center"]);
    expect(after.permissionNotices).toBe(1);
    expect(after.hidden).toBe(3);
  });

  it("reports a failed window shortcut after showing the panel", async () => {
    const bridge = createFakeBridge();
    const events: string[] = [];
    await bridge.onPanelShown(({ mode }) => {
      events.push(`shown:${mode}`);
    });
    await bridge.onWindowCommandFailed(({ code }) => {
      events.push(code);
    });
    bridge.controls.failWindowShortcut("window_command_failed", "No window.");
    expect(events).toEqual(["shown:launcher", "window_command_failed"]);
  });

  it("opens the Accessibility notice instead of the panel without the permission", async () => {
    const bridge = createFakeBridge();
    const events: string[] = [];
    await bridge.onPanelShown(({ mode }) => {
      events.push(`shown:${mode}`);
    });
    await bridge.onWindowCommandFailed(({ code }) => {
      events.push(code);
    });
    bridge.controls.failWindowShortcut(
      "accessibility_required",
      "RatelPaw needs the Accessibility permission to move windows.",
    );
    bridge.controls.emitWindowCommandFailed(
      "accessibility_required",
      "RatelPaw needs the Accessibility permission to move windows.",
    );
    expect(events).toEqual([]);
    const after = bridge.controls.snapshot();
    expect(after.permissionNotices).toBe(2);
    // Only the panel that was in front hid.
    expect(after.hidden).toBe(1);
  });

  it("answers mode shortcuts as the core does", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      const requested: string[] = [];
      await bridge.onPanelModeRequested(({ mode }) => {
        requested.push(mode);
      });
      bridge.controls.emitPanelShown("launcher");
      bridge.controls.pressModeShortcut("files");
      expect(requested).toEqual(["files"]);
      // The shortcut of the mode on screen hides the panel.
      bridge.controls.pressModeShortcut("files");
      expect(bridge.controls.snapshot().hidden).toBe(1);
      // Clipboard history ignores a second press right after it opened.
      bridge.controls.emitPanelShown("clipboard");
      bridge.controls.pressModeShortcut("clipboard");
      expect(bridge.controls.snapshot().hidden).toBe(1);
      vi.advanceTimersByTime(600);
      bridge.controls.pressModeShortcut("clipboard");
      expect(bridge.controls.snapshot().hidden).toBe(2);
      // Another mode's shortcut switches out of clipboard history.
      bridge.controls.emitPanelShown("clipboard");
      bridge.controls.pressModeShortcut("launcher");
      expect(requested).toEqual(["files", "launcher"]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("switches to file mode by the launcher's command, never hiding", async () => {
    const bridge = createFakeBridge();
    const requested: string[] = [];
    await bridge.onPanelModeRequested(({ mode }) => {
      requested.push(mode);
    });
    bridge.controls.emitPanelShown("launcher");
    const command = (await find(bridge, "search files", "en")).results.find(
      (result) => result.id === "builtin:file-search",
    );
    expect(command?.title).toBe("Search files");
    expect(await bridge.runResult("builtin:file-search")).toBeNull();
    expect(await bridge.runResult("builtin:file-search")).toBeNull();
    expect(requested).toEqual(["files"]);
    expect(bridge.controls.snapshot().hidden).toBe(0);
  });

  it("answers the Accessibility notice's check and buttons", async () => {
    const bridge = createFakeBridge("macos", { accessibilityGranted: false });
    expect(await bridge.accessibilityStatus()).toBe(false);
    await bridge.openAccessibilitySettings();
    bridge.controls.setAccessibilityGranted(true);
    expect(await bridge.accessibilityStatus()).toBe(true);
    await bridge.closePermissionWindow();
    const after = bridge.controls.snapshot();
    expect(after.permissionRequests).toBe(1);
    expect(after.permissionWindowCloses).toBe(1);
    expect(after.hidden).toBe(0);
  });
});

describe("fake address row", () => {
  it("comes first and opens the address without counting it", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "bbstudio.cc", "en");
    expect(results[0]).toMatchObject({
      title: "Open bbstudio.cc",
      subtitle: "https://bbstudio.cc",
      kind: "url",
      icon: null,
      revealable: false,
      argument: null,
    });
    expect(results[0].id).toMatch(/^url:[0-9a-f]{16}$/u);
    await bridge.runResult(results[0].id);
    const after = bridge.controls.snapshot();
    expect(after.addressesOpened).toEqual(["https://bbstudio.cc/"]);
    expect(after.ran).toEqual([]);
    expect(after.hidden).toBe(1);
    const korean = await find(bridge, "localhost:3000", "ko");
    expect(korean.results[0]).toMatchObject({
      title: "localhost:3000 열기",
      subtitle: "http://localhost:3000",
    });
    const file = await find(bridge, "file.txt", "en");
    expect(file.results.some((result) => result.kind === "url")).toBe(false);
  });

  it("comes second after a row named exactly so", async () => {
    // A quicklink stands for an app named `zoom.us`: the fake's apps are fixed.
    const bridge = createFakeBridge("macos", {
      quicklinks: [{ id: "zoom", name: "zoom.us", url: "https://zoom.us/app" }],
    });
    const named = await find(bridge, "zoom.us", "en");
    expect(named.results[0]).toMatchObject({
      title: "zoom.us",
      kind: "quicklink",
    });
    expect(named.results[1]).toMatchObject({
      title: "Open zoom.us",
      kind: "url",
    });
    const unnamed = await find(createFakeBridge(), "zoom.us", "en");
    expect(unnamed.results[0]).toMatchObject({ kind: "url" });
  });
});

describe("fake calculator row", () => {
  it("comes first and copies the plain result without counting it", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "770000-173430-75000", "en");
    expect(results[0]).toEqual({
      id: "calc:521570",
      title: "521,570",
      subtitle: "770000-173430-75000",
      kind: "calculator",
      icon: null,
      revealable: false,
      argument: null,
    });
    await bridge.runResult("calc:521570");
    const after = bridge.controls.snapshot();
    expect(after.textsCopied).toEqual(["521570"]);
    expect(after.ran).toEqual([]);
    expect(after.hidden).toBe(1);
    const lone = await find(bridge, "770000", "en");
    expect(lone.results.some((result) => result.kind === "calculator")).toBe(
      false,
    );
  });
});

describe("fake bookmarks", () => {
  it("finds a bookmark by title, folder or URL and opens it in its browser", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "pull", "en");
    const rows = found(results);
    expect(rows).toHaveLength(1);
    const row = rows[0];
    expect(row).toMatchObject({
      title: "Pull requests",
      subtitle: "Bookmarks bar/Work · https://github.com/pulls",
      kind: "bookmark",
      revealable: false,
      argument: null,
    });
    expect(row.id).toMatch(/^bookmark:/u);
    expect(row.id).not.toContain("github");
    expect(row.icon).not.toBeNull();
    // Found by its folder and by its URL too.
    const byFolder = await find(bridge, "work", "en");
    expect(found(byFolder.results).map((result) => result.title)).toContain(
      "Pull requests",
    );
    const byUrl = await find(bridge, "notes.example", "en");
    expect(found(byUrl.results).map((result) => result.title)).toEqual([
      "Standup notes",
    ]);
    // `https` and `www` find nothing.
    const scheme = await find(bridge, "https", "en");
    expect(found(scheme.results)).toEqual([]);
    await find(bridge, "pull", "en");
    await bridge.runResult(row.id);
    const after = bridge.controls.snapshot();
    expect(after.bookmarksOpened).toEqual([
      { browser: "com.google.Chrome", url: "https://github.com/pulls" },
    ]);
    expect(after.ran).toEqual([row.id]);
    expect(after.hidden).toBe(1);
    await expect(bridge.runResult(row.id, "x")).rejects.toMatchObject({
      code: "invalid_argument",
    });
  });
});

describe("fake bookmark rows", () => {
  it("keeps 10 per answer and lets one run often in", async () => {
    const bookmarks = Array.from({ length: 12 }, (_, index) => ({
      browser: "com.google.Chrome",
      title: `Zebra page ${index}`,
      folder: "Bookmarks bar",
      url: `https://zebra.example/${index}`,
    }));
    const bridge = createFakeBridge("macos", { bookmarks });
    const titles = async () =>
      found((await find(bridge, "zebra", "en")).results).map(
        (result) => result.title,
      );
    const first = await titles();
    expect(first).toHaveLength(10);
    expect(first[9]).toBe("Zebra page 9");
    expect(first).not.toContain("Zebra page 11");
    // Run the 12th, shown by a narrower search.
    const narrow = await find(bridge, "page 11", "en");
    const id = found(narrow.results)[0].id;
    await bridge.runResult(id);
    const again = await titles();
    expect(again).toHaveLength(10);
    expect(again[0]).toBe("Zebra page 11");
  });
});

describe("fake bookmark access", () => {
  const bookmarkRows = async (bridge: Bridge, query: string, locale: Locale) =>
    found((await find(bridge, query, locale)).results).filter(
      (result) => result.kind === "bookmark",
    );

  it("offers the access row instead of bookmarks while blocked, when asked for", async () => {
    const bridge = createFakeBridge("macos", { bookmarkAccessBlocked: true });
    expect(await bookmarkRows(bridge, "pull", "en")).toEqual([]);
    for (const query of ["a", "llow", "zz"]) {
      expect(await bookmarkRows(bridge, query, "en")).toEqual([]);
    }
    const [row] = await bookmarkRows(bridge, "bookmark", "en");
    expect(row).toMatchObject({
      id: "bookmark:allow-access",
      title: "Allow bookmark access",
      kind: "bookmark",
      revealable: false,
      argument: null,
    });
    const [korean] = await bookmarkRows(bridge, "권한", "ko");
    expect(korean.title).toBe("북마크 접근 허용");
    await bridge.runResult(row.id);
    const after = bridge.controls.snapshot();
    expect(after.bookmarkNotices).toBe(1);
    expect(after.hidden).toBe(1);
    expect(after.bookmarksOpened).toEqual([]);
  });

  it("answers the notice's check and lists bookmarks once allowed", async () => {
    const bridge = createFakeBridge("macos", { bookmarkAccessBlocked: true });
    expect(await bridge.bookmarkAccessStatus()).toBe(false);
    bridge.controls.setBookmarkAccessBlocked(false);
    expect(await bridge.bookmarkAccessStatus()).toBe(true);
    expect(
      (await bookmarkRows(bridge, "pull", "en")).map((row) => row.title),
    ).toEqual(["Pull requests"]);
    expect(await bookmarkRows(bridge, "full disk", "en")).toEqual([]);
    await bridge.openFullDiskAccessSettings();
    await bridge.restartApp();
    const after = bridge.controls.snapshot();
    expect(after.bookmarkAccessChecks).toBe(2);
    expect(after.fullDiskAccessRequests).toBe(1);
    expect(after.restarts).toBe(1);
  });
});

describe("fake translation and settings panes", () => {
  it("offers one translation row by keyword and opens the chosen site", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "tr good morning", "ko");
    const row = results.find((result) => result.kind === "translate");
    expect(row?.title).toBe("번역: good morning");
    expect(row?.subtitle).toBe("Google 번역 · 언어 감지 → 한국어");
    expect(results[0]).toBe(row);
    await bridge.runResult(row?.id ?? "");
    bridge.controls.setTranslator("deepl");
    const korean = await find(bridge, "번역 안녕 / 친구", "en");
    const deepl = korean.results.find((result) => result.kind === "translate");
    expect(deepl?.subtitle).toBe("DeepL · Korean → English");
    await bridge.runResult(deepl?.id ?? "");
    const after = bridge.controls.snapshot();
    expect(after.translations).toEqual([
      "https://translate.google.com/?sl=auto&tl=ko&text=good%20morning&op=translate",
      "https://www.deepl.com/translator#ko/en/%EC%95%88%EB%85%95%20%2F%20%EC%B9%9C%EA%B5%AC",
    ]);
    expect(after.ran).toEqual([]);
    for (const nothing of ["tr", "tr ", "translate hi"])
      expect(
        (await find(bridge, nothing, "en")).results.some(
          (result) => result.kind === "translate",
        ),
      ).toBe(false);
  });

  it("leaves a keyword to the user's quicklink that takes it", async () => {
    const bridge = createFakeBridge("macos", {
      quicklinks: [
        {
          id: "mine",
          name: "Mine",
          url: "https://example.com/?q={query}",
          keyword: "TR",
        },
        // Without {query} the keyword fills nothing in: no conflict.
        {
          id: "plain",
          name: "Plain",
          url: "https://example.com/",
          keyword: "번역",
        },
      ],
    });
    const { results: taken } = await find(bridge, "tr hello", "en");
    expect(taken.some((result) => result.kind === "translate")).toBe(false);
    const layout = await find(bridge, "ㅅㄱ hello", "en");
    expect(layout.results[0]?.kind).toBe("translate");
    expect((await find(bridge, "tr hello", "en")).results[0]).toMatchObject({
      id: "quicklink:mine",
      argument: { value: "hello" },
    });
    const free = await find(bridge, "번역 hello", "en");
    expect(free.results[0]?.kind).toBe("translate");
  });

  it("finds settings panes and opens their fixed target", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "와이파이", "en");
    const wifi = results.find((result) => result.id === "setting:wifi");
    expect(wifi).toMatchObject({ kind: "setting", title: "Wi-Fi" });
    await bridge.runResult("setting:wifi");
    const windows = createFakeBridge("windows");
    await find(windows, "monitor", "ko");
    await windows.runResult("setting:displays");
    expect(bridge.controls.snapshot().settingsPanesOpened).toEqual([
      "x-apple.systempreferences:com.apple.wifi-settings-extension",
    ]);
    expect(windows.controls.snapshot().settingsPanesOpened).toEqual([
      "ms-settings:display",
    ]);
  });
});

describe("fake clipboard history", () => {
  it("lists newest first and filters by text or source app", async () => {
    const bridge = createFakeBridge();
    const all = await bridge.listClipboard("");
    expect(all.items.length).toBeGreaterThan(3);
    expect(all.recording).toBe(true);
    const times = all.items.map((item) => item.copiedAt);
    expect(times).toEqual([...times].sort((a, b) => b - a));
    const safari = await bridge.listClipboard("safari");
    expect(safari.items.map((item) => item.sourceApp)).toEqual(["Safari"]);
    const korean = await bridge.listClipboard("회의록");
    expect(korean.items).toHaveLength(1);
    expect(clipboardPageSchema.safeParse(all).success).toBe(true);
  });

  it("accepts only ids a list returned", async () => {
    const bridge = createFakeBridge();
    await expect(bridge.copyClip("1")).rejects.toMatchObject({
      code: "unknown_result",
    });
    // Nothing was copied: the panel stays open to show the error.
    expect(bridge.controls.snapshot().hidden).toBe(0);
    await expect(bridge.deleteClip("../1")).rejects.toMatchObject({
      code: "invalid_argument",
    });
    const [first] = (await bridge.listClipboard("")).items;
    await bridge.copyClip(first.id);
    expect(bridge.controls.snapshot().clipsCopied).toEqual([first.id]);
  });

  it("copies and closes the panel, with or without Accessibility", async () => {
    const bridge = createFakeBridge();
    const items = (await bridge.listClipboard("")).items;
    const second = items[1];
    await bridge.copyClip(second.id);
    // Copying puts it on top.
    expect((await bridge.listClipboard("")).items[0].id).toBe(second.id);
    // Copying needs no permission and no app to paste into.
    bridge.controls.setAccessibilityGranted(false);
    bridge.controls.setPreviousApp(false);
    await bridge.copyClip(second.id);
    const after = bridge.controls.snapshot();
    expect(after.clipsCopied).toEqual([second.id, second.id]);
    expect(after.hidden).toBe(2);
    expect(after.permissionNotices).toBe(0);
  });

  it("deletes one item or clears everything", async () => {
    const bridge = createFakeBridge();
    const [first] = (await bridge.listClipboard("")).items;
    await bridge.deleteClip(first.id);
    const left = (await bridge.listClipboard("")).items;
    expect(left.map((item) => item.id)).not.toContain(first.id);
    await expect(bridge.deleteClip(first.id)).rejects.toMatchObject({
      code: "unknown_result",
    });
    await bridge.clearClipboard();
    expect((await bridge.listClipboard("")).items).toEqual([]);
    expect(bridge.controls.snapshot().clipboardCleared).toBe(1);
  });

  it("pauses and resumes recording as a saved setting", async () => {
    const bridge = createFakeBridge();
    const changed: boolean[] = [];
    await bridge.onSettingsChanged((settings) => {
      changed.push(settings.clipboard.enabled);
    });
    const paused = await bridge.setClipboardRecording(false);
    expect(paused.clipboard.enabled).toBe(false);
    expect((await bridge.listClipboard("")).recording).toBe(false);
    await bridge.setClipboardRecording(true);
    expect(changed).toEqual([false, true]);
  });
});

describe("fake matching", () => {
  it("matches substrings, initial consonants and decomposed text", () => {
    expect(fakeMatches("calc", "Calculator")).toBe(true);
    expect(fakeMatches("ㄱㅅㄱ", "계산기")).toBe(true);
    expect(fakeMatches("ㅋㄹ", "카카오톡")).toBe(false);
    expect(fakeMatches("계산", "세금계산서".normalize("NFD"))).toBe(true);
    expect(fakeMatches("", "anything")).toBe(true);
  });
});

describe("fake scripts and quicklinks", () => {
  const links = [
    {
      id: "google",
      name: "Google Search",
      url: "https://www.google.com/search?q={query}",
      keyword: "g",
    },
    { id: "gh", name: "GitHub", url: "https://github.com" },
  ];

  it("finds scripts by typing and runs them with their argument", async () => {
    const bridge = createFakeBridge();
    const empty = await find(bridge, "", "en");
    expect(empty.results.some((r) => r.kind === "script")).toBe(false);
    const { results } = await find(bridge, "say hello", "en");
    const hello = results.find((r) => r.id === "script:say-hello.sh");
    expect(hello?.argument).toEqual({
      placeholder: "Name",
      required: false,
      value: null,
    });
    const output = await bridge.runResult("script:say-hello.sh", "Ada");
    expect(output).toMatchObject({ exitCode: 0, output: "Hello, Ada!\n" });
    expect(bridge.controls.snapshot().scriptRuns).toEqual([
      { id: "script:say-hello.sh", argument: "Ada" },
    ]);
    await expect(
      bridge.runResult("script:say-hello.sh", "line\nbreak"),
    ).rejects.toMatchObject({ code: "invalid_argument" });
  });

  it("reports silent failures, timeouts and missed runs", async () => {
    const bridge = createFakeBridge();
    await find(bridge, "deploy", "en");
    await expect(
      bridge.runResult("script:deploy-site.sh"),
    ).rejects.toMatchObject({
      code: "script_failed",
      message: "“Deploy Site” failed with exit code 2.",
    });
    await find(bridge, "backup", "en");
    await expect(
      bridge.runResult("script:backup-photos.sh"),
    ).rejects.toMatchObject({
      message: "“Backup Photos” was stopped after 30 seconds.",
    });
    bridge.controls.closePanelDuringNextScript();
    await expect(
      bridge.runResult("script:deploy-site.sh"),
    ).rejects.toMatchObject({ code: "script_missed" });
    await find(bridge, "clean", "en");
    expect(await bridge.runResult("script:clean-downloads.sh")).toBeNull();
    expect(bridge.controls.snapshot().hidden).toBe(1);
  });

  it("refuses a script that is still running", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      await find(bridge, "say", "en");
      bridge.controls.setScriptDelay(1000);
      const first = bridge.runResult("script:say-hello.sh");
      await expect(
        bridge.runResult("script:say-hello.sh"),
      ).rejects.toMatchObject({ code: "script_running" });
      await vi.advanceTimersByTimeAsync(1000);
      await expect(first).resolves.toMatchObject({ exitCode: 0 });
    } finally {
      vi.useRealTimers();
    }
  });

  it("offers a keyword's quicklink with the query filled in", async () => {
    const bridge = createFakeBridge("macos", { quicklinks: links });
    const { results } = await find(bridge, "g Rust Lang", "en");
    expect(results[0]).toMatchObject({
      id: "quicklink:google",
      kind: "quicklink",
      argument: { required: true, value: "Rust Lang" },
    });
    await bridge.runResult("quicklink:google", "Rust Lang");
    expect(bridge.controls.snapshot().opened).toEqual([
      "https://www.google.com/search?q=Rust%20Lang",
    ]);
    await expect(bridge.runResult("quicklink:google")).rejects.toMatchObject({
      code: "invalid_argument",
    });
    await find(bridge, "github", "en");
    await expect(bridge.runResult("quicklink:gh", "x")).rejects.toMatchObject({
      code: "invalid_argument",
    });
    await bridge.runResult("quicklink:gh");
    expect(bridge.controls.snapshot().opened).toContain("https://github.com/");
  });

  it("refuses to save a quicklink with another scheme", async () => {
    const bridge = createFakeBridge("macos");
    await expect(
      bridge.saveSettings({
        ...defaultSettings("macos"),
        quicklinks: [{ id: "x", name: "X", url: "javascript:alert(1)" }],
      }),
    ).rejects.toMatchObject({ code: "invalid_settings" });
    expect(bridge.controls.snapshot().settings.quicklinks).toEqual([]);
  });
});

describe("fake settings window commands", () => {
  it("answers the dialogs as told, once each", async () => {
    const bridge = createFakeBridge("macos");
    expect(await bridge.chooseScriptFolder()).toBe(FAKE_CHOSEN_FOLDER);
    bridge.controls.setNextChoice(null);
    expect(await bridge.chooseExcludedApp()).toBeNull();
    expect(await bridge.chooseExcludedApp()).toBe("com.example.Vault");
    bridge.controls.failNextChoice("open_failed", "No dialog.");
    await expect(bridge.openScriptFolder()).rejects.toMatchObject({
      code: "open_failed",
    });
    await bridge.openScriptFolder();
    expect(bridge.controls.snapshot().scriptFolderOpens).toBe(1);
  });

  it("reports how many script files were left out in all", async () => {
    const bridge = createFakeBridge("macos", {
      scriptsLeftOut: [{ fileName: "x.sh", reason: "unsafeFile" }],
      scriptsLeftOutTotal: 60,
    });
    const bootstrap = await bridge.getBootstrap();
    expect(bootstrap.scriptsLeftOutTotal).toBe(60);
    expect(bootstrapSchema.safeParse(bootstrap).success).toBe(true);
  });

  it("can fail clearing the history once", async () => {
    const bridge = createFakeBridge("macos");
    bridge.controls.failNextClear("clipboard_failed", "Disk full.");
    await expect(bridge.clearClipboard()).rejects.toMatchObject({
      code: "clipboard_failed",
    });
    await bridge.clearClipboard();
    expect(bridge.controls.snapshot().clipboardCleared).toBe(1);
  });
});

describe("fake web search", () => {
  it("follows every other row, default browser first", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "safari", "en");
    expect(
      results.slice(-3).map((result) => [result.kind, result.title]),
    ).toEqual([
      ["web", "Search “safari” · Safari"],
      ["web", "Search “safari” · Firefox"],
      ["web", "Search “safari” · Google Chrome"],
    ]);
    expect(results[results.length - 1].subtitle).toBe("Google");
    const korean = await find(bridge, " 라텔 ", "ko");
    expect(korean.results.map((result) => result.title)).toEqual([
      "“라텔” 검색 · Safari",
      "“라텔” 검색 · Firefox",
      "“라텔” 검색 · Google Chrome",
    ]);
    expect(
      (await find(bridge, "", "en")).results.some((r) => r.kind === "web"),
    ).toBe(false);
    expect(
      (await find(bridge, "   ", "en")).results.some((r) => r.kind === "web"),
    ).toBe(false);
  });

  it("opens the URL bound when it was shown and orders browsers by use", async () => {
    const bridge = createFakeBridge();
    const shown = (await find(bridge, "a & b/#", "en")).results;
    const chrome = shown.find((r) => r.title.endsWith("Google Chrome"));
    expect(chrome).toBeDefined();
    await bridge.saveSettings({
      ...defaultSettings("macos"),
      webSearch: { engine: "naver", customUrl: "" },
    });
    await bridge.runResult(chrome?.id ?? "");
    expect(bridge.controls.snapshot().webSearches).toEqual([
      {
        browser: "com.google.Chrome",
        url: "https://www.google.com/search?q=a%20%26%20b%2F%23",
      },
    ]);
    await expect(bridge.runResult(chrome?.id ?? "", "x")).rejects.toMatchObject(
      {
        code: "invalid_argument",
      },
    );
    const again = (await find(bridge, "zzqx", "en")).results;
    expect(again.map((r) => r.title)).toEqual([
      "Search “zzqx” · Safari",
      "Search “zzqx” · Google Chrome",
      "Search “zzqx” · Firefox",
    ]);
    expect(again[0].subtitle).toBe("Naver");
  });

  it("offers a generic default when the default browser is unknown", async () => {
    const bridge = createFakeBridge();
    bridge.controls.setDefaultBrowser(null);
    const { results } = await find(bridge, "rust", "en");
    expect(results[0]).toMatchObject({
      title: "Search “rust” · Default browser",
      icon: null,
    });
    await bridge.runResult(results[0].id);
    expect(bridge.controls.snapshot().webSearches).toEqual([
      { browser: null, url: "https://www.google.com/search?q=rust" },
    ]);
  });

  it("shows nothing with web search off", async () => {
    const bridge = createFakeBridge();
    await bridge.saveSettings({
      ...defaultSettings("macos"),
      webSearch: { engine: "off", customUrl: "" },
    });
    const { results } = await find(bridge, "zzz", "en");
    expect(results).toEqual([]);
  });

  it("refuses an invalid custom engine on save", async () => {
    const bridge = createFakeBridge();
    for (const customUrl of [
      "",
      "https://example.com/search",
      "mailto:{query}",
      "https://{query}.example.com/",
    ])
      await expect(
        bridge.saveSettings({
          ...defaultSettings("macos"),
          webSearch: { engine: "custom", customUrl },
        }),
      ).rejects.toMatchObject({ code: "invalid_settings" });
    await bridge.saveSettings({
      ...defaultSettings("macos"),
      webSearch: {
        engine: "custom",
        customUrl: "https://example.com/?q={query}",
      },
    });
    const { results } = await find(bridge, "a b", "en");
    expect(results[0].subtitle).toBe("example.com");
    await bridge.runResult(results[0].id);
    expect(bridge.controls.snapshot().webSearches[0].url).toBe(
      "https://example.com/?q=a%20b",
    );
  });
});

describe("fake bridge input sources and language", () => {
  it("lists the platform's sample input sources", async () => {
    const mac = await createFakeBridge("macos").listInputSources();
    expect(mac.map((source) => source.id)).toContain(
      "com.apple.inputmethod.Korean.2SetKorean",
    );
    const windows = await createFakeBridge("windows").listInputSources();
    expect(windows.map((source) => source.id)).toEqual([
      "hkl:04090409",
      "hkl:04120412:hangul",
      "hkl:04120412:alpha",
    ]);
  });

  it("saves a language and an input source, but refuses a malformed id", async () => {
    const bridge = createFakeBridge("macos");
    const saved = await bridge.saveSettings({
      ...defaultSettings("macos"),
      language: "ko",
      inputSource: "com.apple.keylayout.ABC",
    });
    expect(saved).toMatchObject({
      language: "ko",
      inputSource: "com.apple.keylayout.ABC",
    });
    await expect(
      bridge.saveSettings({
        ...defaultSettings("macos"),
        inputSource: " padded",
      }),
    ).rejects.toMatchObject({ code: "invalid_settings" });
  });

  it("announces a language saved elsewhere", async () => {
    const bridge = createFakeBridge("macos");
    const seen: string[] = [];
    await bridge.onSettingsChanged((settings) => seen.push(settings.language));
    bridge.controls.setLanguage("ko");
    expect(seen).toEqual(["ko"]);
    expect((await bridge.getBootstrap()).settings.language).toBe("ko");
  });
});
