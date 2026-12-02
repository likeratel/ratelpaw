import { expect, test, type Page } from "@playwright/test";
import { found, openPanel, snapshot } from "./helpers";

const INPUT = "input[role=combobox]";

async function search(page: Page, query: string): Promise<void> {
  await page.locator(INPUT).fill(query);
  await expect(found(page).first()).toBeVisible();
}

test.describe("in the panel", () => {
  test.beforeEach(async ({ page }) => {
    await openPanel(page);
  });

  test("Tab types a quicklink's query and Enter opens it", async ({ page }) => {
    await search(page, "google search");
    const row = page.getByRole("option", { name: /Google Search/ });
    await expect(row).toContainText("Quicklink");
    await page.keyboard.press("Tab");
    const input = page.getByRole("combobox", {
      name: "Argument for Google Search",
    });
    await expect(input).toHaveAttribute("placeholder", "Query");
    await page.keyboard.type("rust & 한글");
    await page.keyboard.press("Enter");
    await expect
      .poll(async () => (await snapshot(page)).opened)
      .toEqual([
        "https://www.google.com/search?q=rust%20%26%20%ED%95%9C%EA%B8%80",
      ]);
    expect((await snapshot(page)).hidden).toBe(1);
  });

  test("Enter on a quicklink that needs a query asks for it first", async ({
    page,
  }) => {
    await search(page, "google search");
    await page.keyboard.press("Enter");
    const input = page.getByRole("combobox", {
      name: "Argument for Google Search",
    });
    await expect(input).toBeFocused();
    expect((await snapshot(page)).opened).toEqual([]);
    // An empty query is not opened.
    await page.keyboard.press("Enter");
    await expect(page.getByRole("alert")).toHaveText(
      "Type something to open “Google Search”.",
    );
    expect((await snapshot(page)).opened).toEqual([]);
  });

  test("a keyword and a query open the link directly", async ({ page }) => {
    await search(page, "g Rust Lang");
    const first = found(page).first();
    await expect(first).toContainText("Google Search");
    await expect(first).toContainText("Rust Lang");
    await page.keyboard.press("Enter");
    await expect
      .poll(async () => (await snapshot(page)).opened)
      .toEqual(["https://www.google.com/search?q=Rust%20Lang"]);
  });

  test("Tab on a keyword query starts from what was typed", async ({
    page,
  }) => {
    await search(page, "nd 사과");
    await page.keyboard.press("Tab");
    const input = page.getByRole("combobox", {
      name: "Argument for 네이버 사전",
    });
    await expect(input).toHaveValue("사과");
    await page.keyboard.type("나무");
    await page.keyboard.press("Enter");
    await expect
      .poll(async () => (await snapshot(page)).opened)
      .toEqual([
        "https://dict.naver.com/search.dict?query=%EC%82%AC%EA%B3%BC%EB%82%98%EB%AC%B4",
      ]);
  });

  test("a quicklink without a query opens as it is", async ({ page }) => {
    await search(page, "github");
    await expect(page.getByText("⇥")).toHaveCount(0);
    await page.keyboard.press("Enter");
    await expect
      .poll(async () => (await snapshot(page)).opened)
      .toEqual(["https://github.com/notifications"]);
  });
});

test.describe("in the settings", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/?view=settings#quicklinks");
    await expect(
      page.getByRole("heading", { name: "Quicklinks" }),
    ).toBeVisible();
  });

  test("shows the script folder", async ({ page }) => {
    await page.getByRole("link", { name: "Script commands" }).click();
    await expect(page.getByLabel("Folder")).toContainText(
      "dev.harry.ratelpaw/scripts",
    );
  });

  test("refuses a link with another scheme", async ({ page }) => {
    await page.getByLabel("Name", { exact: true }).fill("Run");
    await page.getByLabel("URL").fill("javascript:alert(1)");
    await page.getByRole("button", { name: "Add quicklink" }).click();
    await expect(page.getByRole("alert")).toHaveText(
      "Only http://, https:// and mailto: links are allowed.",
    );
    await page.getByLabel("URL").fill("file:///etc/passwd");
    await page.getByLabel("URL").press("Enter");
    await expect(page.getByRole("alert")).toHaveText(
      "Only http://, https:// and mailto: links are allowed.",
    );
    await expect(
      page.getByRole("list", { name: "Your quicklinks" }),
    ).not.toContainText("Run");
    // Enter in the field did not save the form either.
    await expect(page.getByText("Settings saved.")).toHaveCount(0);
  });

  test("adds and removes a quicklink and saves it", async ({ page }) => {
    await page.getByLabel("Name", { exact: true }).fill("Wikipedia");
    await page
      .getByLabel("URL")
      .fill("https://en.wikipedia.org/wiki/Special:Search?search={query}");
    await page.getByLabel("Keyword (optional)").fill("w");
    await page.getByRole("button", { name: "Add quicklink" }).click();
    const list = page.getByRole("list", { name: "Your quicklinks" });
    await expect(list).toContainText("Wikipedia");
    await page
      .getByRole("button", { name: "Remove GitHub Notifications" })
      .click();
    await expect(list).not.toContainText("GitHub Notifications");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Settings saved.")).toBeVisible();
    const saved = (await snapshot(page)).settings.quicklinks;
    expect(saved.map((link) => link.name)).toEqual([
      "Google Search",
      "네이버 사전",
      "Wikipedia",
    ]);
    expect(saved[2]).toMatchObject({ keyword: "w" });
  });
});

test("says how many stored quicklinks could not be loaded", async ({
  page,
}) => {
  await page.goto("/?view=settings&fake-dropped-quicklinks=2#quicklinks");
  const notice = page.getByRole("alert");
  await expect(notice).toHaveText(
    "2 quicklinks could not be loaded and were left out. They stay in the settings file until you save here; until then, pausing clipboard recording lasts for this session only.",
  );
  // The rest of the settings are the user's: the stored links are listed.
  await expect(
    page.getByRole("list", { name: "Your quicklinks" }),
  ).toContainText("Google");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  await expect(notice).toHaveCount(0);
});

test("names the script files that were left out and why", async ({ page }) => {
  await page.goto("/?view=settings&fake-scripts-left-out#scripts");
  await expect(page.getByRole("alert")).toHaveText(
    "2 files were left out: x.sh (chmod go-w needed), elsewhere.sh (links outside the folder).",
  );
});

test("warns about a script folder inside Downloads", async ({ page }) => {
  await page.goto("/?view=settings&fake-shared-script-folder#scripts");
  await expect(page.getByRole("alert")).toContainText(
    "This folder is inside Downloads",
  );
});

test("refuses a quicklink whose query would choose the host", async ({
  page,
}) => {
  await page.goto("/?view=settings#quicklinks");
  await page.getByLabel("Name", { exact: true }).fill("Host");
  await page.getByLabel("URL").fill("https://{query}.example.com");
  await page.getByRole("button", { name: "Add quicklink" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "{query} can't be part of the link's address (host); put it in the path or after ?.",
  );
});
