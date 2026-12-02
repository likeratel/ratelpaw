import { expect, test, type Page } from "@playwright/test";
import { snapshot } from "./helpers";

/** The Accessibility notice as the core opens it, before access is granted. */
async function openNotice(page: Page): Promise<void> {
  await page.goto("/?view=permission&fake-accessibility-denied");
  await expect(
    page.getByRole("heading", { name: "Allow ratelpaw to move windows" }),
  ).toBeVisible();
}

test("says why and how to allow ratelpaw to move windows", async ({ page }) => {
  await openNotice(page);
  await expect(
    page.getByText(/Privacy & Security › Accessibility/),
  ).toBeVisible();
  await expect(
    page.getByText(
      "If ratelpaw is already on the list but still can't, remove it with − and add the ratelpaw app again with + (needed after installing a new build).",
    ),
  ).toBeVisible();
  const open = page.getByRole("button", { name: "Open System Settings" });
  await expect(open).toBeFocused();
  await open.click();
  await expect
    .poll(async () => (await snapshot(page)).permissionRequests)
    .toBe(1);
  // The notice stays open while the user is in System Settings.
  await expect(page.getByRole("button", { name: "Close" })).toBeVisible();
  expect((await snapshot(page)).permissionWindowCloses).toBe(0);
});

test("Close closes the notice", async ({ page }) => {
  await openNotice(page);
  await page.getByRole("button", { name: "Close" }).click();
  await expect
    .poll(async () => (await snapshot(page)).permissionWindowCloses)
    .toBe(1);
});

test("checks every second, then says Allowed and closes once granted", async ({
  page,
}) => {
  await openNotice(page);
  // Asked at once and then about every second while not granted.
  await expect
    .poll(async () => (await snapshot(page)).accessibilityChecks, {
      timeout: 4000,
    })
    .toBeGreaterThanOrEqual(3);
  await expect(page.getByRole("status")).toHaveCount(0);

  await page.evaluate(() =>
    window.__ratelpawFake?.setAccessibilityGranted(true),
  );
  await expect(page.getByRole("status")).toHaveText(
    "Allowed. You can move windows now.",
  );
  await expect(
    page.getByRole("button", { name: "Open System Settings" }),
  ).toHaveCount(0);
  const checks = (await snapshot(page)).accessibilityChecks;
  // Closes itself after a moment.
  expect((await snapshot(page)).permissionWindowCloses).toBe(0);
  await expect
    .poll(async () => (await snapshot(page)).permissionWindowCloses, {
      timeout: 4000,
    })
    .toBe(1);
  // No more checks once granted.
  expect((await snapshot(page)).accessibilityChecks).toBe(checks);
});

test("follows the app's language", async ({ page }) => {
  await openNotice(page);
  await page.evaluate(() => window.__ratelpawFake?.setLanguage("ko"));
  await expect(
    page.getByRole("heading", {
      name: "ratelpaw가 창을 옮기도록 허용해 주세요",
    }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "시스템 설정 열기" }),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "닫기" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "ko");
});

test("follows the system's light or dark appearance", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await openNotice(page);
  const background = () =>
    page.evaluate(() => getComputedStyle(document.documentElement).background);
  const light = await background();
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(background).not.toBe(light);
});
