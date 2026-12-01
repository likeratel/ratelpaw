import { describe, expect, it } from "vitest";
import {
  BridgeError,
  INVALID_RESPONSE_CODE,
  UNKNOWN_ERROR_CODE,
} from "./bridge";
import { parsePayload, toBridgeError } from "./tauriBridge";
import {
  argumentSchema,
  bootstrapSchema,
  excludedAppChoiceSchema,
  scriptFolderChoiceSchema,
  clipboardItemSchema,
  clipboardPageSchema,
  pasteOutcomeSchema,
  panelModePayloadSchema,
  defaultSettings,
  inputSourceListSchema,
  MAX_ARGUMENT_LENGTH,
  MAX_INPUT_SOURCE_ID,
  MAX_INPUT_SOURCES,
  MAX_QUERY_LENGTH,
  MAX_RESULT_ID_BYTES,
  MAX_RESULTS,
  quicklinkSchema,
  quicklinksSchema,
  runOutcomeSchema,
  searchRequestSchema,
  searchResponseSchema,
  searchResultSchema,
  searchUpdatedSchema,
  settingsSchema,
  scopeOf,
  SHORTCUT_ACTIONS,
  WINDOW_SHORTCUT_ACTIONS,
} from "./types";

const macDefaults = defaultSettings("macos");

describe("bridge schemas", () => {
  it("uses the contract's default shortcuts per platform", () => {
    expect(macDefaults.shortcuts.togglePanel).toBe("CmdOrCtrl+Space");
    expect(defaultSettings("windows").shortcuts.togglePanel).toBe("Alt+Space");
    expect(settingsSchema.parse(macDefaults)).toEqual(macDefaults);
  });

  it("defaults the window shortcuts like the core, without Win+ keys", () => {
    expect(macDefaults.shortcuts).toMatchObject({
      windowLeftHalf: "CmdOrCtrl+Alt+Left",
      windowMaximize: "CmdOrCtrl+Alt+Enter",
      windowCenter: "CmdOrCtrl+Alt+C",
      windowNextDisplay: "CmdOrCtrl+Ctrl+Alt+Right",
    });
    for (const action of WINDOW_SHORTCUT_ACTIONS) {
      if (action === "windowNextDisplay") continue;
      expect(macDefaults.shortcuts[action]).toMatch(
        /^CmdOrCtrl\+Alt\+[A-Za-z]+$/,
      );
    }
    const mac = SHORTCUT_ACTIONS.map((action) => macDefaults.shortcuts[action]);
    expect(new Set(mac).size).toBe(mac.length);
    const windows = defaultSettings("windows").shortcuts;
    for (const action of WINDOW_SHORTCUT_ACTIONS) {
      expect(windows[action]).toMatch(/^Ctrl\+Alt\+Shift\+/);
    }
    const all = SHORTCUT_ACTIONS.map((action) => windows[action]);
    expect(new Set(all).size).toBe(all.length);
  });

  it("rejects settings without the window shortcuts", () => {
    const { windowLeftHalf: _dropped, ...older } = macDefaults.shortcuts;
    expect(
      settingsSchema.safeParse({ ...macDefaults, shortcuts: older }).success,
    ).toBe(false);
  });

  it("accepts a bootstrap with an unavailable shortcut", () => {
    const bootstrap = bootstrapSchema.parse({
      settings: macDefaults,
      platform: "macos",
      unavailableShortcuts: ["togglePanel"],
      settingsUnreadable: false,
      windowManagers: ["Rectangle"],
      scriptFolder: "/Users/me/scripts",
      defaultScriptFolder: "/Users/me/Library/Application Support/x/scripts",
      scriptFolderShared: false,
      scriptsLeftOut: [{ fileName: "x.sh", reason: "unsafeFile" }],
      scriptsLeftOutTotal: 60,
      droppedQuicklinks: 2,
    });
    expect(bootstrap.scriptsLeftOutTotal).toBe(60);
    expect(bootstrap.scriptsLeftOut).toEqual([
      { fileName: "x.sh", reason: "unsafeFile" },
    ]);
    expect(bootstrap.unavailableShortcuts).toEqual(["togglePanel"]);
    expect(bootstrap.droppedQuicklinks).toBe(2);
    expect(bootstrap.windowManagers).toEqual(["Rectangle"]);
    // The total counts at least the files named.
    expect(
      bootstrapSchema.safeParse({ ...bootstrap, scriptsLeftOutTotal: 0 })
        .success,
    ).toBe(false);
    // The flag for an unusable settings file is required.
    expect(
      bootstrapSchema.safeParse({
        settings: macDefaults,
        platform: "macos",
        unavailableShortcuts: [],
      }).success,
    ).toBe(false);
    // So is the list of running window managers.
    expect(
      bootstrapSchema.safeParse({
        settings: macDefaults,
        platform: "macos",
        unavailableShortcuts: [],
        settingsUnreadable: false,
      }).success,
    ).toBe(false);
  });

  it.each([
    ["an unknown version", { ...macDefaults, version: 2 }],
    ["a missing shortcut", { ...macDefaults, shortcuts: {} }],
    ["a non-boolean login flag", { ...macDefaults, launchAtLogin: "yes" }],
  ])("rejects settings with %s", (_, payload) => {
    expect(settingsSchema.safeParse(payload).success).toBe(false);
  });

  it("rejects bootstraps naming an unknown shortcut", () => {
    const parsed = bootstrapSchema.safeParse({
      settings: macDefaults,
      platform: "macos",
      unavailableShortcuts: ["toggleDraw"],
      settingsUnreadable: false,
      windowManagers: [],
    });
    expect(parsed.success).toBe(false);
  });

  it("limits search requests like the core", () => {
    const ok = {
      query: "a".repeat(MAX_QUERY_LENGTH),
      locale: "ko",
      sequence: 1,
      scope: "apps",
    };
    expect(searchRequestSchema.safeParse(ok).success).toBe(true);
    const long = { ...ok, query: "a".repeat(MAX_QUERY_LENGTH + 1) };
    expect(searchRequestSchema.safeParse(long).success).toBe(false);
    const locale = { ...ok, locale: "fr" };
    expect(searchRequestSchema.safeParse(locale).success).toBe(false);
    for (const sequence of [-1, 1.5, "1", undefined])
      expect(searchRequestSchema.safeParse({ ...ok, sequence }).success).toBe(
        false,
      );
    expect(
      searchRequestSchema.safeParse({ ...ok, scope: "files" }).success,
    ).toBe(true);
    for (const scope of ["all", "Files", null, undefined])
      expect(searchRequestSchema.safeParse({ ...ok, scope }).success).toBe(
        false,
      );
  });

  it("searches files only in file mode", () => {
    expect(scopeOf("launcher")).toBe("apps");
    expect(scopeOf("clipboard")).toBe("apps");
    expect(scopeOf("files")).toBe("files");
  });

  it("defaults the file search shortcut like the core", () => {
    expect(macDefaults.shortcuts.fileSearch).toBe("CmdOrCtrl+Alt+Space");
    expect(defaultSettings("windows").shortcuts.fileSearch).toBe(
      "Alt+Shift+Space",
    );
    const { fileSearch: _dropped, ...older } = macDefaults.shortcuts;
    expect(
      settingsSchema.safeParse({ ...macDefaults, shortcuts: older }).success,
    ).toBe(false);
  });

  it("validates search results", () => {
    const result = {
      id: "builtin:quit",
      title: "Quit ratelpaw",
      subtitle: null,
      kind: "command",
      icon: null,
      revealable: false,
      argument: null,
    };
    expect(searchResultSchema.parse(result)).toEqual(result);
    expect(searchResultSchema.safeParse({ ...result, id: "" }).success).toBe(
      false,
    );
    expect(
      searchResultSchema.safeParse({
        ...result,
        id: "x".repeat(MAX_RESULT_ID_BYTES + 1),
      }).success,
    ).toBe(false);
    expect(
      searchResultSchema.safeParse({ ...result, kind: "clipboard" }).success,
    ).toBe(false);
    expect(
      searchResultSchema.safeParse({ ...result, revealable: undefined })
        .success,
    ).toBe(false);
  });

  it("accepts icons from the core's scheme or inline images only", () => {
    const app = {
      id: "app:/Applications/Safari.app",
      title: "Safari",
      subtitle: null,
      kind: "app",
      revealable: true,
      argument: null,
    };
    for (const icon of [
      "ratelpaw-icon://localhost/0123456789abcdef",
      "http://ratelpaw-icon.localhost/0123456789abcdef",
      "data:image/svg+xml,%3Csvg%3E",
    ])
      expect(searchResultSchema.safeParse({ ...app, icon }).success).toBe(true);
    for (const icon of [
      "https://example.com/icon.png",
      "http://ratelpaw-icon.localhost.evil.com/x",
      "file:///Applications/Safari.app",
      "javascript:alert(1)",
    ])
      expect(searchResultSchema.safeParse({ ...app, icon }).success).toBe(
        false,
      );
  });

  it("validates search responses and updates", () => {
    const row = {
      id: "builtin:quit",
      title: "Quit ratelpaw",
      subtitle: null,
      kind: "command",
      icon: null,
      revealable: false,
      argument: null,
    };
    expect(
      searchResponseSchema.safeParse({ results: [row], complete: false })
        .success,
    ).toBe(true);
    expect(searchResponseSchema.safeParse([row]).success).toBe(false);
    expect(
      searchResponseSchema.safeParse({
        results: Array.from({ length: MAX_RESULTS + 1 }, () => row),
        complete: true,
      }).success,
    ).toBe(false);
    expect(searchUpdatedSchema.safeParse({ query: "report" }).success).toBe(
      true,
    );
    expect(searchUpdatedSchema.safeParse({}).success).toBe(false);
  });
});

describe("tauri bridge helpers", () => {
  it("keeps the core's error code and message", () => {
    const error = toBridgeError({
      code: "unknown_result",
      message: "That result is no longer available.",
    });
    expect(error).toBeInstanceOf(BridgeError);
    expect(error.code).toBe("unknown_result");
    expect(error.message).toBe("That result is no longer available.");
  });

  it("wraps anything else as unknown", () => {
    expect(toBridgeError(new Error("boom")).code).toBe(UNKNOWN_ERROR_CODE);
    expect(toBridgeError("plain").message).toBe("plain");
  });

  it("rejects payloads that break the contract", () => {
    expect(() =>
      parsePayload(settingsSchema, { version: 1 }, "get_bootstrap"),
    ).toThrow(
      expect.objectContaining({ code: INVALID_RESPONSE_CODE }) as Error,
    );
  });

  it("defaults the clipboard settings like the core", () => {
    expect(macDefaults.shortcuts.clipboardHistory).toBe("CmdOrCtrl+Shift+C");
    expect(defaultSettings("windows").shortcuts.clipboardHistory).toBe(
      "Alt+Shift+V",
    );
    expect(macDefaults.clipboard).toMatchObject({
      enabled: true,
      maxItems: 500,
      maxDays: 30,
    });
    expect(macDefaults.clipboard.excludedApps).toContain(
      "com.1password.1password",
    );
    expect(defaultSettings("windows").clipboard.excludedApps).toContain(
      "1Password.exe",
    );
  });

  it.each([
    ["too many items", { maxItems: 5001 }],
    ["no items", { maxItems: 0 }],
    ["too many days", { maxDays: 366 }],
    ["a fractional day", { maxDays: 1.5 }],
    ["a blank excluded app", { excludedApps: [""] }],
    ["a padded excluded app", { excludedApps: [" com.app"] }],
    [
      "an excluded app with a control character",
      { excludedApps: ["com.a\u0000pp"] },
    ],
    ["an excluded app with a C1 control", { excludedApps: ["com.app\u0085"] }],
  ])("rejects clipboard settings with %s", (_, clipboard) => {
    const payload = {
      ...macDefaults,
      clipboard: { ...macDefaults.clipboard, ...clipboard },
    };
    expect(settingsSchema.safeParse(payload).success).toBe(false);
  });

  it("validates clipboard items, ids and thumbnail URLs", () => {
    const item = {
      id: "42",
      kind: "image",
      text: null,
      textLength: null,
      image: { url: "ratelpaw-clip://localhost/42", width: 10, height: 5 },
      sourceApp: "Preview",
      copiedAt: 1_700_000_000_000,
    };
    expect(clipboardItemSchema.safeParse(item).success).toBe(true);
    const windows = {
      ...item,
      image: { ...item.image, url: "http://ratelpaw-clip.localhost/42" },
    };
    expect(clipboardItemSchema.safeParse(windows).success).toBe(true);
    for (const id of ["0", "01", "-1", "a", "../42", ""])
      expect(clipboardItemSchema.safeParse({ ...item, id }).success).toBe(
        false,
      );
    for (const url of [
      "https://example.com/x.png",
      "file:///etc/passwd",
      "ratelpaw-icon://localhost/0123456789abcdef",
    ])
      expect(
        clipboardItemSchema.safeParse({
          ...item,
          image: { ...item.image, url },
        }).success,
      ).toBe(false);
    expect(
      clipboardPageSchema.safeParse({
        items: [item],
        recording: true,
        pasteAllowed: false,
      }).success,
    ).toBe(true);
  });

  it("validates paste outcomes and panel modes", () => {
    expect(
      pasteOutcomeSchema.safeParse({ pasted: false, reason: "accessibility" })
        .success,
    ).toBe(true);
    expect(
      pasteOutcomeSchema.safeParse({ pasted: false, reason: "nope" }).success,
    ).toBe(false);
    for (const mode of ["launcher", "files", "clipboard"])
      expect(panelModePayloadSchema.safeParse({ mode }).success).toBe(true);
    expect(panelModePayloadSchema.safeParse({ mode: "apps" }).success).toBe(
      false,
    );
    expect(panelModePayloadSchema.safeParse(null).success).toBe(false);
  });
});

describe("script and quicklink schemas", () => {
  it("requires the script folder and quicklinks in settings", () => {
    const { quicklinks: _links, ...withoutLinks } = macDefaults;
    expect(settingsSchema.safeParse(withoutLinks).success).toBe(false);
    expect(
      settingsSchema.safeParse({
        ...macDefaults,
        scripts: { folder: "/Users/me/scripts" },
      }).success,
    ).toBe(true);
    expect(
      settingsSchema.safeParse({ ...macDefaults, scripts: { folder: "" } })
        .success,
    ).toBe(false);
  });

  it("refuses quicklinks with other schemes or shared keywords", () => {
    const link = { id: "g", name: "Google", url: "https://g.co/?q={query}" };
    expect(quicklinkSchema.safeParse(link).success).toBe(true);
    for (const url of ["javascript:alert(1)", "file:///etc", "x-app://open"])
      expect(quicklinkSchema.safeParse({ ...link, url }).success).toBe(false);
    expect(
      quicklinkSchema.safeParse({ ...link, keyword: "two words" }).success,
    ).toBe(false);
    expect(quicklinkSchema.safeParse({ ...link, id: "a/b" }).success).toBe(
      false,
    );
    const twice = [
      { ...link, keyword: "g" },
      { ...link, id: "h", keyword: "G" },
    ];
    expect(quicklinksSchema.safeParse(twice).success).toBe(false);
  });

  it("counts characters as the core does, not UTF-16 units", () => {
    const link = { id: "e", name: "😀".repeat(100), url: "https://e.com" };
    // 100 emoji are 200 UTF-16 units but 100 characters: allowed.
    expect(quicklinkSchema.safeParse(link).success).toBe(true);
    expect(
      quicklinkSchema.safeParse({ ...link, name: "😀".repeat(101) }).success,
    ).toBe(false);
    expect(
      quicklinkSchema.safeParse({ ...link, keyword: "😀".repeat(32) }).success,
    ).toBe(true);
    expect(
      argumentSchema.safeParse("😀".repeat(MAX_ARGUMENT_LENGTH)).success,
    ).toBe(true);
    const result = {
      id: "script:a.sh",
      title: "A",
      subtitle: null,
      kind: "script",
      icon: null,
      revealable: true,
      argument: { placeholder: "😀".repeat(60), required: false, value: null },
    };
    expect(searchResultSchema.safeParse(result).success).toBe(true);
    expect(
      settingsSchema.safeParse({
        ...macDefaults,
        scripts: { folder: `/${"😀".repeat(1000)}` },
      }).success,
    ).toBe(true);
  });

  it("treats U+FEFF as a space, as the core does", () => {
    const link = { id: "b", name: "\ufeffName", url: "https://b.com" };
    expect(quicklinkSchema.safeParse(link).success).toBe(false);
    expect(
      quicklinkSchema.safeParse({ ...link, name: "Name", keyword: "k\ufeff" })
        .success,
    ).toBe(false);
  });

  it("compares keywords after NFC normalization", () => {
    const twice = [
      { id: "a", name: "A", url: "https://a.com", keyword: "caf\u00e9" },
      { id: "b", name: "B", url: "https://b.com", keyword: "CAFE\u0301" },
    ];
    expect(quicklinksSchema.safeParse(twice).success).toBe(false);
  });

  it("validates arguments and script output", () => {
    expect(argumentSchema.safeParse(null).success).toBe(true);
    expect(argumentSchema.safeParse("rust").success).toBe(true);
    expect(argumentSchema.safeParse("a\nb").success).toBe(false);
    expect(
      argumentSchema.safeParse("a".repeat(MAX_ARGUMENT_LENGTH + 1)).success,
    ).toBe(false);
    const output = {
      title: "Say Hello",
      exitCode: null,
      timedOut: true,
      timeoutSeconds: 30,
      output: "",
      truncated: false,
      deferred: false,
    };
    expect(runOutcomeSchema.parse(output)).toEqual(output);
    expect(runOutcomeSchema.parse(null)).toBeNull();
    expect(
      runOutcomeSchema.safeParse({ ...output, timeoutSeconds: 301 }).success,
    ).toBe(false);
  });
});

describe("settings window choices", () => {
  it("accepts a picked folder or app, or null when cancelled", () => {
    expect(scriptFolderChoiceSchema.parse("/Users/me/Scripts")).toBe(
      "/Users/me/Scripts",
    );
    expect(scriptFolderChoiceSchema.parse(null)).toBeNull();
    expect(excludedAppChoiceSchema.parse("com.example.Vault")).toBe(
      "com.example.Vault",
    );
    expect(excludedAppChoiceSchema.parse(null)).toBeNull();
  });

  it("refuses what the settings could not hold", () => {
    expect(scriptFolderChoiceSchema.safeParse("").success).toBe(false);
    expect(scriptFolderChoiceSchema.safeParse("a\nb").success).toBe(false);
    expect(excludedAppChoiceSchema.safeParse(" padded ").success).toBe(false);
    expect(excludedAppChoiceSchema.safeParse(5).success).toBe(false);
    // Only reverse-DNS characters, or an executable's name.
    expect(excludedAppChoiceSchema.parse("Vault.EXE")).toBe("Vault.EXE");
    // Like the core's `is_executable_name`, any character may come before
    // ".exe", line and paragraph separators included.
    for (const name of ["Va\u2028ult.exe", "Va\u2029ult.exe"])
      expect(excludedAppChoiceSchema.parse(name)).toBe(name);
    for (const bad of ["com.example/app", "com.example app", "Vault (1).cmd"])
      expect(excludedAppChoiceSchema.safeParse(bad).success, bad).toBe(false);
  });
});

describe("web search settings", () => {
  const macDefaults = defaultSettings("macos");

  it("default to Google and refuse unknown engines or fields", () => {
    expect(macDefaults.webSearch).toEqual({ engine: "google", customUrl: "" });
    expect(
      settingsSchema.safeParse({
        ...macDefaults,
        webSearch: { engine: "yahoo", customUrl: "" },
      }).success,
    ).toBe(false);
    const { webSearch: _omitted, ...withoutWeb } = macDefaults;
    expect(settingsSchema.safeParse(withoutWeb).success).toBe(false);
  });

  it("check the custom URL only while the custom engine is chosen", () => {
    const parse = (engine: string, customUrl: string) =>
      settingsSchema.safeParse({
        ...macDefaults,
        webSearch: { engine, customUrl },
      }).success;
    expect(parse("custom", "https://example.com/?q={query}")).toBe(true);
    expect(parse("custom", "https://example.com/")).toBe(false);
    expect(parse("custom", "")).toBe(false);
    expect(parse("bing", "half-typed")).toBe(true);
    expect(parse("bing", "a\nb")).toBe(false);
    expect(parse("off", "")).toBe(true);
  });

  it("accept web search results", () => {
    expect(
      searchResultSchema.safeParse({
        id: "web:0123456789abcdef",
        title: "Search “rust” · Safari",
        subtitle: "Google",
        kind: "web",
        icon: "ratelpaw-icon://localhost/0123456789abcdef",
        revealable: false,
        argument: null,
      }).success,
    ).toBe(true);
  });
});

describe("language and input source settings", () => {
  const macDefaults = defaultSettings("macos");
  const parse = (change: Record<string, unknown>) =>
    settingsSchema.safeParse({ ...macDefaults, ...change }).success;

  it("default to English and leaving the input source alone", () => {
    expect(macDefaults.language).toBe("en");
    expect(macDefaults.inputSource).toBeNull();
    expect(defaultSettings("windows").language).toBe("en");
  });

  it("accept the three languages only", () => {
    for (const language of ["system", "en", "ko"])
      expect(parse({ language }), language).toBe(true);
    for (const language of ["ja", "", "EN", null])
      expect(parse({ language }), String(language)).toBe(false);
    const { language: _omitted, ...withoutLanguage } = macDefaults;
    expect(settingsSchema.safeParse(withoutLanguage).success).toBe(false);
  });

  it("hold an input source id of printable ASCII without surrounding spaces", () => {
    for (const inputSource of [
      null,
      "com.apple.keylayout.ABC",
      "hkl:04120412:hangul",
      "org.unknown.keylayout.My Layout",
      "a".repeat(MAX_INPUT_SOURCE_ID),
    ])
      expect(parse({ inputSource }), String(inputSource)).toBe(true);
    for (const inputSource of [
      "",
      " abc",
      "abc ",
      "a\nb",
      "한글",
      "a".repeat(MAX_INPUT_SOURCE_ID + 1),
      5,
    ])
      expect(parse({ inputSource }), String(inputSource)).toBe(false);
  });

  it("check the listed input sources", () => {
    const korean = {
      id: "com.apple.inputmethod.Korean.2SetKorean",
      name: "2-Set Korean",
    };
    expect(inputSourceListSchema.safeParse([korean]).success).toBe(true);
    expect(inputSourceListSchema.safeParse([]).success).toBe(true);
    expect(inputSourceListSchema.safeParse([korean, korean]).success).toBe(
      false,
    );
    expect(
      inputSourceListSchema.safeParse([{ ...korean, name: "" }]).success,
    ).toBe(false);
    expect(
      inputSourceListSchema.safeParse([{ ...korean, name: "a\u0007" }]).success,
    ).toBe(false);
    expect(
      inputSourceListSchema.safeParse([{ ...korean, id: "bad\tid" }]).success,
    ).toBe(false);
    const many = Array.from({ length: MAX_INPUT_SOURCES + 1 }, (_, index) => ({
      id: `s${index}`,
      name: "S",
    }));
    expect(inputSourceListSchema.safeParse(many).success).toBe(false);
  });
});
