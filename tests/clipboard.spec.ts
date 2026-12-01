import { expect, test, type Page } from "@playwright/test";
import { found, openPanel, pressPhysical, snapshot } from "./helpers";

/** Longer than the panel's guards against a doubled Enter (400 and 500 ms). */
const PAST_ENTRY_GUARD_MS = 600;

const SEARCH = "Search clipboard history";
const INPUT = "input[role=combobox]";

/** Presses Enter in clipboard history in the first frame that shows rows. */
async function pressEnterOnceRowsAppear(page: Page): Promise<void> {
  await page.evaluate(
    ({ input, label }) =>
      new Promise<void>((resolve) => {
        const tick = () => {
          const field = document.querySelector<HTMLInputElement>(input);
          const ready =
            field !== null &&
            field.getAttribute("aria-label") === label &&
            document.querySelector('[role="option"]') !== null;
          if (!ready) {
            requestAnimationFrame(tick);
            return;
          }
          field.dispatchEvent(
            new KeyboardEvent("keydown", {
              key: "Enter",
              code: "Enter",
              bubbles: true,
              cancelable: true,
            }),
          );
          resolve();
        };
        tick();
      }),
    { input: INPUT, label: SEARCH },
  );
}

async function openClipboard(page: Page): Promise<void> {
  await openPanel(page);
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("clipboard"));
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await expect(found(page).first()).toBeVisible();
}

test.beforeEach(async ({ page }) => {
  // Clear all must use the panel's own confirmation, never window.confirm.
  page.on("dialog", (dialog) => {
    throw new Error(`Unexpected ${dialog.type()} dialog`);
  });
});

test("opens from the launcher's Clipboard history command", async ({
  page,
}) => {
  await openPanel(page);
  await page.keyboard.type("clipboard");
  await expect(found(page)).toHaveText([/Clipboard history/]);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await expect(found(page).first()).toContainText(
    'git commit -m "feat: clipboard history"',
  );
  await expect(found(page).first()).toContainText("Terminal");
  // Running the command keeps the panel open.
  expect((await snapshot(page)).hidden).toBe(0);
});

test("a doubled or held Enter on the command does not paste", async ({
  page,
}) => {
  await openPanel(page);
  await page.keyboard.type("clipboard");
  await expect(found(page)).toHaveText([/Clipboard history/]);
  // Enter twice in quick succession, as an impatient double press.
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  // A third Enter the moment the rows appear, still inside the guard however
  // slow the machine is: dispatched from the page, not across the wire.
  await pressEnterOnceRowsAppear(page);
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  // The held Enter's auto-repeat, after the list is up.
  await page.waitForTimeout(PAST_ENTRY_GUARD_MS);
  await pressPhysical(page, INPUT, {
    code: "Enter",
    key: "Enter",
    repeat: true,
  });
  let after = await snapshot(page);
  expect(after.clipsPasted).toEqual([]);
  expect(after.clipsCopied).toEqual([]);
  expect(after.hidden).toBe(0);
  // A fresh Enter, once the user has seen the list, pastes.
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toEqual(["5"]);
  after = await snapshot(page);
  expect(after.hidden).toBe(1);
});

test("shows the list with a preview of the selected item", async ({ page }) => {
  await openClipboard(page);
  const preview = page.getByRole("region", { name: "Preview" });
  await expect(preview).toContainText(
    'git commit -m "feat: clipboard history"',
  );
  await page.keyboard.press("ArrowDown");
  await expect(found(page).nth(1)).toHaveAttribute("aria-selected", "true");
  // The screenshot: a thumbnail in the row and the preview.
  await expect(found(page).nth(1)).toContainText("Image, 1280×800");
  await expect(
    preview.getByRole("img", { name: "Image, 1280×800" }),
  ).toBeVisible();
  await expect(preview).toContainText("Screenshot");
});

test("searches text and source apps", async ({ page }) => {
  await openClipboard(page);
  await page.keyboard.type("safari");
  await expect(found(page)).toHaveText([/example\.com/]);
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("회의록");
  await expect(found(page)).toHaveText([/회의록/]);
  await page.keyboard.type("zzz");
  await expect(page.getByRole("status")).toHaveText("No matching items");
  expect((await snapshot(page)).clipboardQueries).toContain("safari");
});

test("Escape and Backspace on an empty input return to the launcher", async ({
  page,
}) => {
  await openClipboard(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
  await expect(found(page)).toHaveCount(5);
  expect((await snapshot(page)).hidden).toBe(0);

  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("clipboard"));
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await page.keyboard.type("ab");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  // Emptying the input does not leave yet; Backspace on empty does.
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeVisible();
  await page.keyboard.press("Backspace");
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
});

test("the clipboard shortcut switches modes, or closes the panel", async ({
  page,
}) => {
  await openPanel(page);
  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("clipboard"),
  );
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
  // Asked again at once: the same request twice, the panel stays.
  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("clipboard"),
  );
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
  await page.waitForTimeout(PAST_ENTRY_GUARD_MS);
  await page.evaluate(() =>
    window.__ratelpawFake?.emitPanelModeRequested("clipboard"),
  );
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  // Reopened by the panel shortcut: the launcher again.
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
});

test("Enter pastes the selected item into the previous app", async ({
  page,
}) => {
  await openClipboard(page);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toEqual(["3"]);
  expect((await snapshot(page)).hidden).toBe(1);
});

test("Enter pastes with Korean input on", async ({ page }) => {
  await openClipboard(page);
  await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toEqual(["5"]);
});

test("the secondary action copies only", async ({ page }) => {
  await openClipboard(page);
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect
    .poll(async () => (await snapshot(page)).clipsCopied)
    .toEqual(["5"]);
  const after = await snapshot(page);
  expect(after.clipsPasted).toEqual([]);
  expect(after.hidden).toBe(1);
});

test("the buttons paste, copy and delete too", async ({ page }) => {
  await openClipboard(page);
  const actions = page.getByRole("group", { name: "Item actions" });
  await actions.getByRole("button", { name: "Copy", exact: true }).click();
  await expect
    .poll(async () => (await snapshot(page)).clipsCopied)
    .toEqual(["5"]);
  await actions.getByRole("button", { name: "Delete", exact: true }).click();
  await expect
    .poll(async () => (await snapshot(page)).clipsDeleted)
    .toEqual(["5"]);
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
});

test("without Accessibility it only copies and says so", async ({ page }) => {
  await openPanel(page);
  await page.evaluate(() => {
    window.__ratelpawFake?.setPasteAllowed(false);
    window.__ratelpawFake?.emitPanelShown("clipboard");
  });
  await expect(found(page).first()).toBeVisible();
  await expect(page.locator(".panel-footer")).toContainText(
    "↵ only copies until ratelpaw has the Accessibility permission.",
  );
  await page.keyboard.press("Enter");
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("Copied, but not pasted");
  await expect(alert).toContainText("paste it yourself with");
  const after = await snapshot(page);
  expect(after.clipsCopied).toEqual(["5"]);
  expect(after.clipsPasted).toEqual([]);
  expect(after.hidden).toBe(0);
  expect(after.permissionRequests).toBe(0);
  await alert
    .getByRole("button", { name: "Open Accessibility settings" })
    .click();
  await expect
    .poll(async () => (await snapshot(page)).permissionRequests)
    .toBe(1);
});

test("without an app to paste into it says it only copied", async ({
  page,
}) => {
  await openPanel(page);
  await page.evaluate(() => {
    window.__ratelpawFake?.setPasteTarget(false);
    window.__ratelpawFake?.emitPanelShown("clipboard");
  });
  await expect(found(page).first()).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText(
    "there was no app to paste into",
  );
  expect((await snapshot(page)).clipsPasted).toEqual([]);
});

test("deletes the selected item", async ({ page }) => {
  await openClipboard(page);
  const options = found(page);
  const before = await options.count();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ControlOrMeta+Backspace");
  await expect(options).toHaveCount(before - 1);
  expect((await snapshot(page)).clipsDeleted).toEqual(["4"]);
  await expect(page.getByText("Image, 1280×800")).toHaveCount(0);
  // The input keeps its text: the shortcut was not a word delete.
  await expect(page.getByRole("combobox", { name: SEARCH })).toHaveValue("");
});

test("clear all asks first, and Cancel or Escape keeps everything", async ({
  page,
}) => {
  await openClipboard(page);
  await page.keyboard.press("ControlOrMeta+Shift+Backspace");
  const dialog = page.getByRole("alertdialog");
  await expect(dialog).toContainText("Delete every item in clipboard history?");
  await expect(dialog.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  expect((await snapshot(page)).clipboardCleared).toBe(0);

  await page.getByRole("button", { name: "Clear all…" }).click();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect((await snapshot(page)).clipboardCleared).toBe(0);
  await expect(found(page).first()).toBeVisible();

  await page.getByRole("button", { name: "Clear all…" }).click();
  await dialog.getByRole("button", { name: "Delete all" }).click();
  await expect(page.getByRole("status")).toContainText("Nothing copied yet");
  expect((await snapshot(page)).clipboardCleared).toBe(1);
});

test("pauses and resumes recording", async ({ page }) => {
  await openClipboard(page);
  await page.getByRole("button", { name: "Pause recording" }).click();
  await expect(page.getByText("Recording is paused")).toBeVisible();
  expect((await snapshot(page)).settings.clipboard.enabled).toBe(false);
  await page.getByRole("button", { name: "Resume recording" }).click();
  await expect(page.getByText("Recording is paused")).toHaveCount(0);
  expect((await snapshot(page)).settings.clipboard.enabled).toBe(true);
});

test("shows a failure instead of pretending it pasted", async ({ page }) => {
  await openClipboard(page);
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextClipAction(
      "unknown_result",
      "That clipboard item is no longer available.",
    ),
  );
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't paste the item. That clipboard item is no longer available.",
  );
  const after = await snapshot(page);
  expect(after.hidden).toBe(0);
  expect(after.clipsPasted).toEqual([]);
});

test("a paste that fails after hiding brings the panel back with why", async ({
  page,
}) => {
  await openClipboard(page);
  await page.evaluate(() => window.__ratelpawFake?.failNextPasteAfterHide());
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't paste the item. The item was copied but could not be pasted; paste it yourself.",
  );
  const after = await snapshot(page);
  expect(after.hidden).toBe(1);
  expect(after.reshown).toBe(1);
  expect(after.clipsPasted).toEqual([]);
  expect(after.clipsCopied).toEqual(["5"]);
  // Still clipboard history, ready for another try.
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
});

test("Enter typed ahead after the shortcut pastes once the list is in", async ({
  page,
}) => {
  await openPanel(page);
  await page.evaluate(() => window.__ratelpawFake?.setClipboardListDelay(300));
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("clipboard"));
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await expect(page.getByRole("status")).toHaveText("Loading…");
  await page.keyboard.press("Enter");
  expect((await snapshot(page)).clipsPasted).toEqual([]);
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toEqual(["5"]);
});

test("a paste lost to another app is reported when the panel opens next", async ({
  page,
}) => {
  await openClipboard(page);
  await page.evaluate(() => window.__ratelpawFake?.loseFocusOnNextPaste());
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  expect((await snapshot(page)).reshown).toBe(0);
  const missed = /copied but not pasted, because another app came to the front/;
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("alert")).toHaveText(missed);
  // Told once.
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("clipboard"));
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await expect(page.getByText(missed)).toHaveCount(0);
});

test("a paste failure after the panel was reopened shows in the open panel", async ({
  page,
}) => {
  const failed =
    "Couldn't paste the item. The item was copied but could not be pasted; paste it yourself.";
  // Reopened in clipboard history during the focus wait.
  await openClipboard(page);
  await page.evaluate(() => {
    window.__ratelpawFake?.setPasteDelay(300);
    window.__ratelpawFake?.failNextPasteAfterHide();
  });
  await page.keyboard.press("Enter");
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown("clipboard"));
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await expect(page.getByRole("alert")).toHaveText(failed);
  // Reopened in the launcher during the focus wait.
  await page.evaluate(() => window.__ratelpawFake?.failNextPasteAfterHide());
  await page.keyboard.press("Enter");
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
  await expect(page.getByRole("alert")).toHaveText(failed);
  expect((await snapshot(page)).clipsPasted).toEqual([]);
});
