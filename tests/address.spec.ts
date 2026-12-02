import { expect, test } from "@playwright/test";
import { found, openPanel, snapshot } from "./helpers";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

test("an address comes first and Enter opens it", async ({ page }) => {
  await page.keyboard.type("bbstudio.cc");
  const first = found(page).first();
  await expect(first).toContainText("Open bbstudio.cc");
  await expect(first).toContainText("https://bbstudio.cc");
  await expect(first).toHaveAttribute("data-kind", "url");
  await expect(page.locator(".panel-section").first()).toHaveText("Website");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).addressesOpened)
    .toEqual(["https://bbstudio.cc/"]);
  const after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.hidden).toBe(1);
});

test("a file name offers no address", async ({ page }) => {
  await page.keyboard.type("file.txt");
  await expect(page.getByRole("option").first()).toBeVisible();
  await expect(page.locator('[role="option"][data-kind="url"]')).toHaveCount(0);
});
