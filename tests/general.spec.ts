import { expect, test, type Page } from "@playwright/test";
import { found, isMac, openPanel, snapshot } from "./helpers";

async function openSettings(page: Page, query = ""): Promise<void> {
  await page.goto(`/?view=settings${query}#general`);
  await expect(
    page.getByRole("heading", { name: "RatelPaw settings" }),
  ).toBeVisible();
}

test("the settings window switches language as soon as it is saved", async ({
  page,
}) => {
  await openSettings(page);
  const language = page.getByLabel("Language", { exact: true });
  await expect(language).toHaveValue("en");
  await expect(language.locator("option")).toHaveText([
    "System language",
    "English",
    "한국어",
  ]);
  await language.selectOption("ko");
  // Choosing is not saving: the window stays in the saved language.
  await expect(language).toHaveValue("ko");
  await expect(page.getByText("Unsaved changes")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "RatelPaw settings" }),
  ).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await page.getByRole("button", { name: "Save" }).click();

  await expect(page.getByText("설정을 저장했습니다.")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "RatelPaw 설정" }),
  ).toBeVisible();
  await expect(page.getByRole("heading", { level: 2 }).first()).toHaveText(
    "일반",
  );
  await expect(page.locator("html")).toHaveAttribute("lang", "ko");
  expect((await snapshot(page)).settings.language).toBe("ko");

  // The language names stay in their own language; "System" follows the UI.
  const korean = page.getByLabel("언어", { exact: true });
  await expect(korean.locator("option")).toHaveText([
    "시스템 언어",
    "English",
    "한국어",
  ]);
  await korean.selectOption("en");
  await page.getByRole("button", { name: "저장" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "RatelPaw settings" }),
  ).toBeVisible();
});

test("the panel follows a language saved in the settings window", async ({
  page,
}) => {
  await openPanel(page);
  const input = page.getByRole("combobox");
  await expect(input).toHaveAttribute(
    "placeholder",
    "Search apps and commands…",
  );
  await expect(found(page).first()).toContainText("Open RatelPaw settings");

  await page.evaluate(() => window.__ratelpawFake?.setLanguage("ko"));
  await expect(input).toHaveAttribute("placeholder", "앱, 명령 검색…");
  await expect(page.locator("html")).toHaveAttribute("lang", "ko");
  // The next opening searches in Korean, so built-in titles are Korean.
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(found(page).first()).toContainText("RatelPaw 설정 열기");
});

test("the input source for the panel is chosen from this computer's", async ({
  page,
}) => {
  await openSettings(page);
  const mac = await isMac(page);
  const field = page.getByLabel("Input source when the panel opens");
  await expect(field).toHaveValue("");
  await expect(field.locator("option").first()).toHaveText("Don't change");
  const [name, id] = mac
    ? ["2-Set Korean", "com.apple.inputmethod.Korean.2SetKorean"]
    : ["한국어 (한글)", "hkl:04120412:hangul"];
  await field.selectOption({ label: name });
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  expect((await snapshot(page)).settings.inputSource).toBe(id);

  await field.selectOption({ label: "Don't change" });
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  expect((await snapshot(page)).settings.inputSource).toBeNull();
});

test("an input source that is gone is flagged until another is chosen", async ({
  page,
}) => {
  await openSettings(page, "&fake-input-source=com.example.gone");
  const field = page.getByLabel("Input source when the panel opens");
  await expect(field).toHaveValue("com.example.gone");
  await expect(field.locator("option:checked")).toHaveText(
    "com.example.gone (not available)",
  );
  const warning = page.getByText(
    "The input source you chose isn't available on this computer anymore",
  );
  await expect(warning).toBeVisible();
  await expect(field).toHaveAttribute("aria-invalid", "true");

  await field.selectOption({ label: "Don't change" });
  await expect(warning).toBeHidden();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  expect((await snapshot(page)).settings.inputSource).toBeNull();
});
