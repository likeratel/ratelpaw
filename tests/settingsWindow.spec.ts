import { expect, test, type Page } from "@playwright/test";
import { isMac, snapshot } from "./helpers";

async function openSettings(page: Page, query = ""): Promise<void> {
  await page.goto(`/?view=settings${query}`);
  await expect(
    page.getByRole("heading", { name: "ratelpaw settings" }),
  ).toBeVisible();
}

async function save(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
}

test("lists the sections in order, with links to each", async ({ page }) => {
  await openSettings(page);
  await expect(page.getByRole("heading", { level: 2 })).toHaveText([
    "General",
    "Shortcuts",
    "Clipboard history",
    "Script commands",
    "Quicklinks",
    "Web search",
    "About",
  ]);
  const nav = page.getByRole("navigation", { name: "Sections" });
  await expect(nav.getByRole("link")).toHaveCount(7);
  await expect(page.getByText("Version 0.1.0")).toBeVisible();
  await expect(page.getByText(/MIT License/)).toBeVisible();
});

test("every shortcut can be reset to its default", async ({ page }) => {
  await openSettings(page);
  const label = "Window: center";
  const field = page.getByLabel(label, { exact: true });
  const reset = page.getByRole("button", { name: /^Reset Window: center to / });
  const initial = await field.getAttribute("data-accelerator");
  await expect(reset).toBeDisabled();
  await page
    .getByRole("button", { name: `Disable ${label}`, exact: true })
    .click();
  await expect(field).toHaveAttribute("data-accelerator", "");
  await expect(reset).toBeEnabled();
  await reset.click();
  await expect(field).toHaveAttribute("data-accelerator", initial ?? "");
  await expect(page.getByLabel(/^Reset /)).toHaveCount(19);
});

test("retention must be a whole number in range before saving", async ({
  page,
}) => {
  await openSettings(page);
  const days = page.getByLabel("Keep items for (days)");
  await days.fill("0");
  await expect(days).toHaveAttribute("aria-invalid", "true");
  await expect(
    page.getByText("Enter a whole number from 1 to 365."),
  ).toBeVisible();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(
    page.getByText("Fix the fields marked above before saving."),
  ).toBeVisible();
  expect((await snapshot(page)).settings.clipboard.maxDays).toBe(30);

  await days.fill("7");
  await page.getByLabel("Keep at most (items)").fill("1200");
  await save(page);
  expect((await snapshot(page)).settings.clipboard).toMatchObject({
    maxDays: 7,
    maxItems: 1200,
  });
});

test("excluded apps can be added, chosen, removed and reset", async ({
  page,
}) => {
  await openSettings(page);
  const mac = await isMac(page);
  const list = page.getByRole("list", { name: /^Excluded apps \(\d+\)$/ });
  const input = page.getByLabel(mac ? "Bundle ID" : "Program file name");
  const typed = mac ? "com.example.Notes" : "Notes.exe";
  const chosen = mac ? "com.example.Vault" : "Vault.exe";

  await input.fill(` ${typed} `);
  await input.press("Enter");
  await expect(input).toHaveValue("");
  await expect(list.getByText(typed, { exact: true })).toBeVisible();

  // The same app in another case is already there.
  await input.fill(typed.toUpperCase());
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText(
    "is already in the list.",
  );
  // Left in the field, it would keep Save waiting.
  await input.fill("");

  await page.getByRole("button", { name: "Choose app…" }).click();
  await expect(list.getByText(chosen, { exact: true })).toBeVisible();

  // Cancelling the dialog adds nothing.
  await page.evaluate(() => window.__ratelpawFake?.setNextChoice(null));
  const count = await list.getByRole("listitem").count();
  await page.getByRole("button", { name: "Choose app…" }).click();
  await expect(list.getByRole("listitem")).toHaveCount(count);

  await page.getByRole("button", { name: `Remove ${typed}` }).click();
  await save(page);
  const saved = (await snapshot(page)).settings.clipboard.excludedApps;
  expect(saved).toContain(chosen);
  expect(saved).not.toContain(typed);

  await page.getByRole("button", { name: "Reset to defaults" }).click();
  await expect(list.getByText(chosen, { exact: true })).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Reset to defaults" }),
  ).toBeDisabled();
});

test("Save waits for an app or quicklink typed but not added", async ({
  page,
}) => {
  await openSettings(page);
  const mac = await isMac(page);
  const pending =
    "An excluded app or quicklink you typed hasn't been added yet. Before saving, add it or clear the fields; while editing a quicklink, finish or cancel the edit.";
  await page.getByLabel("Open ratelpaw at login").check();

  const app = page.getByLabel(mac ? "Bundle ID" : "Program file name");
  await app.fill("com.example.Typed");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText(pending)).toBeVisible();
  expect((await snapshot(page)).settings.launchAtLogin).toBe(false);
  await app.fill("");

  await page.getByLabel("Name", { exact: true }).fill("Docs");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText(pending)).toBeVisible();
  await page.getByLabel("Name", { exact: true }).fill("");

  // A link opened for editing counts too, until it is updated or cancelled.
  await page.getByRole("button", { name: "Edit Google Search" }).click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText(pending)).toBeVisible();
  expect((await snapshot(page)).settings.launchAtLogin).toBe(false);
  await page.getByRole("button", { name: "Cancel", exact: true }).click();

  await save(page);
  expect((await snapshot(page)).settings.launchAtLogin).toBe(true);
});

test("a failed app dialog says so", async ({ page }) => {
  await openSettings(page);
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextChoice(
      "invalid_argument",
      "That isn't an app with a bundle identifier.",
    ),
  );
  await page.getByRole("button", { name: "Choose app…" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't use that app. That isn't an app with a bundle identifier.",
  );
  // A dialog that could not be shown picked nothing, so it doesn't blame an app.
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextChoice(
      "open_failed",
      "The file dialog could not be shown.",
    ),
  );
  await page.getByRole("button", { name: "Choose app…" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't choose an app. The file dialog could not be shown.",
  );
});

test("clearing clipboard history asks first, in the window", async ({
  page,
}) => {
  await openSettings(page);
  const clear = page.getByRole("button", { name: "Clear clipboard history…" });
  await clear.click();
  const cancel = page.getByRole("button", { name: "Cancel" });
  await expect(cancel).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(cancel).toHaveCount(0);
  await expect(clear).toBeFocused();
  expect((await snapshot(page)).clipboardCleared).toBe(0);

  await clear.click();
  await page.getByRole("button", { name: "Delete all" }).click();
  await expect(page.getByText("Clipboard history was cleared.")).toBeVisible();
  await expect(clear).toBeFocused();
  expect((await snapshot(page)).clipboardCleared).toBe(1);

  await page.evaluate(() =>
    window.__ratelpawFake?.failNextClear(
      "clipboard_failed",
      "Clipboard history could not be read or changed.",
    ),
  );
  await clear.click();
  await page.getByRole("button", { name: "Delete all" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't clear clipboard history. Clipboard history could not be read or changed.",
  );
});

test("the script folder is chosen, shown and reset", async ({ page }) => {
  await openSettings(page);
  const mac = await isMac(page);
  const reveal = page.getByRole("button", {
    name: mac ? "Show in Finder" : "Show in Explorer",
  });
  const useDefault = page.getByRole("button", { name: "Use default folder" });
  await expect(page.getByText("Default folder", { exact: true })).toBeVisible();
  await expect(useDefault).toBeDisabled();

  await reveal.click();
  await expect
    .poll(async () => (await snapshot(page)).scriptFolderOpens)
    .toBe(1);

  await page.getByRole("button", { name: "Choose folder…" }).click();
  await expect(page.getByText("/Users/me/Scripts")).toBeVisible();
  await expect(page.getByText("Takes effect when you save.")).toBeVisible();
  await expect(reveal).toBeDisabled();
  await save(page);
  expect((await snapshot(page)).settings.scripts.folder).toBe(
    "/Users/me/Scripts",
  );
  await expect(page.getByText("Chosen folder", { exact: true })).toBeVisible();
  await expect(reveal).toBeEnabled();

  await useDefault.click();
  await expect(page.getByText(/dev\.harry\.ratelpaw\/scripts$/)).toBeVisible();
  await save(page);
  expect((await snapshot(page)).settings.scripts.folder).toBeNull();
});

test("says how many script files were left out past those named", async ({
  page,
}) => {
  await openSettings(
    page,
    "&fake-scripts-left-out&fake-scripts-left-out-total=9",
  );
  await expect(
    page.getByText(
      "9 files were left out: x.sh (chmod go-w needed), elsewhere.sh (links outside the folder), and 7 more.",
    ),
  ).toBeVisible();
});

test("left-out file names cannot hide what they are", async ({ page }) => {
  await openSettings(page, "&fake-scripts-left-out=tricky");
  await expect(
    page.getByText(
      "2 files were left out: invoice\\u{202e}hs.txt (chmod go-w needed), two\\u{000a}lines.sh (links outside the folder).",
    ),
  ).toBeVisible();
});

test("quicklinks can be edited and reordered", async ({ page }) => {
  await openSettings(page);
  const rows = page
    .getByRole("list", { name: "Your quicklinks" })
    .getByRole("listitem");
  await expect(rows).toHaveCount(3);

  await page.getByRole("button", { name: "Edit 네이버 사전" }).click();
  await expect(
    page.getByRole("heading", { name: "Editing “네이버 사전”" }),
  ).toBeVisible();
  const name = page.getByLabel("Name", { exact: true });
  await expect(name).toBeFocused();
  await expect(name).toHaveValue("네이버 사전");
  await name.fill("Naver Dictionary");
  // Its own keyword may stay; another link's may not.
  const keyword = page.getByLabel("Keyword (optional)");
  await keyword.fill("G");
  await page.getByRole("button", { name: "Update quicklink" }).click();
  await expect(page.getByRole("alert")).toContainText("two quicklinks can't");
  await keyword.fill("nd");
  await keyword.press("Enter");
  await expect(rows.nth(1)).toContainText("Naver Dictionary");
  await expect(
    page.getByRole("heading", { name: "New quicklink" }),
  ).toBeVisible();

  const down = page.getByRole("button", { name: "Move Google Search down" });
  await down.click();
  await expect(rows.nth(1)).toContainText("Google Search");
  await expect(down).toBeFocused();
  await down.click();
  await expect(rows.nth(2)).toContainText("Google Search");
  // At the end, the focus moves to the button that still works.
  await expect(
    page.getByRole("button", { name: "Move Google Search up" }),
  ).toBeFocused();

  await save(page);
  const saved = (await snapshot(page)).settings.quicklinks;
  expect(saved.map((link) => link.name)).toEqual([
    "Naver Dictionary",
    "GitHub Notifications",
    "Google Search",
  ]);
  expect(saved[0]).toMatchObject({ id: "naver-dict", keyword: "nd" });
});

test("Esc cancels editing a quicklink", async ({ page }) => {
  await openSettings(page);
  await page.getByRole("button", { name: "Edit Google Search" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Changed");
  await page.keyboard.press("Escape");
  await expect(
    page.getByRole("heading", { name: "New quicklink" }),
  ).toBeVisible();
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("");
  await expect(page.getByText("Unsaved changes")).toHaveCount(0);
});

for (const width of [420, 600]) {
  test(`nothing overflows sideways at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 700 });
    await openSettings(
      page,
      "&fake-unavailable=togglePanel&fake-window-manager=Rectangle&fake-scripts-left-out",
    );
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });
}

for (const width of [1280, 500]) {
  test(`a sidebar link marks its own section at ${width} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 700 });
    await openSettings(page);
    const nav = page.getByRole("navigation", { name: "Sections" });
    const ids = [
      "general",
      "shortcuts",
      "clipboard",
      "scripts",
      "quicklinks",
      "web-search",
      "about",
      "general",
    ];
    for (const id of ids) {
      await nav.locator(`a[href="#${id}"]`).click();
      // After the jump has been seen by the scroll tracking.
      await page.waitForTimeout(300);
      await expect(nav.locator('a[aria-current="location"]')).toHaveAttribute(
        "href",
        `#${id}`,
      );
    }
  });
}

test("scrolling moves the current section in the sidebar", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await openSettings(page);
  const nav = page.getByRole("navigation", { name: "Sections" });
  await page
    .locator("#quicklinks")
    .evaluate((section) =>
      window.scrollTo(0, section.getBoundingClientRect().top + window.scrollY),
    );
  await expect(nav.locator('a[aria-current="location"]')).toHaveAttribute(
    "href",
    "#quicklinks",
  );
});

/** The section the sidebar should mark: the first reaching the top band. */
async function sectionAtTop(page: Page): Promise<string> {
  return page.evaluate(() => {
    const band = window.innerHeight * 0.35;
    const sections = [...document.querySelectorAll("section[id]")];
    const top = sections.find((section) => {
      const rect = section.getBoundingClientRect();
      return rect.top < band && rect.bottom > 1;
    });
    return `#${top?.id ?? ""}`;
  });
}

test("after a link, a resize that moves its section follows the page", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await openSettings(page);
  const nav = page.getByRole("navigation", { name: "Sections" });
  const current = nav.locator('a[aria-current="location"]');
  await nav.getByRole("link", { name: "Script commands" }).click();
  await page.waitForTimeout(300);
  await expect(current).toHaveAttribute("href", "#scripts");
  await page.setViewportSize({ width: 500, height: 700 });
  await page.waitForTimeout(300);
  const expected = await sectionAtTop(page);
  expect(expected).not.toBe("#");
  await expect(current).toHaveAttribute("href", expected);
});

test("after a link, scrolling releases its section", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await openSettings(page);
  const nav = page.getByRole("navigation", { name: "Sections" });
  const current = nav.locator('a[aria-current="location"]');
  await nav.getByRole("link", { name: "Shortcuts" }).click();
  await page.waitForTimeout(300);
  await expect(current).toHaveAttribute("href", "#shortcuts");
  await page.mouse.move(800, 400);
  await page.mouse.wheel(0, 1200);
  await page.waitForTimeout(300);
  const expected = await sectionAtTop(page);
  expect(expected).not.toBe("#shortcuts");
  await expect(current).toHaveAttribute("href", expected);
});
