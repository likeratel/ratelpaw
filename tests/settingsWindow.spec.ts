import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { isMac, snapshot } from "./helpers";

/** The version About shows: the app's, from package.json. */
const { version } = JSON.parse(
  readFileSync(new URL("../package.json", import.meta.url), "utf8"),
) as { version: string };

const SECTION_TITLES = [
  "General",
  "Shortcuts",
  "Clipboard history",
  "Script commands",
  "Quicklinks",
  "Web search",
  "About",
];

async function openSettings(
  page: Page,
  section = "general",
  query = "",
): Promise<void> {
  await page.goto(`/?view=settings${query}#${section}`);
  await expect(
    page.getByRole("heading", { name: "ratelpaw settings" }),
  ).toBeVisible();
}

/** Follows a sidebar link. */
async function show(page: Page, title: string): Promise<void> {
  await page
    .getByRole("navigation", { name: "Sections" })
    .getByRole("link", { name: title, exact: true })
    .click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText(title);
}

async function save(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
}

test("shows one section at a time, chosen in the sidebar", async ({ page }) => {
  await openSettings(page);
  const nav = page.getByRole("navigation", { name: "Sections" });
  await expect(nav.getByRole("link")).toHaveText(SECTION_TITLES);
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("General");
  await expect(nav.getByRole("link", { name: "General" })).toHaveAttribute(
    "aria-current",
    "page",
  );
  for (const title of [...SECTION_TITLES.slice(1), "General"]) {
    await show(page, title);
    await expect(nav.locator('a[aria-current="page"]')).toHaveText(title);
  }
  await show(page, "About");
  await expect(page.getByText(`Version ${version}`)).toBeVisible();
  await expect(page.getByText(/MIT License/)).toBeVisible();
});

test("a section is opened from the address and starts at its top", async ({
  page,
}) => {
  await page.setViewportSize({ width: 820, height: 480 });
  await openSettings(page, "shortcuts");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Shortcuts");
  const content = page.locator(".settings-content");
  await content.evaluate((element) => element.scrollTo({ top: 400 }));
  await expect
    .poll(() => content.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(0);
  await show(page, "Clipboard history");
  await expect
    .poll(() => content.evaluate((element) => element.scrollTop))
    .toBe(0);
  // The save bar stays in view below the scrolling content.
  await expect(page.getByRole("button", { name: "Save" })).toBeInViewport();
});

test("unsaved changes stay while moving between sections", async ({ page }) => {
  await openSettings(page);
  await page.getByLabel("Open ratelpaw at login").check();
  await show(page, "Clipboard history");
  await page.getByLabel("Keep items for (days)").fill("12");
  await show(page, "General");
  await expect(page.getByLabel("Open ratelpaw at login")).toBeChecked();
  await expect(page.getByText("Unsaved changes")).toBeVisible();
  await save(page);
  expect((await snapshot(page)).settings).toMatchObject({
    launchAtLogin: true,
    clipboard: { maxDays: 12 },
  });
});

test("Save refused for a field elsewhere shows that field's section", async ({
  page,
}) => {
  await openSettings(page, "clipboard");
  await page.getByLabel("Keep items for (days)").fill("0");
  await show(page, "General");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText(
    "Clipboard history",
  );
  await expect(page.getByLabel("Keep items for (days)")).toHaveAttribute(
    "aria-invalid",
    "true",
  );
  await expect(page.getByLabel("Keep items for (days)")).toBeFocused();
  await expect(
    page.getByText("Fix the marked fields before saving."),
  ).toBeVisible();
});

test("a shortcut the core refuses shows Shortcuts, focused", async ({
  page,
}) => {
  await openSettings(page, "shortcuts");
  const field = page.getByLabel("Open ratelpaw", { exact: true });
  await field.click();
  await page.keyboard.press("ControlOrMeta+KeyQ");
  await show(page, "General");
  await page.getByRole("button", { name: "Save" }).click();
  const heading = page.getByRole("heading", { level: 2 });
  await expect(heading).toHaveText("Shortcuts");
  await expect(heading).toBeFocused();
  await expect(page.getByRole("alert")).toContainText(
    "already in use or not allowed",
  );
});

test("opened at launch with a shortcut not working, it shows Shortcuts", async ({
  page,
}) => {
  // As the core opens it: no section in the address.
  await page.goto("/?view=settings&fake-unavailable=togglePanel");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Shortcuts");
  await expect(page.locator("#toggle-panel-problem")).toBeVisible();
  await expect(page.locator("#toggle-panel-problem")).toContainText(
    "isn't working",
  );
  const nav = page.getByRole("navigation", { name: "Sections" });
  await expect(
    nav.getByRole("link", { name: "Shortcuts (needs attention)" }),
  ).toBeVisible();

  // Elsewhere, every section says so and links back.
  await nav.getByRole("link", { name: "General", exact: true }).click();
  await expect(page.getByText("A shortcut isn't working.")).toBeVisible();
  await page.getByRole("link", { name: "Show shortcuts" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Shortcuts");
  await expect(page.getByText("A shortcut isn't working.")).toHaveCount(0);
});

test("a section in the address wins over the shortcut problem", async ({
  page,
}) => {
  await openSettings(page, "about", "&fake-unavailable=togglePanel");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("About");
  await expect(page.getByText("A shortcut isn't working.")).toBeVisible();
});

test("with every shortcut working the sidebar marks no problem", async ({
  page,
}) => {
  await page.goto("/?view=settings");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("General");
  await expect(
    page
      .getByRole("navigation", { name: "Sections" })
      .getByRole("link", { name: "Shortcuts", exact: true }),
  ).toBeVisible();
  await expect(page.locator(".nav-problem")).toHaveCount(0);
});

test("every shortcut can be reset to its default", async ({ page }) => {
  await openSettings(page, "shortcuts");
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
  await expect(page.getByLabel(/^Reset /)).toHaveCount(20);
});

test("shortcuts are grouped, with short labels and full names", async ({
  page,
}) => {
  await openSettings(page, "shortcuts");
  await expect(page.getByRole("heading", { level: 3 })).toHaveText([
    "Search",
    "Window – halves, maximize, center",
    "Move to display",
    "Quarters",
    "Thirds",
  ]);
  const field = page.getByLabel("Window: bottom right quarter", {
    exact: true,
  });
  await expect(field).toBeVisible();
  const label = page.locator(`label[for="${await field.getAttribute("id")}"]`);
  await expect(label).toHaveText("Bottom right");
  // One line per row: the short label does not wrap.
  const height = await label.evaluate(
    (element) => element.getBoundingClientRect().height,
  );
  const line = await label.evaluate((element) =>
    parseFloat(getComputedStyle(element).lineHeight),
  );
  expect(height).toBeLessThanOrEqual(line + 1);
});

test("retention must be a whole number in range before saving", async ({
  page,
}) => {
  await openSettings(page, "clipboard");
  const days = page.getByLabel("Keep items for (days)");
  await days.fill("0");
  await expect(days).toHaveAttribute("aria-invalid", "true");
  await expect(
    page.getByText("Enter a whole number from 1 to 365."),
  ).toBeVisible();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(
    page.getByText("Fix the marked fields before saving."),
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
  await openSettings(page, "clipboard");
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

  await show(page, "Clipboard history");
  const app = page.getByLabel(mac ? "Bundle ID" : "Program file name");
  await app.fill("com.example.Typed");
  // Typed text stays while another section is shown, and still counts.
  await show(page, "General");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText(pending)).toBeVisible();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText(
    "Clipboard history",
  );
  await expect(app).toHaveValue("com.example.Typed");
  expect((await snapshot(page)).settings.launchAtLogin).toBe(false);
  await app.fill("");

  await show(page, "Quicklinks");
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
  await openSettings(page, "clipboard");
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
  await openSettings(page, "clipboard");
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
  await openSettings(page, "scripts");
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
    "scripts",
    "&fake-scripts-left-out&fake-scripts-left-out-total=9",
  );
  await expect(
    page.getByText(
      "9 files were left out: x.sh (chmod go-w needed), elsewhere.sh (links outside the folder), and 7 more.",
    ),
  ).toBeVisible();
});

test("left-out file names cannot hide what they are", async ({ page }) => {
  await openSettings(page, "scripts", "&fake-scripts-left-out=tricky");
  await expect(
    page.getByText(
      "2 files were left out: invoice\\u{202e}hs.txt (chmod go-w needed), two\\u{000a}lines.sh (links outside the folder).",
    ),
  ).toBeVisible();
});

test("quicklinks can be edited and reordered", async ({ page }) => {
  await openSettings(page, "quicklinks");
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
  await openSettings(page, "quicklinks");
  await page.getByRole("button", { name: "Edit Google Search" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Changed");
  await page.keyboard.press("Escape");
  await expect(
    page.getByRole("heading", { name: "New quicklink" }),
  ).toBeVisible();
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("");
  await expect(page.getByText("Unsaved changes")).toHaveCount(0);
});

const SECTION_IDS = [
  "general",
  "shortcuts",
  "clipboard",
  "scripts",
  "quicklinks",
  "web-search",
  "about",
];

for (const [width, height] of [
  [680, 480],
  [820, 640],
]) {
  test(`no section overflows sideways at ${width}×${height}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    for (const id of SECTION_IDS) {
      await openSettings(
        page,
        id,
        "&fake-unavailable=togglePanel&fake-window-manager=Rectangle&fake-scripts-left-out",
      );
      const overflow = await page
        .locator(".settings-content")
        .evaluate((element) => element.scrollWidth - element.clientWidth);
      expect(overflow, id).toBeLessThanOrEqual(0);
      const windowOverflow = await page.evaluate(
        () => document.documentElement.scrollWidth - window.innerWidth,
      );
      expect(windowOverflow, id).toBeLessThanOrEqual(0);
    }
  });
}
