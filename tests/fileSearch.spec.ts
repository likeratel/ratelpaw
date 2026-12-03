import { expect, test, type Page } from "@playwright/test";
import {
  composeSyllable,
  endComposition,
  found,
  isMac,
  openPanel,
  pressComposingEnter,
  snapshot,
  webRows,
} from "./helpers";

const INPUT = "input[role=combobox]";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

/** File search's shortcut was pressed: the panel opens in file mode. */
async function openFileSearch(page: Page): Promise<void> {
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("files"));
  await expect(
    page.getByRole("combobox", { name: "Search files" }),
  ).toBeFocused();
}

test("file mode is marked, asks for a name and lists nothing yet", async ({
  page,
}) => {
  await openFileSearch(page);
  await expect(page.locator(".panel-mode-chip")).toHaveText("Files");
  await expect(page.locator(INPUT)).toHaveAttribute(
    "placeholder",
    "Search files by name…",
  );
  await expect(page.getByRole("status")).toHaveText("Type to search files.");
  await expect(page.getByRole("option")).toHaveCount(0);
  // One character is too short for files: still the hint, not "no match".
  await page.keyboard.type("r");
  await expect(page.getByRole("status")).toHaveText("Type to search files.");
  await expect(page.getByRole("option")).toHaveCount(0);
});

test("file mode lists files only: no apps, commands or web search", async ({
  page,
}) => {
  await openFileSearch(page);
  await page.keyboard.type("safari");
  await expect(page.getByRole("option")).toHaveText([/safari-bookmarks\.html/]);
  await expect(page.getByRole("option").first()).toContainText("~/Desktop");
  await expect(page.locator(".panel-section")).toHaveText(["Files"]);
  await expect(webRows(page)).toHaveCount(0);
  await expect(page.locator(".panel-hints")).toContainText(
    /Show in (Finder|Explorer)/,
  );
  const after = await snapshot(page);
  expect(after.scopes.at(-1)).toBe("files");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Desktop/safari-bookmarks.html"]);
});

test("folders show as folders under the one Files heading", async ({
  page,
}) => {
  await openFileSearch(page);
  await page.keyboard.type("invoice");
  const rows = page.getByRole("option");
  await expect(rows).toHaveText([/Invoices/, /invoice-1042\.pdf/]);
  await expect(rows.nth(0)).toHaveAttribute("data-kind", "folder");
  await expect(rows.nth(0)).toContainText("Folder");
  await expect(rows.nth(1)).toHaveAttribute("data-kind", "file");
  await expect(rows.nth(1)).toContainText("File");
  await expect(page.locator(".panel-section")).toHaveText(["Files"]);
  await expect(page.locator(".panel-section")).toHaveAttribute(
    "data-kind",
    "file",
  );
});

test("a file can be shown in its folder", async ({ page }) => {
  await openFileSearch(page);
  await page.keyboard.type("report");
  await expect(found(page).first()).toContainText("Quarterly Report.pdf");
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect
    .poll(async () => (await snapshot(page)).revealed)
    .toEqual(["file:/Users/me/Documents/Quarterly Report.pdf"]);
});

test("the launcher lists no files", async ({ page }) => {
  await page.keyboard.type("report");
  await expect(webRows(page)).toHaveCount(3);
  await expect(found(page)).toHaveCount(0);
  await expect(page.locator(".panel-mode-chip")).toHaveCount(0);
  await expect(page.locator(INPUT)).toHaveAttribute(
    "placeholder",
    "Search apps and commands…",
  );
  expect((await snapshot(page)).scopes).not.toContain("files");
});

test("the other mode's shortcut switches modes and clears the query", async ({
  page,
}) => {
  await page.keyboard.type("safari");
  await expect(found(page)).toHaveText([/Safari/]);
  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("files"),
  );
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.locator(".panel-mode-chip")).toHaveText("Files");
  await expect(page.getByRole("status")).toHaveText("Type to search files.");
  await page.keyboard.type("safari");
  await expect(page.getByRole("option")).toHaveText([/safari-bookmarks\.html/]);

  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("launcher"),
  );
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.locator(".panel-mode-chip")).toHaveCount(0);
  await expect(found(page).first()).toContainText("Open RatelPaw settings");
  await expect(page.locator(INPUT)).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
});

test("the same mode's shortcut closes the panel", async ({ page }) => {
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("launcher"),
  );
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);

  await openFileSearch(page);
  await page.evaluate(() => window.__ratelpawFake?.pressModeShortcut("files"));
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(2);
});

test("the launcher's “Search files” command opens file mode", async ({
  page,
}) => {
  await page.keyboard.type("search files");
  await expect(found(page).first()).toContainText("Search files");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("combobox", { name: "Search files" }),
  ).toBeFocused();
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.locator(".panel-mode-chip")).toHaveText("Files");
  await page.keyboard.type("report");
  await expect(page.getByRole("option").first()).toContainText(
    "Quarterly Report.pdf",
  );
  const after = await snapshot(page);
  expect(after.ran).toEqual(["builtin:file-search"]);
  expect(after.hidden).toBe(0);
  // In file mode now, the file search shortcut closes the panel.
  await page.evaluate(() => window.__ratelpawFake?.pressModeShortcut("files"));
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
});

test("a mode switch drops an Enter queued in file mode", async ({ page }) => {
  await openFileSearch(page);
  await page.evaluate(() => {
    window.__ratelpawFake?.setSearchDelay(150);
    window.__ratelpawFake?.setFileDelay(400);
  });
  await page.keyboard.type("report");
  // Queued: no rows of "report" are on screen yet.
  await page.keyboard.press("Enter");
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("launcher"),
  );
  await expect(page.locator(".panel-mode-chip")).toHaveCount(0);
  await expect(page.locator(INPUT)).toHaveValue("");
  // Long enough for the files of "report" to have come in.
  await page.waitForTimeout(800);
  const after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.hidden).toBe(0);
  await expect(found(page).first()).toContainText("Open RatelPaw settings");
});

test("an answer still on its way when the mode switches is not shown", async ({
  page,
}) => {
  await openFileSearch(page);
  await page.evaluate(() => window.__ratelpawFake?.holdSearches());
  await page.keyboard.type("report");
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("launcher"),
  );
  await expect(page.locator(".panel-mode-chip")).toHaveCount(0);
  await page.evaluate(() => window.__ratelpawFake?.releaseSearches());
  await expect(found(page).first()).toContainText("Open RatelPaw settings");
  await page.waitForTimeout(300);
  await expect(
    page.getByRole("option", { name: /Quarterly Report/ }),
  ).toHaveCount(0);
  await expect(page.getByRole("option", { name: /report-draft/ })).toHaveCount(
    0,
  );
});

test("a composing Enter in file mode runs the file once, even if late files land before the commit", async ({
  page,
}) => {
  await openFileSearch(page);
  await page.evaluate(() => window.__ratelpawFake?.holdLateFiles());
  await composeSyllable(page, "세", "금");
  await expect(page.getByRole("status")).toHaveText("Searching…");
  await pressComposingEnter(page);
  // The files for the query land between the Enter and the commit.
  await page.evaluate(() => window.__ratelpawFake?.releaseLateFiles());
  await expect(page.getByRole("option").first()).toContainText(
    "세금계산서-2026.xlsx",
  );
  await endComposition(page);
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["file:/Users/me/Documents/세금계산서-2026.xlsx"]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toHaveLength(1);
});

test("the panel's shortcut switches clipboard history to the launcher", async ({
  page,
}) => {
  await page.keyboard.type("clipboard");
  await expect(found(page).first()).toContainText("Clipboard history");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("combobox", { name: "Search clipboard history" }),
  ).toBeFocused();
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("launcher"),
  );
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
});
test("opening always starts in the mode asked for", async ({ page }) => {
  await openFileSearch(page);
  await page.keyboard.type("report");
  await expect(page.getByRole("option").first()).toContainText(
    "Quarterly Report.pdf",
  );
  // The tray's "Open RatelPaw" opens the launcher.
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("launcher"));
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.locator(".panel-mode-chip")).toHaveCount(0);
  await expect(found(page).first()).toContainText("Open RatelPaw settings");
  await openFileSearch(page);
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.getByRole("status")).toHaveText("Type to search files.");
});

test("file mode switches to clipboard history and back by shortcut", async ({
  page,
}) => {
  await openFileSearch(page);
  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("clipboard"),
  );
  await expect(
    page.getByRole("combobox", { name: "Search clipboard history" }),
  ).toBeVisible();
  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("files"),
  );
  await expect(
    page.getByRole("combobox", { name: "Search files" }),
  ).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
});

test("file mode follows the language", async ({ page }) => {
  await openFileSearch(page);
  await page.evaluate(() => window.__ratelpawFake?.setLanguage("ko"));
  await expect(page.locator(".panel-mode-chip")).toHaveText("파일");
  await expect(page.getByRole("status")).toHaveText("파일 이름을 입력하세요.");
  await expect(page.locator(INPUT)).toHaveAttribute(
    "placeholder",
    "파일 이름으로 검색…",
  );
});

test("the footer's keys are the ones that work in file mode", async ({
  page,
}) => {
  await openFileSearch(page);
  const hints = page.locator(".panel-hints");
  await expect(hints).toContainText("Clipboard history");
  await expect(hints).not.toContainText("Run");
  await page.keyboard.type("report");
  await expect(page.getByRole("option")).toHaveCount(2);
  await expect(hints).toContainText("Run");
  await expect(hints).toContainText("Quick run");
  await expect(hints).not.toContainText("Argument");
  const reveal = (await isMac(page)) ? "Show in Finder" : "Show in Explorer";
  await expect(hints).toContainText(reveal);
});
