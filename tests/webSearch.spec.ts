import { expect, test, type Page } from "@playwright/test";
import {
  found,
  isMac,
  openPanel,
  pressPhysical,
  snapshot,
  webRows,
} from "./helpers";

const INPUT = "input[role=combobox]";

test.beforeEach(async ({ page }) => {
  await openPanel(page);
});

function google(query: string): string {
  return `https://www.google.com/search?q=${encodeURIComponent(query)}`;
}

/** Types `text` and waits until the web search items for it are on screen. */
async function search(page: Page, text: string): Promise<void> {
  await page.keyboard.type(text);
  await expect(webRows(page).first()).toContainText(`“${text}”`);
}

test("web search items follow the other results, under a heading", async ({
  page,
}) => {
  await search(page, "safari");
  const options = page.getByRole("option");
  await expect(options).toHaveText([
    /^Safari/,
    /safari-bookmarks\.html/,
    /Search “safari” · Safari.*Google.*Web/,
    /Search “safari” · Firefox/,
    /Search “safari” · Google Chrome/,
  ]);
  await expect(page.locator('.panel-section[data-kind="web"]')).toHaveText(
    "Web search",
  );
  // The top result stays selected.
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  // Each item shows its browser's icon.
  await expect(webRows(page).first().locator("img")).toHaveAttribute(
    "src",
    /^data:image\/svg\+xml,/,
  );
  // They are numbered with the rest.
  const key = (await isMac(page)) ? "⌘3" : "Ctrl+3";
  await expect(webRows(page).first()).toContainText(key);
});

test("with nothing else found they are the only rows; Enter runs the default browser", async ({
  page,
}) => {
  await search(page, "ratel 한글 & #/🦡");
  await expect(found(page)).toHaveCount(0);
  await expect(webRows(page)).toHaveCount(3);
  await expect(webRows(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([
      { browser: "com.apple.Safari", url: google("ratel 한글 & #/🦡") },
    ]);
  expect((await snapshot(page)).hidden).toBe(1);
});

test("a quick-run key picks a browser, which then comes first among the others", async ({
  page,
}) => {
  await search(page, "zzqx");
  await expect(webRows(page)).toHaveText([
    /Safari/,
    /Firefox/,
    /Google Chrome/,
  ]);
  await page.keyboard.press("ControlOrMeta+Digit3");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.google.Chrome", url: google("zzqx") }]);
  await page.evaluate(() => window.__ratelpawFake?.emitPanelShown());
  await expect(page.locator(INPUT)).toHaveValue("");
  await search(page, "zzqy");
  await expect(webRows(page)).toHaveText([
    /Safari/,
    /Google Chrome/,
    /Firefox/,
  ]);
});

test("Enter on the default browser's item searches at once, before late files", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setFileDelay(500));
  await page.keyboard.type("report");
  await expect(webRows(page)).toHaveCount(3);
  await expect(found(page)).toHaveCount(0);
  await expect(webRows(page).first()).toHaveAttribute("aria-selected", "true");
  // The item on screen is what runs: no waiting for the files.
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("report") }]);
  // Rows that come in later never run in its place.
  await page.waitForTimeout(800);
  const after = await snapshot(page);
  expect(after.ran).toHaveLength(1);
  expect(after.webSearches).toHaveLength(1);
});

test("Enter on a browser chosen while files are still coming runs it at once", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setFileDelay(800));
  await page.keyboard.type("report");
  await expect(webRows(page)).toHaveCount(3);
  await page.keyboard.press("ArrowDown");
  await expect(webRows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "org.mozilla.firefox", url: google("report") }]);
  await page.waitForTimeout(1200);
  const after = await snapshot(page);
  expect(after.ran).toHaveLength(1);
  expect(after.webSearches).toHaveLength(1);
});

test("a quick-run key on a web item runs that item even while files are coming", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setFileDelay(800));
  await page.keyboard.type("report");
  await expect(webRows(page)).toHaveCount(3);
  await expect(webRows(page).nth(2)).toContainText("Google Chrome");
  await page.keyboard.press("ControlOrMeta+Digit3");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.google.Chrome", url: google("report") }]);
  // The files that arrive later take the third place; nothing else runs.
  await page.waitForTimeout(1200);
  const after = await snapshot(page);
  expect(after.ran).toHaveLength(1);
  expect(after.webSearches).toHaveLength(1);
});

test("a web item chosen while files are still coming stays chosen", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setFileDelay(600));
  await page.keyboard.type("report");
  await expect(webRows(page)).toHaveCount(3);
  await page.keyboard.press("ArrowDown");
  await expect(webRows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  // The files arrive above it; the selection follows the Firefox item.
  await expect(found(page)).toHaveCount(2);
  await expect(webRows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "org.mozilla.firefox", url: google("report") }]);
});

test("Enter that commits a Hangul syllable searches the web once", async ({
  page,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "uses the Chrome DevTools Protocol");
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.imeSetComposition", {
    text: "랕",
    selectionStart: 1,
    selectionEnd: 1,
  });
  await expect(webRows(page).first()).toContainText("“랕”");
  await pressPhysical(page, INPUT, {
    code: "Enter",
    key: "Enter",
    isComposing: true,
  });
  // WebView2 sends the committing Enter a second time, plain.
  await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
  await cdp.send("Input.insertText", { text: "랕" });
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("랕") }]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).webSearches).toHaveLength(1);
});

test("an Enter on stale rows never searches the web unseen", async ({
  page,
}) => {
  await search(page, "zzqx");
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(300));
  await page.keyboard.type("y");
  // The rows on screen still answer "zzqx"; "zzqxy" finds only web items.
  await page.keyboard.press("Enter");
  await expect(webRows(page).first()).toContainText("“zzqxy”");
  await page.waitForTimeout(300);
  expect((await snapshot(page)).webSearches).toEqual([]);
  expect((await snapshot(page)).ran).toEqual([]);
  // The default browser's item is selected: the next Enter searches.
  await expect(webRows(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("zzqxy") }]);
});

test("a quick-run key on stale rows never searches the web unseen", async ({
  page,
}) => {
  await search(page, "zzqx");
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(300));
  await page.keyboard.type("y");
  await page.keyboard.press("ControlOrMeta+Digit3");
  await expect(webRows(page).first()).toContainText("“zzqxy”");
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toEqual([]);
  await expect(webRows(page).first()).toHaveAttribute("aria-selected", "true");
});

test("with web search off there are no web items", async ({ page }) => {
  await page.evaluate(() => window.__ratelpawFake?.setWebSearchEngine("off"));
  await page.keyboard.type("zzqx");
  await expect(page.getByRole("status")).toHaveText(
    "Nothing matches; try a shorter word.",
  );
  await expect(webRows(page)).toHaveCount(0);
  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  expect((await snapshot(page)).ran).toEqual([]);
});

test("the engine in use names the item and builds the URL", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setWebSearchEngine("naver"));
  await search(page, "라텔");
  await expect(webRows(page).first()).toContainText("Naver");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([
      {
        browser: "com.apple.Safari",
        url: `https://search.naver.com/search.naver?query=${encodeURIComponent("라텔")}`,
      },
    ]);
});

test("arrows on an older query's rows do not choose a row of the new one", async ({
  page,
}) => {
  await page.keyboard.type("safari");
  await expect(found(page)).toHaveCount(2);
  await page.evaluate(() => window.__ratelpawFake?.setSearchDelay(300));
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("s");
  // The rows on screen still answer "safari": the move only moves the
  // highlight there, and the Enter waits for the rows of "s".
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  // The best match of "s" (Safari), not the second row of either list
  // (safari-bookmarks.html of "safari", Visual Studio Code of "s").
  await expect
    .poll(async () => (await snapshot(page)).ran)
    .toEqual(["app:/Applications/Safari.app"]);
  await page.waitForTimeout(200);
  expect((await snapshot(page)).ran).toHaveLength(1);
});

test("moving on the new rows drops a queued Enter", async ({ page }) => {
  await page.keyboard.type("rep");
  await expect(webRows(page).first()).toContainText("“rep”");
  await page.evaluate(() => {
    window.__ratelpawFake?.setSearchDelay(150);
    window.__ratelpawFake?.setFileDelay(900);
  });
  await page.keyboard.type("ort");
  // Pressed on the rows of "rep": queued for "report".
  await page.keyboard.press("Enter");
  await expect(webRows(page).first()).toContainText("“report”");
  // The user picks Firefox on the rows of "report": the queued Enter is
  // dropped, and the late files do not take the selection away.
  await page.keyboard.press("ArrowDown");
  await expect(webRows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(found(page)).toHaveCount(2, { timeout: 3000 });
  await page.waitForTimeout(400);
  await expect(webRows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  const after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.webSearches).toEqual([]);
});

test("Enter right after web-only rows appear runs the default browser once", async ({
  page,
}) => {
  await page.keyboard.type("zzqx");
  await expect(webRows(page).first()).toContainText("“zzqx”");
  // At once, with no pause: the rows on screen answer the query.
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("zzqx") }]);
  await page.waitForTimeout(300);
  const after = await snapshot(page);
  expect(after.ran).toHaveLength(1);
  expect(after.webSearches).toHaveLength(1);
});

test("a browser the user moved to runs without waiting", async ({ page }) => {
  await page.keyboard.type("zzqx");
  await expect(webRows(page).first()).toContainText("“zzqx”");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "org.mozilla.firefox", url: google("zzqx") }]);
});

test("a held-down Enter or quick-run key runs nothing more", async ({
  page,
}) => {
  await search(page, "zzqx");
  const mac = await isMac(page);
  for (const key of [
    { code: "Enter", key: "Enter" },
    {
      code: "Digit2",
      key: "2",
      metaKey: mac,
      ctrlKey: !mac,
    },
  ]) {
    await pressPhysical(page, INPUT, { ...key, repeat: true });
  }
  await page.waitForTimeout(200);
  expect((await snapshot(page)).ran).toEqual([]);
  // The first press of a key still runs.
  await pressPhysical(page, INPUT, { code: "Enter", key: "Enter" });
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("zzqx") }]);
});

/** Starts composing "가" after `before` in the field, as an IME does. */
async function composeHangul(page: Page, before: string) {
  await composeSyllable(page, before, "가");
}

/** Starts composing `syllable` after `before` in the field. */
async function composeSyllable(page: Page, before: string, syllable: string) {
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
async function pressComposingEnter(page: Page) {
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

async function endComposition(page: Page) {
  await page.evaluate(() => {
    document
      .querySelector("input")
      ?.dispatchEvent(
        new CompositionEvent("compositionend", { bubbles: true, data: "가" }),
      );
  });
}

test("a composing Enter pressed before the rows never searches, even if they land first", async ({
  page,
}) => {
  await search(page, "qwz");
  await page.evaluate(() => window.__ratelpawFake?.holdSearches());
  // Pressed while the rows of "qwz" were on screen, not those of "qwz가".
  await composeHangul(page, "qwz");
  await pressComposingEnter(page);
  // The rows of "qwz가" land before the composition ends.
  await page.evaluate(() => window.__ratelpawFake?.releaseSearches());
  await expect(webRows(page).first()).toContainText("“qwz가”");
  await endComposition(page);
  await page.waitForTimeout(300);
  let after = await snapshot(page);
  expect(after.ran).toEqual([]);
  expect(after.webSearches).toEqual([]);
  // The default browser's item is selected: the next Enter searches.
  await expect(webRows(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("qwz가") }]);
  after = await snapshot(page);
  expect(after.ran).toHaveLength(1);
});

test("a composing Enter on rows already shown runs the web item once", async ({
  page,
}) => {
  await search(page, "qwz");
  await composeHangul(page, "qwz");
  // The rows of "qwz가" are on screen when the Enter is pressed.
  await expect(webRows(page).first()).toContainText("“qwz가”");
  await pressComposingEnter(page);
  await endComposition(page);
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("qwz가") }]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toHaveLength(1);
});

test.describe("in the settings", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/?view=settings");
    await expect(
      page.getByRole("heading", { name: "Web search" }),
    ).toBeVisible();
  });

  test("saves the engine", async ({ page }) => {
    const engine = page.getByLabel("Search engine");
    await expect(engine).toHaveValue("google");
    await engine.selectOption({ label: "DuckDuckGo" });
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Settings saved.")).toBeVisible();
    expect((await snapshot(page)).settings.webSearch).toEqual({
      engine: "duckDuckGo",
      customUrl: "",
    });
    await engine.selectOption({ label: "Off" });
    await page.getByRole("button", { name: "Save" }).click();
    await expect
      .poll(async () => (await snapshot(page)).settings.webSearch.engine)
      .toBe("off");
  });

  test("checks a custom URL before saving it", async ({ page }) => {
    await page
      .getByLabel("Search engine")
      .selectOption({ label: "Custom URL" });
    const url = page.getByLabel("Search URL");
    const problem = page.locator("#web-search .field-error");
    await expect(problem).toHaveText(
      "Enter a search URL with {query} where the text you type should go.",
    );
    await url.fill("https://example.com/search");
    await expect(problem).toHaveText(
      "Put {query} where the text you type should go.",
    );
    await url.fill("mailto:{query}");
    await expect(problem).toHaveText(
      "A search URL must start with http:// or https://.",
    );
    await url.fill("https://{query}.example.com/");
    await expect(problem).toHaveText(
      "{query} can't be part of the link's address (host); put it in the path or after ?.",
    );
    await page.getByRole("button", { name: "Save" }).click();
    await expect(
      page.getByText("Fix the fields marked above before saving."),
    ).toBeVisible();
    expect((await snapshot(page)).settings.webSearch.engine).toBe("google");
    await url.fill("https://example.com/search?q={query}");
    await expect(problem).toHaveCount(0);
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Settings saved.")).toBeVisible();
    expect((await snapshot(page)).settings.webSearch).toEqual({
      engine: "custom",
      customUrl: "https://example.com/search?q={query}",
    });
  });

  test("an unfinished custom URL does not block saving another engine", async ({
    page,
  }) => {
    await page
      .getByLabel("Search engine")
      .selectOption({ label: "Custom URL" });
    await page.getByLabel("Search URL").fill("https://exa");
    await page.getByLabel("Search engine").selectOption({ label: "Bing" });
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Settings saved.")).toBeVisible();
    expect((await snapshot(page)).settings.webSearch).toEqual({
      engine: "bing",
      customUrl: "https://exa",
    });
  });
});

test("a composing Enter on the default browser's item searches it, even if late files land before the commit", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.holdLateFiles());
  await composeSyllable(page, "세", "금");
  await expect(webRows(page).first()).toContainText("“세금”");
  await expect(found(page)).toHaveCount(0);
  await pressComposingEnter(page);
  // The file for the query lands between the Enter and the commit.
  await page.evaluate(() => window.__ratelpawFake?.releaseLateFiles());
  await expect(found(page)).not.toHaveCount(0);
  await endComposition(page);
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "com.apple.Safari", url: google("세금") }]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toHaveLength(1);
});

test("a composing Enter on a browser the user chose searches it, even if late files land before the commit", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelpawFake?.setFileDelay(300));
  await composeSyllable(page, "세", "금");
  await expect(webRows(page).first()).toContainText("“세금”");
  await pressPhysical(page, INPUT, {
    code: "ArrowDown",
    key: "Process",
    isComposing: true,
  });
  await expect(webRows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await pressComposingEnter(page);
  await expect(found(page)).not.toHaveCount(0);
  await endComposition(page);
  await expect
    .poll(async () => (await snapshot(page)).webSearches)
    .toEqual([{ browser: "org.mozilla.firefox", url: google("세금") }]);
  await page.waitForTimeout(300);
  expect((await snapshot(page)).ran).toHaveLength(1);
});
