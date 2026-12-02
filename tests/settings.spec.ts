import { expect, test } from "@playwright/test";
import { isMac, pressPhysical, snapshot } from "./helpers";

const FIELD_LABEL = "Open ratelpaw";
/** The panel shortcut's field (the first; clipboard history's follows). */
const FIELD = "input[data-accelerator] >> nth=0";

async function openSettings(
  page: import("@playwright/test").Page,
  query = "",
  section = "shortcuts",
): Promise<void> {
  await page.goto(`/?view=settings${query}#${section}`);
  await expect(
    page.getByRole("heading", { name: "ratelpaw settings" }),
  ).toBeVisible();
}

test("shows the platform's default shortcut", async ({ page }) => {
  await openSettings(page);
  const field = page.getByLabel(FIELD_LABEL, { exact: true });
  if (await isMac(page)) {
    await expect(field).toHaveAttribute("data-accelerator", "CmdOrCtrl+Space");
    await expect(field).toHaveValue("⌘Space");
  } else {
    await expect(field).toHaveAttribute("data-accelerator", "Alt+Space");
    await expect(field).toHaveValue("Alt+Space");
  }
});

test("records a shortcut and saves the settings", async ({ page }) => {
  await openSettings(page);
  const field = page.getByLabel(FIELD_LABEL, { exact: true });
  await field.click();
  await page.keyboard.press("Alt+Shift+KeyK");
  await expect(field).toHaveAttribute("data-accelerator", "Alt+Shift+K");

  await page.getByRole("link", { name: "General" }).click();
  await page.getByLabel("Open ratelpaw at login").check();
  await expect(page.getByText("Unsaved changes")).toBeVisible();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  const saved = (await snapshot(page)).settings;
  expect(saved).toMatchObject({
    version: 1,
    shortcuts: { togglePanel: "Alt+Shift+K" },
    launchAtLogin: true,
    clipboard: { enabled: true, maxItems: 500, maxDays: 30 },
  });
  expect(saved.shortcuts.clipboardHistory).toBe(
    (await isMac(page)) ? "CmdOrCtrl+Shift+C" : "Alt+Shift+V",
  );
});

test("records by physical key with Korean input on", async ({ page }) => {
  await openSettings(page);
  const mac = await isMac(page);
  await page.getByLabel(FIELD_LABEL, { exact: true }).focus();
  // 두벌식: the J key types "ㅓ".
  await pressPhysical(page, FIELD, {
    code: "KeyJ",
    key: "ㅓ",
    metaKey: mac,
    ctrlKey: !mac,
  });
  await expect(page.locator(FIELD)).toHaveAttribute(
    "data-accelerator",
    "CmdOrCtrl+J",
  );
});

test("rejects a shortcut without a modifier", async ({ page }) => {
  await openSettings(page);
  const field = page.getByLabel(FIELD_LABEL, { exact: true });
  const before = await field.getAttribute("data-accelerator");
  await field.click();
  await page.keyboard.press("KeyK");
  await expect(field).toHaveAttribute("data-accelerator", before ?? "");
  await expect(page.getByRole("alert")).toContainText(
    "Add Command, Control or Option/Alt",
  );
});

test("disables the shortcut with the clear button", async ({ page }) => {
  await openSettings(page);
  await page.getByRole("button", { name: `Disable ${FIELD_LABEL}` }).click();
  await expect(page.getByLabel(FIELD_LABEL, { exact: true })).toHaveValue("");
});

test("explains a shortcut that could not be registered at launch", async ({
  page,
}) => {
  await openSettings(page, "&fake-unavailable=togglePanel");
  const notice = page.locator("#toggle-panel-problem");
  await expect(notice).toContainText("isn't working");
  if (await isMac(page)) {
    await expect(notice).toContainText(
      "System Settings › Keyboard › Keyboard Shortcuts › Spotlight",
    );
  } else {
    await expect(notice).toContainText("record a different shortcut");
  }
  await expect(page.getByLabel(FIELD_LABEL, { exact: true })).toHaveAttribute(
    "aria-invalid",
    "true",
  );

  // Saving retries; once it registers, the notice goes away.
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  await expect(notice).toHaveCount(0);
});

test("shows the core's error when a new shortcut is taken", async ({
  page,
}) => {
  await openSettings(page);
  const field = page.getByLabel(FIELD_LABEL, { exact: true });
  await field.click();
  await page.keyboard.press("ControlOrMeta+KeyQ");
  await expect(field).toHaveAttribute("data-accelerator", "CmdOrCtrl+Q");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "already in use or not allowed",
  );
  await expect(page.getByText("Settings saved.")).toHaveCount(0);
});

test("explains a clipboard shortcut that could not be registered", async ({
  page,
}) => {
  await openSettings(page, "&fake-unavailable=clipboardHistory");
  const notice = page.locator("#clipboard-history-problem");
  await expect(notice).toContainText("isn't working");
  await expect(notice).toContainText("“Clipboard history” command");
  await expect(page.locator("#toggle-panel-problem")).toHaveCount(0);
  await expect(
    page.getByLabel("Open clipboard history", { exact: true }),
  ).toHaveAttribute("aria-invalid", "true");
});

test("the file search shortcut is listed, recorded, disabled and reset", async ({
  page,
}) => {
  await openSettings(page);
  const label = "Search files";
  const field = page.getByLabel(label, { exact: true });
  await expect(field).toHaveAttribute(
    "data-accelerator",
    (await isMac(page)) ? "CmdOrCtrl+Alt+Space" : "Alt+Shift+Space",
  );
  await field.click();
  await page.keyboard.press("Alt+Shift+KeyF");
  await expect(field).toHaveAttribute("data-accelerator", "Alt+Shift+F");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  expect((await snapshot(page)).settings.shortcuts.fileSearch).toBe(
    "Alt+Shift+F",
  );

  await page
    .getByRole("button", { name: `Disable ${label}`, exact: true })
    .click();
  await expect(field).toHaveAttribute("data-accelerator", "");
  await page
    .getByRole("button", { name: new RegExp(`^Reset ${label} to `) })
    .click();
  await expect(field).toHaveAttribute(
    "data-accelerator",
    (await isMac(page)) ? "CmdOrCtrl+Alt+Space" : "Alt+Shift+Space",
  );
});

test("the file search shortcut may not repeat another one", async ({
  page,
}) => {
  await openSettings(page);
  const field = page.getByLabel("Search files", { exact: true });
  await field.click();
  await page.keyboard.press("Alt+Shift+KeyK");
  const panel = page.getByLabel(FIELD_LABEL, { exact: true });
  await panel.click();
  await page.keyboard.press("Alt+Shift+KeyK");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "assigned to more than one action",
  );
  await expect(page.getByText("Settings saved.")).toHaveCount(0);
});

test("explains a file search shortcut that could not be registered", async ({
  page,
}) => {
  await openSettings(page, "&fake-unavailable=fileSearch");
  const notice = page.locator("#file-search-problem");
  await expect(notice).toContainText("isn't working");
  await expect(notice).toContainText("the “Search files” command");
  if (await isMac(page))
    await expect(notice).toContainText(
      "Possibly Finder's search window shortcut",
    );
  await expect(
    page.getByLabel("Search files", { exact: true }),
  ).toHaveAttribute("aria-invalid", "true");
});

test("records the clipboard shortcut and pauses recording", async ({
  page,
}) => {
  await openSettings(page);
  const field = page.getByLabel("Open clipboard history", { exact: true });
  await field.click();
  await page.keyboard.press("Alt+Shift+KeyC");
  await expect(field).toHaveAttribute("data-accelerator", "Alt+Shift+C");
  await page.getByRole("link", { name: "Clipboard history" }).click();
  await page.getByLabel("Record clipboard history").uncheck();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  const saved = (await snapshot(page)).settings;
  expect(saved.shortcuts.clipboardHistory).toBe("Alt+Shift+C");
  expect(saved.clipboard.enabled).toBe(false);
});

test("a pause from the panel survives saving other unsaved edits", async ({
  page,
}) => {
  await openSettings(page, "", "general");
  await page.getByLabel("Open ratelpaw at login").check();
  await page.getByRole("link", { name: "Clipboard history" }).click();
  await expect(page.getByLabel("Record clipboard history")).toBeChecked();
  await page.evaluate(() =>
    window.__ratelpawFake?.setRecordingFromPanel(false),
  );
  // The untouched checkbox follows the pause; the edit stays.
  await expect(page.getByLabel("Record clipboard history")).not.toBeChecked();
  await page.getByRole("link", { name: "General" }).click();
  await expect(page.getByLabel("Open ratelpaw at login")).toBeChecked();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  const saved = (await snapshot(page)).settings;
  expect(saved.clipboard.enabled).toBe(false);
  expect(saved.launchAtLogin).toBe(true);
});

test("says when the settings file could not be read, until a save", async ({
  page,
}) => {
  await openSettings(page, "&fake-settings-unreadable");
  const notice = page.getByText("Your settings file couldn't be read");
  await expect(notice).toBeVisible();
  await expect(notice).toContainText("up to 365 days");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  await expect(notice).toHaveCount(0);
});

test("shows the window shortcuts with the platform's defaults", async ({
  page,
}) => {
  await openSettings(page);
  const mac = await isMac(page);
  const left = page.getByLabel("Window: left half", { exact: true });
  const next = page.getByLabel("Window: next display", { exact: true });
  const previous = page.getByLabel("Window: previous display", {
    exact: true,
  });
  if (mac) {
    await expect(left).toHaveAttribute(
      "data-accelerator",
      "CmdOrCtrl+Alt+Left",
    );
    await expect(left).toHaveValue("⌘⌥Left");
    await expect(next).toHaveAttribute(
      "data-accelerator",
      "CmdOrCtrl+Ctrl+Alt+Right",
    );
    await expect(previous).toHaveAttribute(
      "data-accelerator",
      "CmdOrCtrl+Ctrl+Alt+Left",
    );
  } else {
    await expect(left).toHaveAttribute(
      "data-accelerator",
      "Ctrl+Alt+Shift+Left",
    );
    await expect(next).toHaveAttribute(
      "data-accelerator",
      "Ctrl+Alt+Shift+PageDown",
    );
    await expect(previous).toHaveAttribute(
      "data-accelerator",
      "Ctrl+Alt+Shift+PageUp",
    );
  }
});

test("shows the quarter and third shortcuts with their letters", async ({
  page,
}) => {
  await openSettings(page);
  const mac = await isMac(page);
  const expected: readonly (readonly [string, string, string])[] = [
    ["Window: top left quarter", "CmdOrCtrl+Alt+U", "Ctrl+Alt+Shift+F1"],
    ["Window: top right quarter", "CmdOrCtrl+Alt+I", "Ctrl+Alt+Shift+F2"],
    ["Window: bottom left quarter", "CmdOrCtrl+Alt+J", "Ctrl+Alt+Shift+F3"],
    ["Window: bottom right quarter", "CmdOrCtrl+Alt+K", "Ctrl+Alt+Shift+F4"],
    ["Window: first third", "CmdOrCtrl+Alt+D", "Ctrl+Alt+Shift+F5"],
    ["Window: center third", "CmdOrCtrl+Alt+F", "Ctrl+Alt+Shift+F6"],
    ["Window: last third", "CmdOrCtrl+Alt+G", "Ctrl+Alt+Shift+F7"],
    ["Window: first two thirds", "CmdOrCtrl+Alt+E", "Ctrl+Alt+Shift+F8"],
    ["Window: last two thirds", "CmdOrCtrl+Alt+T", "Ctrl+Alt+Shift+F9"],
  ];
  for (const [label, onMac, elsewhere] of expected) {
    await expect(page.getByLabel(label, { exact: true })).toHaveAttribute(
      "data-accelerator",
      mac ? onMac : elsewhere,
    );
  }
  if (mac)
    await expect(
      page.getByLabel("Window: top left quarter", { exact: true }),
    ).toHaveValue("⌘⌥U");

  // Turned off and saved, like any other shortcut.
  await page
    .getByRole("button", { name: "Disable Window: center third", exact: true })
    .click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Settings saved.")).toBeVisible();
  const saved = (await snapshot(page)).settings.shortcuts;
  expect(saved.windowCenterThird).toBe("");
  expect(saved.windowFirstThird).toBe(
    mac ? "CmdOrCtrl+Alt+D" : "Ctrl+Alt+Shift+F5",
  );
});

test("explains a quarter or third shortcut that could not be registered", async ({
  page,
}) => {
  await openSettings(page, "&fake-unavailable=windowFirstThird");
  const notice = page.locator("#window-first-third-problem");
  await expect(notice).toContainText("isn't working");
  await expect(notice).toContainText("window commands in the search panel");
  await expect(
    page.getByLabel("Window: first third", { exact: true }),
  ).toHaveAttribute("aria-invalid", "true");
});

test("explains a window shortcut that could not be registered", async ({
  page,
}) => {
  await openSettings(page, "&fake-unavailable=windowMaximize");
  const notice = page.locator("#window-maximize-problem");
  await expect(notice).toContainText("isn't working");
  await expect(notice).toContainText("window commands in the search panel");
  await expect(
    page.getByLabel("Window: maximize", { exact: true }),
  ).toHaveAttribute("aria-invalid", "true");
});

test("says when a window management app may share the shortcuts", async ({
  page,
}) => {
  await openSettings(page, "&fake-window-manager=Rectangle");
  await expect(
    page.getByText("Rectangle is running; the window shortcuts may overlap."),
  ).toBeVisible();
  await openSettings(page);
  await expect(page.getByText("is running;")).toHaveCount(0);
});
