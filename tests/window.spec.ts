import { expect, test, type Page } from "@playwright/test";
import { found, openPanel, snapshot } from "./helpers";

const INPUT = "input[role=combobox]";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

async function search(page: Page, query: string): Promise<void> {
  await page.locator(INPUT).fill(query);
  await expect(found(page).first()).toBeVisible();
}

test("window commands are found by typing, not listed empty", async ({
  page,
}) => {
  await expect(found(page)).toHaveCount(6);
  await expect(found(page)).not.toContainText([/Left Half/]);

  await search(page, "left half");
  await expect(found(page)).toHaveText([/Left Half/]);
  await expect(found(page)).toContainText("Window management");

  await search(page, "window");
  await expect(found(page)).toHaveCount(17);
});

test("quarters and thirds are found and run like the halves", async ({
  page,
}) => {
  await search(page, "top left quarter");
  await expect(found(page).first()).toContainText("Top Left Quarter");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).windowsArranged)
    .toEqual(["window:top-left-quarter"]);

  await openPanel(page);
  await search(page, "가운데 1/3");
  await expect(found(page).first()).toContainText("Center Third");
  await search(page, "two thirds");
  await expect(found(page)).toHaveText([/First Two Thirds/, /Last Two Thirds/]);
  await search(page, "quarter");
  await expect(found(page)).toHaveText([
    /Top Left Quarter/,
    /Top Right Quarter/,
    /Bottom Left Quarter/,
    /Bottom Right Quarter/,
  ]);
});

test("window commands are found by their Korean names", async ({ page }) => {
  await search(page, "왼쪽 절반");
  await expect(found(page)).toHaveText([/Left Half/]);
  await search(page, "최대화");
  await expect(found(page)).toHaveText([/Maximize Window/]);
  // Initial consonants: ㅁㄴㅌ → 모니터 (the Displays settings pane too).
  await search(page, "ㅁㄴㅌ");
  await expect(
    found(page).filter({ hasText: "Move to Next Display" }),
  ).toHaveCount(1);
  await expect(page.getByRole("option", { name: /Left Half/ })).toHaveCount(0);
});

test("running a window command arranges it and closes the panel", async ({
  page,
}) => {
  await search(page, "maximize");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).windowsArranged)
    .toEqual(["window:maximize"]);
  const after = await snapshot(page);
  expect(after.hidden).toBe(1);
  expect(after.ran).toEqual(["window:maximize"]);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a window that can't be arranged keeps the panel open with why", async ({
  page,
}) => {
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextWindowCommand("beforeHide"),
  );
  await search(page, "left half");
  await page.keyboard.press("Enter");
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("Couldn't run “Left Half”.");
  await expect(alert).toContainText("A full-screen window can't be arranged.");
  const after = await snapshot(page);
  expect(after.hidden).toBe(0);
  expect(after.windowsArranged).toEqual([]);
});

test("a failure after the panel closed shows in the panel that came back", async ({
  page,
}) => {
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextWindowCommand("afterHide"),
  );
  await search(page, "center");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText(
    "The window couldn't be moved.",
  );
  const after = await snapshot(page);
  expect(after.reshown).toBe(1);
  expect(after.windowsArranged).toEqual([]);
});

test("a failure after the user moved on is told at the next opening", async ({
  page,
}) => {
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextWindowCommand("focusLost"),
  );
  await search(page, "right half");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  await expect(page.getByRole("alert")).toHaveCount(0);

  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("alert")).toContainText(
    "The last window command didn't work: The window couldn't be moved.",
  );
  // Told once.
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("without Accessibility a window command hands over to the notice", async ({
  page,
}) => {
  await page.evaluate(() =>
    window.__ratelpawFake?.setAccessibilityGranted(false),
  );
  await search(page, "top half");
  await page.keyboard.press("Enter");
  // The core hid the panel and opened the Accessibility notice; the panel
  // adds nothing of its own.
  await expect
    .poll(async () => (await snapshot(page)).permissionNotices)
    .toBe(1);
  await page.waitForTimeout(200);
  const after = await snapshot(page);
  expect(after.hidden).toBe(1);
  expect(after.windowsArranged).toEqual([]);
  expect(after.permissionRequests).toBe(0);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a window shortcut that failed opens the panel with the reason", async ({
  page,
}) => {
  await page.locator(INPUT).fill("quit");
  await page.evaluate(() =>
    window.__ratelpawFake?.failWindowShortcut(
      "window_command_failed",
      "There is no window to arrange.",
    ),
  );
  // A fresh panel, with the failure in its footer.
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't arrange the window. There is no window to arrange.",
  );
});

test("a window shortcut without Accessibility opens the notice, not the panel", async ({
  page,
}) => {
  await page.locator(INPUT).fill("quit");
  await page.evaluate(() =>
    window.__ratelpawFake?.failWindowShortcut(
      "accessibility_required",
      "RatelPaw needs the Accessibility permission to move windows.",
    ),
  );
  await expect
    .poll(async () => (await snapshot(page)).permissionNotices)
    .toBe(1);
  // The panel was not opened for it.
  await expect(page.locator(INPUT)).toHaveValue("quit");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("typing clears a window failure", async ({ page }) => {
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextWindowCommand("beforeHide"),
  );
  await search(page, "maximize");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  await page.keyboard.type("x");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("in clipboard history a window shortcut without Accessibility hands over to the notice", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("clipboard"));
  await expect(found(page).first()).toBeVisible();
  await page.evaluate(() =>
    window.__ratelpawFake?.emitWindowCommandFailed(
      "accessibility_required",
      "RatelPaw needs the Accessibility permission to move windows.",
    ),
  );
  await expect
    .poll(async () => (await snapshot(page)).permissionNotices)
    .toBe(1);
  expect((await snapshot(page)).hidden).toBe(1);
  await expect(page.getByRole("alert")).toHaveCount(0);
});
