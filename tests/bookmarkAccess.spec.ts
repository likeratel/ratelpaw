import { expect, test, type Page } from "@playwright/test";
import { found, snapshot, webRows } from "./helpers";

/** The bookmark access notice's window size (`permission_window`). */
const NOTICE_SIZE = { width: 420, height: 280 };

/** The panel while macOS refuses the bookmark files. */
async function openBlockedPanel(page: Page): Promise<void> {
  await page.goto("/?view=panel&fake-bookmarks-blocked");
  await expect(page.getByRole("option").first()).toBeVisible();
}

/** The bookmark access notice as the core opens it, before access is allowed. */
async function openNotice(page: Page): Promise<void> {
  await page.setViewportSize(NOTICE_SIZE);
  await page.goto("/?view=permission&kind=bookmarks&fake-bookmarks-blocked");
  await expect(
    page.getByRole("heading", {
      name: "Allow RatelPaw to read browser bookmarks",
    }),
  ).toBeVisible();
}

const accessRow = (page: Page) =>
  page.locator('[role="option"][data-kind="bookmark"]', {
    hasText: "Allow bookmark access",
  });

test.describe("the panel while bookmark access is blocked", () => {
  test("offers Allow bookmark access under Bookmarks, which opens the notice", async ({
    page,
  }) => {
    await openBlockedPanel(page);
    await page.keyboard.type("bookmark");
    await expect(accessRow(page)).toBeVisible();
    await expect(accessRow(page)).toContainText(
      "Turn on Full Disk Access so RatelPaw can read browser bookmarks",
    );
    await expect(
      page.locator('.panel-section[data-kind="bookmark"]'),
    ).toHaveText("Bookmarks");
    await accessRow(page).click();
    await expect
      .poll(async () => (await snapshot(page)).bookmarkNotices)
      .toBe(1);
    const after = await snapshot(page);
    expect(after.hidden).toBe(1);
    expect(after.bookmarksOpened).toEqual([]);
  });

  test("shows no bookmarks, and the row only when asked for", async ({
    page,
  }) => {
    await openBlockedPanel(page);
    await page.keyboard.type("pull");
    // The answer for "pull" is in: its web search items.
    await expect(webRows(page).first()).toContainText("pull");
    await expect(found(page)).toHaveCount(0);
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("권한");
    await expect(accessRow(page)).toBeVisible();
  });

  test("is not offered while access is allowed", async ({ page }) => {
    await page.goto("/?view=panel");
    await expect(page.getByRole("option").first()).toBeVisible();
    await page.keyboard.type("bookmark");
    await expect(page.getByRole("option").first()).toBeVisible();
    await expect(accessRow(page)).toHaveCount(0);
  });
});

test.describe("the bookmark access notice", () => {
  test("says why and how to allow reading bookmarks", async ({ page }) => {
    await openNotice(page);
    await expect(
      page.getByText(/Privacy & Security › Full Disk Access/),
    ).toBeVisible();
    await expect(
      page.getByText(
        "RatelPaw reads only the bookmark files and never sends them anywhere.",
        { exact: false },
      ),
    ).toBeVisible();
    await expect(
      page.getByText(
        "If RatelPaw is already on the list but still can't, remove it with − and add the RatelPaw app again with + (needed after installing a new build).",
      ),
    ).toBeVisible();
    const open = page.getByRole("button", { name: "Open System Settings" });
    await expect(open).toBeFocused();
    // Everything fits the window.
    await expect(open).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole("button", { name: "Close" })).toBeInViewport({
      ratio: 1,
    });
    await expect(
      page.getByRole("button", { name: "Restart RatelPaw" }),
    ).toHaveCount(0);
    await open.click();
    await expect
      .poll(async () => (await snapshot(page)).fullDiskAccessRequests)
      .toBe(1);
    const after = await snapshot(page);
    // Only the bookmark notice's commands were used.
    expect(after.permissionRequests).toBe(0);
    expect(after.permissionWindowCloses).toBe(0);
  });

  test("checks every second, then says Allowed and closes once allowed", async ({
    page,
  }) => {
    await openNotice(page);
    await expect
      .poll(async () => (await snapshot(page)).bookmarkAccessChecks, {
        timeout: 4000,
      })
      .toBeGreaterThanOrEqual(3);
    expect((await snapshot(page)).accessibilityChecks).toBe(0);
    await expect(page.getByRole("status")).toHaveCount(0);

    await page.evaluate(() =>
      window.__ratelpawFake?.setBookmarkAccessBlocked(false),
    );
    await expect(page.getByRole("status")).toHaveText(
      "Allowed. You can search bookmarks now.",
    );
    await expect(
      page.getByRole("button", { name: "Open System Settings" }),
    ).toHaveCount(0);
    const checks = (await snapshot(page)).bookmarkAccessChecks;
    expect((await snapshot(page)).permissionWindowCloses).toBe(0);
    await expect
      .poll(async () => (await snapshot(page)).permissionWindowCloses, {
        timeout: 4000,
      })
      .toBe(1);
    expect((await snapshot(page)).bookmarkAccessChecks).toBe(checks);
  });

  test("offers Restart RatelPaw after 10 seconds still refused", async ({
    page,
  }) => {
    await page.clock.install();
    await openNotice(page);
    const restart = page.getByRole("button", { name: "Restart RatelPaw" });
    await page.clock.fastForward(9_000);
    await expect(restart).toHaveCount(0);
    await page.clock.fastForward(1_500);
    await expect(restart).toBeVisible();
    await expect(restart).toBeInViewport({ ratio: 1 });
    await expect(
      page.getByRole("button", { name: "Open System Settings" }),
    ).toBeInViewport({ ratio: 1 });
    await restart.click();
    await expect.poll(async () => (await snapshot(page)).restarts).toBe(1);
  });

  test("in Korean, three buttons and an error still fit the window", async ({
    page,
  }) => {
    await page.clock.install();
    await openNotice(page);
    await page.evaluate(() => window.__ratelpawFake?.setLanguage("ko"));
    await expect(
      page.getByRole("heading", {
        name: "RatelPaw가 브라우저 북마크를 읽도록 허용해 주세요",
      }),
    ).toBeVisible();
    await page.clock.fastForward(10_500);
    const restart = page.getByRole("button", { name: "RatelPaw 다시 시작" });
    await expect(restart).toBeVisible();
    await page.evaluate(() =>
      window.__ratelpawFake?.failNextFullDiskAccessSettings(
        "open_failed",
        "System Settings could not be opened.",
      ),
    );
    const open = page.getByRole("button", { name: "시스템 설정 열기" });
    await open.click();
    const alert = page.getByRole("alert");
    await expect(alert).toContainText("시스템 설정을 열지 못했습니다.");
    for (const item of [
      page.getByRole("heading"),
      page.getByText(/전체 디스크 접근 권한에서 켠 앱만/),
      page.getByText(/−로 지운 뒤/),
      alert,
      restart,
      open,
      page.getByRole("button", { name: "닫기" }),
    ]) {
      await expect(item).toBeInViewport({ ratio: 1 });
    }
    // Nothing is cut off below the window either.
    const overflow = await page.evaluate(
      () => document.documentElement.scrollHeight - window.innerHeight,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test("follows the app's language", async ({ page }) => {
    await openNotice(page);
    await page.evaluate(() => window.__ratelpawFake?.setLanguage("ko"));
    await expect(
      page.getByRole("heading", {
        name: "RatelPaw가 브라우저 북마크를 읽도록 허용해 주세요",
      }),
    ).toBeVisible();
    await expect(
      page.getByText(/전체 디스크 접근 권한에서 켠 앱만/),
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: "시스템 설정 열기" }),
    ).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole("button", { name: "닫기" })).toBeVisible();
    await page.evaluate(() =>
      window.__ratelpawFake?.setBookmarkAccessBlocked(false),
    );
    await expect(page.getByRole("status")).toHaveText(
      "허용되었습니다. 이제 북마크를 검색할 수 있습니다.",
    );
  });
});
