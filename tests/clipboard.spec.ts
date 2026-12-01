import { expect, test, type Page } from "@playwright/test";
import {
  composeSyllable,
  endComposition,
  found,
  openPanel,
  pressComposingEnter,
  pressPhysical,
  snapshot,
} from "./helpers";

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

test("Backspace on an empty input does nothing", async ({ page }) => {
  await openClipboard(page);
  await page.keyboard.type("ab");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await expect(page.getByRole("combobox", { name: SEARCH })).toHaveValue("");
  expect((await snapshot(page)).hidden).toBe(0);
  // There is no way back to the launcher in the view.
  await expect(page.getByRole("button", { name: /Back/ })).toHaveCount(0);
});

test("Escape closes the panel", async ({ page }) => {
  await openClipboard(page);
  await page.keyboard.type("ab");
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  // Still clipboard history: Esc closes, it does not go back.
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeVisible();
  await expect(page.locator(".panel-footer")).toContainText("Close");
});
test("the clipboard shortcut switches modes, or closes the panel", async ({
  page,
}) => {
  await openPanel(page);
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("clipboard"),
  );
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
  // Asked again at once: the same request twice, the panel stays.
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("clipboard"),
  );
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  expect((await snapshot(page)).hidden).toBe(0);
  await page.waitForTimeout(PAST_ENTRY_GUARD_MS);
  await page.evaluate(() =>
    window.__ratelpawFake?.pressModeShortcut("clipboard"),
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

test("a composing Enter pastes once the syllable is in, and closes the panel", async ({
  page,
}) => {
  await openClipboard(page);
  await composeSyllable(page, "회의", "록");
  await expect(found(page)).toHaveText([/회의록/]);
  await pressComposingEnter(page);
  expect((await snapshot(page)).clipsPasted).toEqual([]);
  await endComposition(page);
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toHaveLength(1);
  await page.waitForTimeout(300);
  const after = await snapshot(page);
  expect(after.clipsPasted).toHaveLength(1);
  expect(after.hidden).toBe(1);
});

test("Enter pastes with Korean input on", async ({ page }) => {
  await openClipboard(page);
  await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toEqual(["5"]);
});

test("there is no copy-only key", async ({ page }) => {
  await openClipboard(page);
  await page.keyboard.press("ControlOrMeta+Enter");
  await page.waitForTimeout(200);
  const after = await snapshot(page);
  expect(after.clipsCopied).toEqual([]);
  expect(after.clipsPasted).toEqual([]);
  expect(after.hidden).toBe(0);
  const footer = page.locator(".panel-footer");
  await expect(footer).not.toContainText("⌘↵");
  await expect(footer).not.toContainText("Ctrl+↵");
});
test("the buttons paste and delete too", async ({ page }) => {
  await openClipboard(page);
  const actions = page.getByRole("group", { name: "Item actions" });
  await expect(actions.getByRole("button", { name: "Copy" })).toHaveCount(0);
  await actions.getByRole("button", { name: "Delete", exact: true }).click();
  await expect
    .poll(async () => (await snapshot(page)).clipsDeleted)
    .toEqual(["5"]);
  await expect(page.getByRole("combobox", { name: SEARCH })).toBeFocused();
  await actions.getByRole("button", { name: "Paste", exact: true }).click();
  await expect
    .poll(async () => (await snapshot(page)).clipsPasted)
    .toEqual(["4"]);
  expect((await snapshot(page)).hidden).toBe(1);
});
test("without Accessibility Enter only copies and closes the panel", async ({
  page,
}) => {
  await openPanel(page);
  await page.evaluate(() => {
    window.__ratelpawFake?.setPasteAllowed(false);
    window.__ratelpawFake?.emitPanelShown("clipboard");
  });
  await expect(found(page).first()).toBeVisible();
  const footer = page.locator(".panel-footer");
  await expect(footer).toContainText(
    "↵ only copies until ratelpaw has the Accessibility permission.",
  );
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  const after = await snapshot(page);
  expect(after.clipsCopied).toEqual(["5"]);
  expect(after.clipsPasted).toEqual([]);
  expect(after.permissionRequests).toBe(0);
  await expect(page.getByRole("alert")).toHaveCount(0);
  // The footer still offers the settings.
  await footer
    .getByRole("button", { name: "Open Accessibility settings" })
    .click();
  await expect
    .poll(async () => (await snapshot(page)).permissionRequests)
    .toBe(1);
});
test("without an app to paste into Enter only copies and closes the panel", async ({
  page,
}) => {
  await openPanel(page);
  await page.evaluate(() => {
    window.__ratelpawFake?.setPasteTarget(false);
    window.__ratelpawFake?.emitPanelShown("clipboard");
  });
  await expect(found(page).first()).toBeVisible();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  const after = await snapshot(page);
  expect(after.clipsCopied).toEqual(["5"]);
  expect(after.clipsPasted).toEqual([]);
  await expect(page.getByRole("alert")).toHaveCount(0);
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

test("a paste that could not even copy keeps the panel open and says so", async ({
  page,
}) => {
  await openClipboard(page);
  await page.evaluate(() =>
    window.__ratelpawFake?.failNextClipAction(
      "unknown_result",
      "That clipboard item is no longer available.",
    ),
  );
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(
    "Couldn't put the item on the clipboard. That clipboard item is no longer available.",
  );
  const after = await snapshot(page);
  expect(after.hidden).toBe(0);
  expect(after.clipsPasted).toEqual([]);
  expect(after.clipsCopied).toEqual([]);
  // The list is still there to try again.
  await expect(page.getByRole("option").first()).toBeVisible();
});
test("a paste that fails after hiding leaves the item copied and the panel closed", async ({
  page,
}) => {
  await openClipboard(page);
  await page.evaluate(() => window.__ratelpawFake?.failNextPasteAfterHide());
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  const after = await snapshot(page);
  expect(after.reshown).toBe(0);
  expect(after.clipsPasted).toEqual([]);
  expect(after.clipsCopied).toEqual(["5"]);
  // Nothing is told at the next opening either.
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
  await expect(page.getByRole("alert")).toHaveCount(0);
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
