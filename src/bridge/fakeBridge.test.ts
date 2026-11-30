import { describe, expect, it, vi } from "vitest";
import {
  createFakeBridge,
  FAKE_CHOSEN_FOLDER,
  FAKE_TAKEN_SHORTCUTS,
} from "./fakeBridge";
import { fakeMatches } from "./fakeData";
import type { Bridge } from "./bridge";
import type { Locale, SearchResponse } from "./types";

let sequence = 0;

/** A search as the panel sends it, with the next sequence. */
function find(
  bridge: Bridge,
  query: string,
  locale: Locale,
): Promise<SearchResponse> {
  sequence += 1;
  return bridge.search({ query, locale, sequence });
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
    ]);
  });

  it("finds commands in either language and titles them in the UI's", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "설정", "en");
    expect(results.map((result) => result.title)).toEqual([
      "Open ratelrun Settings",
    ]);
    const korean = await find(bridge, "quit", "ko");
    expect(korean.results[0].title).toBe("ratelrun 종료");
  });

  it("finds apps with icons and files with their folders", async () => {
    const bridge = createFakeBridge();
    const { results } = await find(bridge, "safari", "en");
    expect(results.map((result) => [result.kind, result.title])).toEqual([
      ["app", "Safari"],
      ["file", "safari-bookmarks.html"],
    ]);
    expect(results[0].icon).toMatch(/^data:image\/svg\+xml,/);
    expect(results[1].subtitle).toBe("~/Desktop");
    expect(results.every((result) => result.revealable)).toBe(true);
    const initials = await find(bridge, "ㄱㅅㄱ", "ko");
    expect(initials.results.map((result) => result.title)).toEqual(["계산기"]);
  });

  it("looks for files only from two characters on", async () => {
    const bridge = createFakeBridge();
    const one = await find(bridge, "r", "en");
    expect(one.results.some((result) => result.kind === "file")).toBe(false);
    const two = await find(bridge, "re", "en");
    expect(two.results.some((result) => result.kind === "file")).toBe(true);
  });

  it("announces late files and returns them when asked again", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      const first = await find(bridge, "report", "en");
      expect(first.complete).toBe(false);
      expect(first.results).toEqual([]);
      await vi.advanceTimersByTimeAsync(100);
      expect(updates).toEqual(["report"]);
      const second = await find(bridge, "report", "en");
      expect(second.complete).toBe(true);
      expect(second.results.map((result) => result.kind)).toEqual([
        "file",
        "file",
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not announce late files of an abandoned query", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      await find(bridge, "report", "en");
      await find(bridge, "reports", "en");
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
    const answer = find(bridge, "report", "en").then((response) => {
      events.push(`answer:${response.complete}`);
      return response;
    });
    await answer;
    expect(events).toEqual(["event:report", "answer:false"]);
    expect((await find(bridge, "report", "en")).complete).toBe(true);
  });

  it("can lose the announcement, leaving the answer incomplete", async () => {
    vi.useFakeTimers();
    try {
      const bridge = createFakeBridge();
      bridge.controls.setFileDelay(100);
      bridge.controls.setLateTiming("never");
      const updates: string[] = [];
      await bridge.onSearchUpdated(({ query }) => updates.push(query));
      expect((await find(bridge, "report", "en")).complete).toBe(false);
      await vi.advanceTimersByTimeAsync(500);
      expect(updates).toEqual([]);
      expect((await find(bridge, "report", "en")).complete).toBe(false);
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
      await bridge.search({ query: "report", locale: "en", sequence: 9 });
      // An older request arriving late does not cancel the newer one.
      await bridge.search({ query: "repo", locale: "en", sequence: 8 });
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

describe("fake window commands", () => {
  it("finds them by typing, in either language", async () => {
    const bridge = createFakeBridge();
    const empty = await find(bridge, "", "en");
    expect(empty.results.some((r) => r.id.startsWith("window:"))).toBe(false);
    const english = await find(bridge, "left half", "ko");
    expect(english.results.map((r) => [r.id, r.title, r.subtitle])).toEqual([
      ["window:left-half", "왼쪽 절반", "창 관리"],
    ]);
    const korean = await find(bridge, "최대화", "en");
    expect(korean.results.map((r) => r.title)).toEqual(["Maximize Window"]);
    expect((await find(bridge, "window", "en")).results).toHaveLength(7);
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

    bridge.controls.setPasteAllowed(false);
    await expect(bridge.runResult("window:maximize")).rejects.toMatchObject({
      code: "accessibility_required",
    });
    expect(bridge.controls.snapshot().windowsArranged).toEqual([
      "window:center",
    ]);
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
});

describe("fake clipboard history", () => {
  it("lists newest first and filters by text or source app", async () => {
    const bridge = createFakeBridge();
    const all = await bridge.listClipboard("");
    expect(all.items.length).toBeGreaterThan(3);
    expect(all.recording).toBe(true);
    expect(all.pasteAllowed).toBe(true);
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
    await expect(bridge.deleteClip("../1")).rejects.toMatchObject({
      code: "invalid_argument",
    });
    const [first] = (await bridge.listClipboard("")).items;
    await bridge.copyClip(first.id);
    expect(bridge.controls.snapshot().clipsCopied).toEqual([first.id]);
  });

  it("pastes, or says why it only copied", async () => {
    const bridge = createFakeBridge();
    const items = (await bridge.listClipboard("")).items;
    const second = items[1];
    expect(await bridge.pasteClip(second.id)).toEqual({
      pasted: true,
      reason: null,
    });
    // Pasting puts it on top.
    expect((await bridge.listClipboard("")).items[0].id).toBe(second.id);
    bridge.controls.setPasteAllowed(false);
    expect(await bridge.pasteClip(second.id)).toEqual({
      pasted: false,
      reason: "accessibility",
    });
    bridge.controls.setPasteAllowed(true);
    bridge.controls.setPasteTarget(false);
    expect(await bridge.pasteClip(second.id)).toEqual({
      pasted: false,
      reason: "noTarget",
    });
    expect(bridge.controls.snapshot().clipsPasted).toEqual([second.id]);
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
