import { expect, test } from "@playwright/test";
import { found, openPanel, snapshot } from "./helpers";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

test("a bookmark shows under Bookmarks and Enter opens it in its browser", async ({
  page,
}) => {
  await page.keyboard.type("pull");
  const first = found(page).first();
  await expect(first).toContainText("Pull requests");
  await expect(first).toContainText(
    "Bookmarks bar/Work · https://github.com/pulls",
  );
  await expect(first).toHaveAttribute("data-kind", "bookmark");
  await expect(page.locator('.panel-section[data-kind="bookmark"]')).toHaveText(
    "Bookmarks",
  );
  await expect(first.locator("img")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).bookmarksOpened)
    .toEqual([
      { browser: "com.google.Chrome", url: "https://github.com/pulls" },
    ]);
  const after = await snapshot(page);
  expect(after.hidden).toBe(1);
  expect(after.webSearches).toEqual([]);
});

test("a bookmark is found by its URL", async ({ page }) => {
  await page.keyboard.type("notes.example");
  await expect(
    page.locator('[role="option"][data-kind="bookmark"]'),
  ).toContainText("Standup notes");
});
