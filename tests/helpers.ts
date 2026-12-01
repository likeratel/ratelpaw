import { expect, type Locator, type Page } from "@playwright/test";
import type { FakeSnapshot } from "../src/bridge/fakeBridge";

export async function openPanel(page: Page): Promise<void> {
  await page.goto("/?view=panel");
  await expect(page.getByRole("option").first()).toBeVisible();
}

/**
 * The result rows other than the web search items, which follow every
 * typed query.
 */
export function found(page: Page): Locator {
  return page.locator('[role="option"]:not([data-kind="web"])');
}

/** The web search items. */
export function webRows(page: Page): Locator {
  return page.locator('[role="option"][data-kind="web"]');
}

/** What the UI has asked of the (fake) core so far. */
export async function snapshot(page: Page): Promise<FakeSnapshot> {
  return page.evaluate(() => {
    const fake = window.__ratelpawFake;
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

/** Starts composing `syllable` after `before` in the field. */
export async function composeSyllable(
  page: Page,
  before: string,
  syllable: string,
): Promise<void> {
  await page.evaluate(
    ([text, data]) => {
      const input = document.querySelector("input");
      if (input === null) throw new Error("no input");
      input.dispatchEvent(
        new CompositionEvent("compositionstart", { bubbles: true, data: "" }),
      );
      const setValue = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      )?.set;
      setValue?.call(input, `${text}${data}`);
      input.dispatchEvent(
        new InputEvent("input", { bubbles: true, data, isComposing: true }),
      );
      input.dispatchEvent(
        new CompositionEvent("compositionupdate", { bubbles: true, data }),
      );
    },
    [before, syllable],
  );
}

/** Enter mid-syllable (keyCode 229), as macOS WebKit sends it. */
export async function pressComposingEnter(page: Page): Promise<void> {
  await page.evaluate(() => {
    document.querySelector("input")?.dispatchEvent(
      new KeyboardEvent("keydown", {
        bubbles: true,
        cancelable: true,
        key: "Enter",
        code: "Enter",
        isComposing: true,
        keyCode: 229,
      }),
    );
  });
}

export async function endComposition(page: Page): Promise<void> {
  await page.evaluate(() => {
    document
      .querySelector("input")
      ?.dispatchEvent(
        new CompositionEvent("compositionend", { bubbles: true, data: "가" }),
      );
  });
}
