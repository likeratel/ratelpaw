import { expect, type Page } from "@playwright/test";
import type { FakeSnapshot } from "../src/bridge/fakeBridge";

export async function openPanel(page: Page): Promise<void> {
  await page.goto("/?view=panel");
  await expect(page.getByRole("option").first()).toBeVisible();
}

/** What the UI has asked of the (fake) core so far. */
export async function snapshot(page: Page): Promise<FakeSnapshot> {
  return page.evaluate(() => {
    const fake = window.__ratelrunFake;
    if (!fake) throw new Error("Fake bridge is not active");
    return fake.snapshot();
  });
}

export async function isMac(page: Page): Promise<boolean> {
  return page.evaluate(() => /Mac/i.test(navigator.userAgent));
}

export interface PhysicalKey {
  readonly code: string;
  readonly key: string;
  readonly metaKey?: boolean;
  readonly ctrlKey?: boolean;
  readonly altKey?: boolean;
  readonly shiftKey?: boolean;
  readonly isComposing?: boolean;
  /** Auto-repeat of a held key. */
  readonly repeat?: boolean;
}

/**
 * Sends a keydown as a non-US input source would: `key` is what the layout
 * produced (a Hangul letter, "Process"), `code` is the physical key.
 */
export async function pressPhysical(
  page: Page,
  selector: string,
  init: PhysicalKey,
): Promise<void> {
  await page.locator(selector).evaluate((element, options) => {
    element.dispatchEvent(
      new KeyboardEvent("keydown", {
        ...options,
        bubbles: true,
        cancelable: true,
      }),
    );
  }, init);
}
