import { expect, test } from "@playwright/test";
import { isMac, openPanel, pressPhysical, snapshot } from "./helpers";

const INPUT = "input[role=combobox]";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

test("lists the built-in commands and filters as you type", async ({
  page,
}) => {
  await expect(page.getByRole("option")).toHaveText([
    /Open ratelrun Settings/,
    /Restart ratelrun/,
    /Quit ratelrun/,
    /Clipboard History/,
  ]);
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();

  await page.keyboard.type("quit");
  await expect(page.getByRole("option")).toHaveText([/Quit ratelrun/]);

  await page.keyboard.type("zzz");
  await expect(page.getByRole("status")).toHaveText("No results");
});

test("moves with the arrow keys and runs with Enter", async ({ page }) => {
  const options = page.getByRole("option");
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(options.nth(3)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await expect(options.nth(2)).toHaveAttribute("aria-selected", "true");

  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("runs a row directly with the quick-run keys", async ({ page }) => {
  const quickRun = (await isMac(page)) ? "⌘2" : "Ctrl+2";
  await expect(page.getByRole("option").nth(1)).toContainText(quickRun);
  await page.keyboard.press("ControlOrMeta+Digit2");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:restart"]);
});

test("reads quick-run keys by position with Korean input on", async ({
  page,
}) => {
  const mac = await isMac(page);
  // With 두벌식 active the key reports "Process", but the code is Digit3.
  await pressPhysical(page, INPUT, {
    code: "Digit3",
    key: "Process",
    metaKey: mac,
    ctrlKey: !mac,
  });
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("asks the core to hide on Escape", async ({ page }) => {
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  expect((await snapshot(page)).ran).toEqual([]);
});

test("shows a failure instead of pretending it ran", async ({ page }) => {
  await page.evaluate(() =>
    window.__ratelrunFake?.failNextRun(
      "window_failed",
      "The settings window could not be shown.",
    ),
  );
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText(
    "Couldn't run “Open ratelrun Settings”.",
  );
  expect((await snapshot(page)).ran).toEqual([]);
  expect((await snapshot(page)).hidden).toBe(0);
});

test("starts fresh each time the panel opens", async ({ page }) => {
  await page.keyboard.type("quit");
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown());
  await expect(page.getByRole("combobox")).toHaveValue("");
  await expect(page.getByRole("option")).toHaveCount(4);
});

test("updates results while Hangul is still being composed", async ({
  page,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "uses the Chrome DevTools Protocol");
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.imeSetComposition", {
    text: "설",
    selectionStart: 1,
    selectionEnd: 1,
  });
  await expect(page.getByRole("combobox")).toHaveValue("설");
  await expect(page.getByRole("option")).toHaveText([/Open ratelrun Settings/]);
  await cdp.send("Input.insertText", { text: "설정" });
  await expect(page.getByRole("combobox")).toHaveValue("설정");
  await expect(page.getByRole("option")).toHaveCount(1);
});

test("Enter during Hangul composition runs once the syllable commits", async ({
  page,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "uses the Chrome DevTools Protocol");
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.imeSetComposition", {
    text: "종",
    selectionStart: 1,
    selectionEnd: 1,
  });
  await expect(page.getByRole("option")).toHaveText([/Quit ratelrun/]);
  // Chrome flags the Enter that commits a syllable as composing.
  await pressPhysical(page, INPUT, {
    code: "Enter",
    key: "Enter",
    isComposing: true,
  });
  expect((await snapshot(page)).ran).toEqual([]);
  await cdp.send("Input.insertText", { text: "종" });
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("Enter while a search is pending runs a row of the new query", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setSearchDelay(400));
  // The rows on screen still answer "" (Open Settings first).
  await page.keyboard.type("quit");
  await page.keyboard.press("Enter");
  expect((await snapshot(page)).ran).toEqual([]);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("a quick-run key while a search is pending uses the new rows", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setSearchDelay(400));
  await page.keyboard.type("ratelrun 종료");
  await page.keyboard.press("ControlOrMeta+Digit1");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("reopening clears the previous rows before the new ones arrive", async ({
  page,
}) => {
  await page.keyboard.type("quit");
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.evaluate(() => {
    window.__ratelrunFake?.setSearchDelay(400);
    window.__ratelrunFake?.emitPanelShown();
  });
  await expect(page.getByRole("option")).toHaveCount(0);
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option")).toHaveCount(4);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:open-settings"]);
});

for (const order of ["before", "after"] as const) {
  test(`a duplicate plain Enter ${order} the syllable commits runs once`, async ({
    page,
    browserName,
  }) => {
    test.skip(browserName !== "chromium", "uses the Chrome DevTools Protocol");
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Input.imeSetComposition", {
      text: "종",
      selectionStart: 1,
      selectionEnd: 1,
    });
    await expect(page.getByRole("option")).toHaveText([/Quit ratelrun/]);
    // WebView2: the committing Enter comes once composing, once plain.
    await pressPhysical(page, INPUT, {
      code: "Enter",
      key: "Enter",
      isComposing: true,
    });
    if (order === "before")
      await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
    await cdp.send("Input.insertText", { text: "종" });
    if (order === "after")
      await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
    await expect
      .poll(async () => (await snapshot(page)).ran)
      .toEqual(["builtin:quit"]);
    // Give a second run every chance to happen.
    await page.waitForTimeout(300);
    expect((await snapshot(page)).ran).toEqual(["builtin:quit"]);
  });
}

test("Enter during a failed search, then more typing, runs nothing", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setSearchError("boom"));
  await page.keyboard.type("q");
  await expect(page.getByRole("alert")).toContainText("Couldn't search.");
  await page.keyboard.press("Enter");
  await page.evaluate(() => window.__ratelrunFake?.setSearchError(null));
  await page.keyboard.type("uit");
  await expect(page.getByRole("option")).toHaveText([/Quit ratelrun/]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toEqual([]);
});

test("Enter while a search is pending, then more typing, runs nothing", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setSearchDelay(300));
  await page.keyboard.type("qu");
  await page.keyboard.press("Enter");
  await page.keyboard.type("it");
  await expect(page.getByRole("option")).toHaveText([/Quit ratelrun/]);
  await page.waitForTimeout(400);
  expect((await snapshot(page)).ran).toEqual([]);
});

/** Composition events as an IME would send them, without CDP. */
async function compose(
  page: import("@playwright/test").Page,
  type: "compositionstart" | "compositionupdate" | "compositionend",
  data: string,
): Promise<void> {
  await page
    .locator(INPUT)
    .evaluate(
      (element, init) =>
        element.dispatchEvent(
          new CompositionEvent(init.type, { data: init.data, bubbles: true }),
        ),
      { type, data },
    );
}

test("a composition that never ends does not swallow later Enters", async ({
  page,
}) => {
  await compose(page, "compositionstart", "");
  await compose(page, "compositionupdate", "종");
  await pressPhysical(page, INPUT, {
    code: "Enter",
    key: "Enter",
    isComposing: true,
  });
  // No compositionend arrives; the user leaves the input and comes back.
  await page.locator(INPUT).evaluate((element) => {
    (element as HTMLInputElement).blur();
    (element as HTMLInputElement).focus();
  });
  await page.waitForTimeout(350);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:open-settings"]);
});

test("a new composition forgets an Enter left by the previous one", async ({
  page,
}) => {
  await compose(page, "compositionstart", "");
  await compose(page, "compositionupdate", "종");
  await pressPhysical(page, INPUT, {
    code: "Enter",
    key: "Enter",
    isComposing: true,
  });
  await compose(page, "compositionstart", "");
  await compose(page, "compositionupdate", "a");
  await compose(page, "compositionend", "a");
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toEqual([]);
});

test("only one Enter is swallowed after a composition run", async ({
  page,
}) => {
  await compose(page, "compositionstart", "");
  await compose(page, "compositionupdate", "종");
  await pressPhysical(page, INPUT, {
    code: "Enter",
    key: "Enter",
    isComposing: true,
  });
  await page.evaluate(() =>
    window.__ratelrunFake?.failNextRun("window_failed", "No window."),
  );
  await compose(page, "compositionend", "종");
  await expect(page.getByRole("alert")).toContainText("Couldn't run");
  // The duplicate is dropped; a deliberate retry right after still runs.
  await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
  await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:open-settings"]);
});

test("shows apps with icons, files with their folders and kind labels", async ({
  page,
}) => {
  await page.keyboard.type("safari");
  const options = page.getByRole("option");
  await expect(options).toHaveCount(2);
  await expect(options.nth(0)).toContainText("Safari");
  await expect(options.nth(0)).toContainText("App");
  await expect(options.nth(0).locator("img")).toHaveAttribute(
    "src",
    /^data:image\/svg\+xml,/,
  );
  await expect(options.nth(1)).toContainText("safari-bookmarks.html");
  await expect(options.nth(1)).toContainText("~/Desktop");
  await expect(options.nth(1)).toContainText("File");
});

test("finds an app by its initial consonants", async ({ page }) => {
  await page.keyboard.insertText("ㄱㅅㄱ");
  await expect(page.getByRole("option")).toHaveText([/계산기/]);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["app:/System/Applications/Calculator.app"]);
});

test("reveals the selected app with the secondary key", async ({ page }) => {
  await page.keyboard.type("safari");
  await expect(page.getByRole("option").first()).toContainText("Safari");
  await expect(page.locator(".panel-hints")).toContainText(
    /Show in (Finder|Explorer)/,
  );
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect
    .poll(async () => (await snapshot(page)).revealed)
    .toEqual(["app:/Applications/Safari.app"]);
  expect((await snapshot(page)).ran).toEqual([]);
});

test("commands have no folder to reveal", async ({ page }) => {
  await expect(page.locator(".panel-hints")).not.toContainText("Show in");
  await page.keyboard.press("ControlOrMeta+Enter");
  await page.waitForTimeout(200);
  const after = await snapshot(page);
  expect(after.revealed).toEqual([]);
  expect(after.ran).toEqual([]);
});

test("late file results join the rows of the same query", async ({ page }) => {
  await page.evaluate(() => window.__ratelrunFake?.setFileDelay(300));
  await page.keyboard.type("report");
  // No app or command matches; the files are still being looked up.
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await expect(page.getByRole("option")).toHaveText([
    /Quarterly Report\.pdf/,
    /report-draft\.docx/,
  ]);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Documents/Quarterly Report.pdf"]);
});

test("Enter runs the rows on screen while files are still coming", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setFileDelay(1000));
  await page.keyboard.type("safari");
  await expect(page.getByRole("option")).toHaveText([/Safari/]);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["app:/Applications/Safari.app"]);
});

test("Enter before any rows waits for late files that rank first", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelrunFake?.setSearchDelay(150);
    window.__ratelrunFake?.setFileDelay(300);
    window.__ratelrunFake?.setLateFilesFirst(true);
  });
  await page.keyboard.type("safari");
  // Pressed before any row of "safari" was on screen.
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option")).toHaveText([
    /safari-bookmarks\.html/,
    /Safari/,
  ]);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Desktop/safari-bookmarks.html"]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toHaveLength(1);
});

test("Enter on an answer with no rows yet runs once files arrive", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setFileDelay(400));
  await page.keyboard.type("report");
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await page.keyboard.press("Enter");
  expect((await snapshot(page)).ran).toEqual([]);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Documents/Quarterly Report.pdf"]);
});

test("the selected row stays selected when late rows move it", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelrunFake?.setFileDelay(400);
    window.__ratelrunFake?.setLateFilesFirst(true);
  });
  await page.keyboard.type("safari");
  await expect(page.getByRole("option")).toHaveText([/Safari/]);
  await expect(page.getByRole("option").first()).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(page.getByRole("option")).toHaveCount(2);
  const app = page.getByRole("option").nth(1);
  await expect(app).toContainText("App");
  await expect(app).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["app:/Applications/Safari.app"]);
});

test("an announcement that overtakes its answer still brings the files", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelrunFake?.setFileDelay(300);
    window.__ratelrunFake?.setLateTiming("before");
  });
  await page.keyboard.type("report");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option")).toHaveText([
    /Quarterly Report\.pdf/,
    /report-draft\.docx/,
  ]);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Documents/Quarterly Report.pdf"]);
});

test("a lost announcement does not leave Enter on no rows pending", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelrunFake?.setFileDelay(300);
    window.__ratelrunFake?.setLateTiming("never");
  });
  await page.keyboard.type("report");
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await page.keyboard.press("Enter");
  // Searched once more, then settled as complete with nothing to run.
  await expect(page.getByRole("status")).toHaveText("No results", {
    timeout: 5000,
  });
  const after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.queries.filter((query) => query === "report")).toHaveLength(2);
});

test("a lost announcement still runs the rows that are in", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelrunFake?.setSearchDelay(150);
    window.__ratelrunFake?.setFileDelay(300);
    window.__ratelrunFake?.setLateTiming("never");
  });
  await page.keyboard.type("safari");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option")).toHaveText([/Safari/]);
  expect((await snapshot(page)).ran).toEqual([]);
  await expect
    .poll(async () => (await snapshot(page)).ran, { timeout: 5000 })
    .toEqual(["app:/Applications/Safari.app"]);
});
