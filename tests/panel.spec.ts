import { expect, test } from "@playwright/test";
import {
  found,
  isMac,
  openPanel,
  pressPhysical,
  snapshot,
  webRows,
} from "./helpers";

const INPUT = "input[role=combobox]";
/**
 * Longer than the panel waits after searching a query once more before it
 * treats the answer as complete (`QUEUED_RUN_RETRY_MS`).
 */
const QUEUED_SETTLE_MS = 1300;

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

test("lists the built-in commands and filters as you type", async ({
  page,
}) => {
  await expect(found(page)).toHaveText([
    /Open ratelpaw settings/,
    /Restart ratelpaw/,
    /Quit ratelpaw/,
    /Clipboard history/,
    /Start screen saver/,
  ]);
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();

  await page.keyboard.type("quit");
  await expect(found(page)).toHaveText([/Quit ratelpaw/]);

  // Nothing else matches: only the web search items are left.
  await page.keyboard.type("zzz");
  await expect(found(page)).toHaveCount(0);
  await expect(webRows(page)).toHaveCount(3);
});

test("moves with the arrow keys and runs with Enter", async ({ page }) => {
  const options = found(page);
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(options.nth(4)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(options.nth(2)).toHaveAttribute("aria-selected", "true");

  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("runs a row directly with the quick-run keys", async ({ page }) => {
  const quickRun = (await isMac(page)) ? "⌘2" : "Ctrl+2";
  await expect(found(page).nth(1)).toContainText(quickRun);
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
    window.__ratelpawFake?.failNextRun(
      "window_failed",
      "The settings window could not be shown.",
    ),
  );
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText(
    "Couldn't run “Open ratelpaw settings”.",
  );
  expect((await snapshot(page)).ran).toEqual([]);
  expect((await snapshot(page)).hidden).toBe(0);
});

test("starts fresh each time the panel opens", async ({ page }) => {
  await page.keyboard.type("quit");
  await expect(found(page)).toHaveCount(1);
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("combobox")).toHaveValue("");
  await expect(found(page)).toHaveCount(5);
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
  await expect(found(page)).toHaveText([/Open ratelpaw settings/]);
  await cdp.send("Input.insertText", { text: "설정" });
  await expect(page.getByRole("combobox")).toHaveValue("설정");
  await expect(found(page)).toHaveCount(1);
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
  await expect(found(page)).toHaveText([/Quit ratelpaw/]);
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
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(400));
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
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(400));
  await page.keyboard.type("ratelpaw 종료");
  await page.keyboard.press("ControlOrMeta+Digit1");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["builtin:quit"]);
});

test("reopening clears the previous rows before the new ones arrive", async ({
  page,
}) => {
  await page.keyboard.type("quit");
  await expect(found(page)).toHaveCount(1);
  await page.evaluate(() => {
    window.__ratelpawFake?.setSearchDelay(400);
    window.__ratelpawFake?.emitPanelShown();
  });
  await expect(found(page)).toHaveCount(0);
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await page.keyboard.press("Enter");
  await expect(found(page)).toHaveCount(5);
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
    await expect(found(page)).toHaveText([/Quit ratelpaw/]);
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
  await page.evaluate(() => window.__ratelpawFake?.setSearchError("boom"));
  await page.keyboard.type("q");
  await expect(page.getByRole("alert")).toContainText("Couldn't search.");
  await page.keyboard.press("Enter");
  await page.evaluate(() => window.__ratelpawFake?.setSearchError(null));
  await page.keyboard.type("uit");
  await expect(found(page)).toHaveText([/Quit ratelpaw/]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toEqual([]);
});

test("Enter while a search is pending, then more typing, runs nothing", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(300));
  await page.keyboard.type("qu");
  await page.keyboard.press("Enter");
  await page.keyboard.type("it");
  await expect(found(page)).toHaveText([/Quit ratelpaw/]);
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
    window.__ratelpawFake?.failNextRun("window_failed", "No window."),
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
  const options = found(page);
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
  await expect(found(page)).toHaveText([/계산기/]);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["app:/System/Applications/Calculator.app"]);
});

test("reveals the selected app with the secondary key", async ({ page }) => {
  await page.keyboard.type("safari");
  await expect(found(page).first()).toContainText("Safari");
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
  await page.evaluate(() => window.__ratelpawFake?.holdLateFiles());
  await page.keyboard.type("report");
  // No app or command matches; the files are still being looked up, and
  // only the web search items are on screen meanwhile.
  await expect(webRows(page)).toHaveCount(3);
  await expect(found(page)).toHaveCount(0);
  await expect(page.getByRole("listbox")).toHaveAttribute("aria-busy", "true");
  await page.evaluate(() => window.__ratelpawFake?.releaseLateFiles());
  await expect(found(page)).toHaveText([
    /Quarterly Report\.pdf/,
    /report-draft\.docx/,
  ]);
  // The files come above the web search items.
  await expect(page.getByRole("option").nth(2)).toHaveAttribute(
    "data-kind",
    "web",
  );
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Documents/Quarterly Report.pdf"]);
});

test("Enter runs the rows on screen while files are still coming", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setFileDelay(1000));
  await page.keyboard.type("safari");
  await expect(found(page)).toHaveText([/Safari/]);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["app:/Applications/Safari.app"]);
});

test("Enter before any rows waits for late files that rank first", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelpawFake?.setSearchDelay(150);
    window.__ratelpawFake?.setFileDelay(300);
    window.__ratelpawFake?.setLateFilesFirst(true);
  });
  await page.keyboard.type("safari");
  // Pressed before any row of "safari" was on screen.
  await page.keyboard.press("Enter");
  await expect(found(page)).toHaveText([/safari-bookmarks\.html/, /Safari/]);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Desktop/safari-bookmarks.html"]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toHaveLength(1);
});

test("Enter before the rows waits through a web-only answer for the files", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelpawFake?.setSearchDelay(150);
    window.__ratelpawFake?.setFileDelay(400);
  });
  await page.keyboard.type("report");
  // Pressed before any row of "report" was on screen. The first answer has
  // only the web search items: the request waits for the files.
  await page.keyboard.press("Enter");
  await expect(webRows(page)).toHaveCount(3);
  expect((await snapshot(page)).ran).toEqual([]);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Documents/Quarterly Report.pdf"]);
  expect((await snapshot(page)).webSearches).toEqual([]);
});

test("the selected row stays selected when late rows move it", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelpawFake?.setFileDelay(400);
    window.__ratelpawFake?.setLateFilesFirst(true);
  });
  await page.keyboard.type("safari");
  await expect(found(page)).toHaveText([/Safari/]);
  await expect(found(page).first()).toHaveAttribute("aria-selected", "true");
  await expect(found(page)).toHaveCount(2);
  const app = found(page).nth(1);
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
    window.__ratelpawFake?.setSearchDelay(150);
    window.__ratelpawFake?.setFileDelay(300);
    window.__ratelpawFake?.setLateTiming("before");
  });
  await page.keyboard.type("report");
  // Pressed before the rows of "report" were on screen.
  await page.keyboard.press("Enter");
  await expect(found(page)).toHaveText([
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
    window.__ratelpawFake?.setFileDelay(300);
    window.__ratelpawFake?.setLateTiming("never");
  });
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(150));
  await page.keyboard.type("report");
  // Pressed before the rows of "report" were on screen.
  await page.keyboard.press("Enter");
  await expect(webRows(page)).toHaveCount(3);
  // Searched once more, then settled as complete: only web search items
  // are left, and a request the user made without seeing them never
  // searches the web. It is dropped with the default browser's item
  // selected, so the next Enter searches.
  await expect
    .poll(
      async () =>
        (await snapshot(page)).queries.filter((query) => query === "report")
          .length,
      { timeout: 5000 },
    )
    .toBe(2);
  await page.waitForTimeout(QUEUED_SETTLE_MS);
  let after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.webSearches).toEqual([]);
  await expect(webRows(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([
      {
        browser: "com.apple.Safari",
        url: "https://www.google.com/search?q=report",
      },
    ]);
  after = await snapshot(page);
  expect(after.ran).toHaveLength(1);
});

test("with web search off, a lost announcement settles on no results", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelpawFake?.setWebSearchEngine("off");
    window.__ratelpawFake?.setFileDelay(300);
    window.__ratelpawFake?.setLateTiming("never");
  });
  await page.keyboard.type("report");
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await page.keyboard.press("Enter");
  // Searched once more, then settled as complete with nothing to run.
  await expect(page.getByRole("status")).toHaveText(
    "Nothing matches; try a shorter word.",
    {
      timeout: 5000,
    },
  );
  const after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.queries.filter((query) => query === "report")).toHaveLength(2);
});

test("a lost announcement still runs the rows that are in", async ({
  page,
}) => {
  await page.evaluate(() => {
    window.__ratelpawFake?.setSearchDelay(150);
    window.__ratelpawFake?.setFileDelay(300);
    window.__ratelpawFake?.setLateTiming("never");
  });
  await page.keyboard.type("safari");
  await page.keyboard.press("Enter");
  await expect(found(page)).toHaveText([/Safari/]);
  expect((await snapshot(page)).ran).toEqual([]);
  await expect
    .poll(async () => (await snapshot(page)).ran, { timeout: 5000 })
    .toEqual(["app:/Applications/Safari.app"]);
});

test("a mousemove where the pointer already was does not select a row", async ({
  page,
}) => {
  await page.keyboard.type("safari");
  await expect(found(page)).toHaveCount(2);
  const options = page.getByRole("option");
  const moveOver = (index: number, x: number, y: number) =>
    options.nth(index).evaluate(
      (row, at) =>
        row.dispatchEvent(
          new MouseEvent("mousemove", {
            bubbles: true,
            screenX: at.x,
            screenY: at.y,
          }),
        ),
      { x, y },
    );
  // The first event only records where the pointer is; a real move then
  // selects the row under it.
  await moveOver(1, 99, 100);
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  await moveOver(1, 100, 100);
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  // What browsers send after the list scrolls under a resting pointer: a
  // mousemove at the same place over another row. The keyboard keeps it.
  await moveOver(2, 100, 100);
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  // The pointer moving again does select.
  await moveOver(2, 101, 100);
  await expect(options.nth(2)).toHaveAttribute("aria-selected", "true");
});

test("the pointer coming into the list selects only once it moves", async ({
  page,
}) => {
  await page.keyboard.type("safari");
  const options = page.getByRole("option");
  await expect(options.nth(2)).toBeVisible();
  const box = await options.nth(1).boundingBox();
  if (box === null) throw new Error("row 1 has no box");
  // One step from outside: the list records where the pointer came in.
  await page.mouse.move(box.x + 20, box.y + 5);
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  // A move inside the list selects the row under the pointer.
  await page.mouse.move(box.x + 22, box.y + 6);
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  // Leaving and coming back records again before it selects.
  await page.keyboard.press("ArrowUp");
  await page.mouse.move(0, 0);
  await page.mouse.move(box.x + 20, box.y + 5);
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
});

test("groups the rows under a heading per kind and marks the selected row's key", async ({
  page,
}) => {
  await page.keyboard.type("safari");
  await expect(page.locator(".panel-section")).toHaveText([
    "Apps",
    "Files",
    "Web search",
  ]);
  const keys = page.locator(".panel-result-key");
  await expect(keys.first()).toHaveText("↵");
  await expect(keys.nth(1)).toHaveText((await isMac(page)) ? "⌘2" : "Ctrl+2");
  await page.keyboard.press("ArrowDown");
  await expect(keys.first()).toHaveText((await isMac(page)) ? "⌘1" : "Ctrl+1");
  await expect(keys.nth(1)).toHaveText("↵");
});

test("the footer lists only keys that work", async ({ page }) => {
  const hints = page.locator(".panel-hints");
  await expect(hints).toContainText("Quick run");
  await expect(hints).toContainText("Clipboard history");
  await page.goto("/?view=panel&fake-unavailable=clipboardHistory");
  await expect(page.getByRole("option").first()).toBeVisible();
  await expect(hints).toContainText("Quick run");
  await expect(hints).not.toContainText("Clipboard history");
});

test("shows the paw stamp when only web search items match", async ({
  page,
}) => {
  await page.keyboard.type("zzqx");
  await expect(webRows(page)).toHaveCount(3);
  await expect(
    page.getByText("Nothing on this computer matches"),
  ).toBeVisible();
  await expect(page.locator(".panel-empty-stamp")).toBeVisible();
});

test("coming back to the first row also shows its heading", async ({
  page,
}) => {
  await page.setViewportSize({ width: 680, height: 440 });
  await page.keyboard.type("a");
  const options = page.getByRole("option");
  await expect.poll(() => options.count()).toBeGreaterThan(8);
  await page.keyboard.press("ArrowUp");
  await expect(options.last()).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".panel-section").first()).not.toBeInViewport();
  await page.keyboard.press("ArrowDown");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".panel-section").first()).toBeInViewport({
    ratio: 1,
  });
});
