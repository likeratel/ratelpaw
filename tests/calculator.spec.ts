import { expect, test } from "@playwright/test";
import { found, openPanel, snapshot } from "./helpers";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

test("arithmetic shows its result first and Enter copies it", async ({
  page,
}) => {
  await page.keyboard.type("770000-173430-75000");
  const first = found(page).first();
  await expect(first).toContainText("521,570");
  await expect(first).toContainText("770000-173430-75000");
  await expect(first).toHaveAttribute("data-kind", "calculator");
  await expect(page.locator(".panel-section").first()).toHaveText("Calculator");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).textsCopied)
    .toEqual(["521570"]);
  const after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.hidden).toBe(1);
});

test("a lone number offers no calculation", async ({ page }) => {
  await page.keyboard.type("770000");
  await expect(page.getByRole("option").first()).toBeVisible();
  await expect(
    page.locator('[role="option"][data-kind="calculator"]'),
  ).toHaveCount(0);
});
