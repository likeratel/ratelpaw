import { expect, test } from "@playwright/test";
import { found, isMac, openPanel, snapshot } from "./helpers";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

test("tr and a text offer one translation row first", async ({ page }) => {
  await page.keyboard.type("tr good morning");
  const first = found(page).first();
  await expect(first).toContainText("Translate: good morning");
  await expect(first).toContainText(
    "Google Translate · Detect language → Korean",
  );
  await expect(first).toHaveAttribute("data-kind", "translate");
  await expect(page.locator(".panel-section").first()).toHaveText("Translate");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).translations)
    .toEqual([
      "https://translate.google.com/?sl=auto&tl=ko&text=good%20morning&op=translate",
    ]);
  const after = await snapshot(page);
  expect(after.webSearches).toEqual([]);
  expect(after.hidden).toBe(1);
});

test("Korean text goes into English on the site chosen in Settings", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setTranslator("papago"));
  await page.keyboard.type("번역 안녕하세요");
  const row = page.getByRole("option", { name: /Translate: 안녕하세요/ });
  await expect(row).toContainText("Papago · Korean → English");
  await row.click();
  await expect
    .poll(async () => (await snapshot(page)).translations)
    .toEqual([
      "https://papago.naver.com/?sk=auto&tk=en&st=%EC%95%88%EB%85%95%ED%95%98%EC%84%B8%EC%9A%94",
    ]);
});

test("DeepL keeps a slash and a hash inside the text", async ({ page }) => {
  await page.evaluate(() => window.__ratelpawFake?.setTranslator("deepl"));
  await page.keyboard.type("tr a/b #c");
  await expect(found(page).first()).toContainText("DeepL · English → Korean");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).translations)
    .toEqual(["https://www.deepl.com/translator#en/ko/a%2Fb%20%23c"]);
});

test("the keyword alone offers no translation", async ({ page }) => {
  await page.keyboard.type("tr");
  await expect(page.getByRole("option").first()).toBeVisible();
  await expect(
    page.locator('[role="option"][data-kind="translate"]'),
  ).toHaveCount(0);
});

test("the translation row follows the app language", async ({ page }) => {
  await page.evaluate(() => window.__ratelpawFake?.setLanguage("ko"));
  await page.keyboard.type("tr hello");
  await expect(found(page).first()).toContainText("번역: hello");
  await expect(found(page).first()).toContainText(
    "Google 번역 · 언어 감지 → 한국어",
  );
});

test("settings panes appear under their heading, below apps, and open", async ({
  page,
}) => {
  await page.keyboard.type("bluetooth");
  const row = page.locator('[role="option"][data-kind="setting"]').first();
  await expect(row).toContainText("Bluetooth");
  const mac = await isMac(page);
  await expect(page.locator(".panel-section")).toContainText([
    mac ? "System Settings" : "Settings",
  ]);
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).settingsPanesOpened)
    .toHaveLength(1);
  const after = await snapshot(page);
  expect(after.ran).toEqual(["setting:bluetooth"]);
  expect(after.settingsPanesOpened[0]).toMatch(
    /^(x-apple\.systempreferences:com\.apple\.BluetoothSettings|ms-settings:bluetooth)$/,
  );
  expect(after.webSearches).toEqual([]);
});

test("apps lead settings panes; panes are found in Korean too", async ({
  page,
}) => {
  await page.keyboard.type("s");
  const kinds = await found(page).evaluateAll((rows) =>
    rows.map((row) => row.getAttribute("data-kind")),
  );
  expect(kinds[0]).toBe("app");
  expect(kinds).toContain("setting");
  expect(kinds.indexOf("setting")).toBeGreaterThan(kinds.lastIndexOf("app"));
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("해상도");
  const pane = page.locator('[role="option"][data-kind="setting"]');
  await expect(pane).toHaveCount(1);
  await expect(pane).toContainText("Displays");
});

test("the translation site is chosen in Settings", async ({ page }) => {
  await page.goto("/?view=settings#web-search");
  const site = page.getByLabel("Translation site");
  await expect(site).toHaveValue("google");
  await site.selectOption({ label: "DeepL" });
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  expect((await snapshot(page)).settings.translator).toBe("deepl");
});
