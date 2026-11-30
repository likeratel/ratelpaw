import { expect, test, type Page } from "@playwright/test";
import { openPanel, snapshot } from "./helpers";

const INPUT = "input[role=combobox]";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

async function search(page: Page, query: string): Promise<void> {
  await page.locator(INPUT).fill(query);
  await expect(page.getByRole("option").first()).toBeVisible();
}

test("window commands are found by typing, not listed empty", async ({
  page,
}) => {
  await expect(page.getByRole("option")).toHaveCount(4);
  await expect(page.getByRole("option")).not.toContainText([/Left Half/]);

  await search(page, "left half");
  await expect(page.getByRole("option")).toHaveText([/Left Half/]);
  await expect(page.getByRole("option")).toContainText("Window management");

  await search(page, "window");
  await expect(page.getByRole("option")).toHaveCount(7);
});

test("window commands are found by their Korean names", async ({ page }) => {
  await search(page, "왼쪽 절반");
  await expect(page.getByRole("option")).toHaveText([/Left Half/]);
  await search(page, "최대화");
  await expect(page.getByRole("option")).toHaveText([/Maximize Window/]);
  // Initial consonants: ㅁㄴㅌ → 모니터.
  await search(page, "ㅁㄴㅌ");
  await expect(page.getByRole("option")).toHaveText([/Move to Next Display/]);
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
    window.__ratelrunFake?.failNextWindowCommand("beforeHide"),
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
    window.__ratelrunFake?.failNextWindowCommand("afterHide"),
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
    window.__ratelrunFake?.failNextWindowCommand("focusLost"),
  );
  await search(page, "right half");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  await expect(page.getByRole("alert")).toHaveCount(0);

  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown());
  await expect(page.getByRole("alert")).toContainText(
    "The last window command didn't work: The window couldn't be moved.",
  );
  // Told once.
  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown());
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("without Accessibility it says so and offers the settings", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setPasteAllowed(false));
  await search(page, "top half");
  await page.keyboard.press("Enter");
  const alert = page.getByRole("alert");
  await expect(alert).toContainText(
    "To move windows, allow ratelrun under System Settings › Privacy & Security › Accessibility.",
  );
  let after = await snapshot(page);
  expect(after.hidden).toBe(0);
  expect(after.windowsArranged).toEqual([]);
  expect(after.permissionRequests).toBe(0);

  await alert
    .getByRole("button", { name: "Open Accessibility Settings" })
    .click();
  await expect
    .poll(async () => (await snapshot(page)).permissionRequests)
    .toBe(1);
  after = await snapshot(page);
  expect(after.windowsArranged).toEqual([]);
});

test("a window shortcut that failed opens the panel with the reason", async ({
  page,
}) => {
  await page.locator(INPUT).fill("quit");
  await page.evaluate(() =>
    window.__ratelrunFake?.failWindowShortcut(
      "window_command_failed",
      "There is no window to arrange.",
    ),
  );
  // A fresh panel, with the failure in its footer.
  await expect(page.locator(INPUT)).toHaveValue("");
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't arrange the window. There is no window to arrange.",
  );

  await page.evaluate(() =>
    window.__ratelrunFake?.failWindowShortcut(
      "accessibility_required",
      "ratelrun needs the Accessibility permission to move windows.",
    ),
  );
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("To move windows, allow ratelrun");
  await alert
    .getByRole("button", { name: "Open Accessibility Settings" })
    .click();
  await expect
    .poll(async () => (await snapshot(page)).permissionRequests)
    .toBe(1);
});

test("typing clears a window failure", async ({ page }) => {
  await page.evaluate(() => window.__ratelrunFake?.setPasteAllowed(false));
  await search(page, "maximize");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  await page.keyboard.type("x");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("in clipboard history a window shortcut without Accessibility offers the settings", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown("clipboard"));
  await expect(page.getByRole("option").first()).toBeVisible();
  await page.evaluate(() =>
    window.__ratelrunFake?.emitWindowCommandFailed(
      "accessibility_required",
      "ratelrun needs the Accessibility permission to move windows.",
    ),
  );
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("To move windows, allow ratelrun");
  await alert
    .getByRole("button", { name: "Open Accessibility Settings" })
    .click();
  await expect
    .poll(async () => (await snapshot(page)).permissionRequests)
    .toBe(1);
});
