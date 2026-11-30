import { expect, test, type Page } from "@playwright/test";
import { openPanel, snapshot } from "./helpers";

const INPUT = "input[role=combobox]";

test.beforeEach(async ({ page }) => {
  // Records copies instead of touching the system clipboard.
  await page.addInitScript(() => {
    const copied: string[] = [];
    Object.defineProperty(window, "__copied", { value: copied });
    Object.defineProperty(navigator, "clipboard", {
      value: {
        writeText: async (text: string) => {
          copied.push(text);
        },
      },
    });
  });
  await openPanel(page);
});

async function search(page: Page, query: string): Promise<void> {
  await page.locator(INPUT).fill(query);
  await expect(page.getByRole("option").first()).toBeVisible();
}

test("scripts are found by title and keyword", async ({ page }) => {
  // Not listed for an empty query.
  await expect(page.getByRole("option")).not.toContainText([/Say Hello/]);
  await search(page, "say hello");
  const row = page.getByRole("option", { name: /Say Hello/ });
  await expect(row).toContainText("Greets someone");
  await expect(row).toContainText("Script");
  await search(page, "인사");
  await expect(page.getByRole("option")).toHaveText([/Say Hello/]);
});

test("Tab types a script's argument and Enter shows its output", async ({
  page,
}) => {
  await search(page, "say hello");
  await expect(page.getByText("⇥")).toBeVisible();
  await page.keyboard.press("Tab");
  const input = page.getByRole("combobox", { name: "Argument for Say Hello" });
  await expect(input).toBeFocused();
  await expect(input).toHaveAttribute("placeholder", "Name");
  await expect(input).toHaveValue("");
  await page.keyboard.type("Ada");
  await page.keyboard.press("Enter");

  const output = page.getByRole("region", { name: "Output of Say Hello" });
  await expect(output).toContainText("Hello, Ada!");
  await expect(output.getByRole("status")).toHaveText("Exit code 0");
  expect((await snapshot(page)).scriptRuns).toEqual([
    { id: "script:say-hello.sh", argument: "Ada" },
  ]);
  // Back in the search field, with the query as it was.
  await expect(page.getByRole("combobox", { name: "Search" })).toHaveValue(
    "say hello",
  );

  await output.getByRole("button", { name: "Copy output" }).click();
  await expect(page.getByRole("status").last()).toHaveText("Output copied.");
  expect(
    await page.evaluate(
      () => (window as unknown as { __copied: string[] }).__copied,
    ),
  ).toEqual(["Hello, Ada!\n"]);

  // Esc goes back to the results, not out of the panel.
  await page.keyboard.press("Escape");
  await expect(output).toHaveCount(0);
  await expect(page.getByRole("option", { name: /Say Hello/ })).toBeVisible();
  expect((await snapshot(page)).hidden).toBe(0);
});

test("the argument field is left with Esc or Backspace", async ({ page }) => {
  await search(page, "say hello");
  await page.keyboard.press("Tab");
  const argument = page.getByRole("combobox", {
    name: "Argument for Say Hello",
  });
  await expect(argument).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("combobox", { name: "Search" })).toHaveValue(
    "say hello",
  );
  await page.keyboard.press("Tab");
  await expect(argument).toBeVisible();
  await page.keyboard.press("Backspace");
  await expect(page.getByRole("combobox", { name: "Search" })).toBeVisible();
  expect((await snapshot(page)).hidden).toBe(0);
});

test("Enter runs a script without its optional argument", async ({ page }) => {
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toContainText("Hello, world!");
  expect((await snapshot(page)).scriptRuns).toEqual([
    { id: "script:say-hello.sh", argument: null },
  ]);
});

test("a failed output script shows its output and exit code", async ({
  page,
}) => {
  await search(page, "disk usage");
  await page.keyboard.press("Enter");
  const output = page.getByRole("region", { name: "Output of Disk Usage" });
  await expect(output).toContainText("No such file");
  await expect(output.getByRole("status")).toHaveText("Exit code 1");
});

test("an output script that ran out of time says so", async ({ page }) => {
  await search(page, "nightly build");
  await page.keyboard.press("Enter");
  const output = page.getByRole("region", { name: "Output of Nightly Build" });
  await expect(output.getByRole("status")).toHaveText(
    "Stopped after 10 seconds",
  );
  await expect(output).toContainText("step 2");
});

test("a silent script closes the panel when it succeeds", async ({ page }) => {
  await search(page, "clean downloads");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await snapshot(page)).hidden).toBe(1);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a silent script's failure and timeout keep the panel open", async ({
  page,
}) => {
  await search(page, "deploy site");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(
    "“Deploy Site” failed with exit code 2.",
  );
  await search(page, "backup photos");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(
    "“Backup Photos” was stopped after 30 seconds.",
  );
  expect((await snapshot(page)).hidden).toBe(0);
});

test("a script that isn't executable says how to fix it", async ({ page }) => {
  await search(page, "draft script");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("chmod +x");
});

test("a running script is shown and can't be started twice", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setScriptDelay(800));
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Running “Say Hello”…")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(
    "“Say Hello” is still running.",
  );
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toBeVisible();
  await expect(page.getByText("Running “Say Hello”…")).toHaveCount(0);
});

test("output that came back while the panel was closed shows at the next opening", async ({
  page,
}) => {
  await page.evaluate(() =>
    window.__ratelrunFake?.closePanelDuringNextScript(),
  );
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).scriptRuns.length)
    .toBe(1);
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toHaveCount(0);
  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown());
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toContainText("Hello, world!");
});

test("a silent failure while the panel was closed is told at the next opening", async ({
  page,
}) => {
  await page.evaluate(() =>
    window.__ratelrunFake?.closePanelDuringNextScript(),
  );
  await search(page, "deploy site");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).scriptRuns.length)
    .toBe(1);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown());
  await expect(page.getByRole("alert")).toHaveText(
    "The last script didn't succeed: “Deploy Site” failed with exit code 2.",
  );
});

test("Enter in the output view goes back to the results without running again", async ({
  page,
}) => {
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  const output = page.getByRole("region", { name: "Output of Say Hello" });
  await expect(output).toContainText("Hello, world!");
  await expect(page.locator(".panel-hints")).toContainText("↵ esc Back");
  // The hidden results do not react.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press(
    (await page.evaluate(() => /Mac/i.test(navigator.userAgent)))
      ? "Meta+1"
      : "Control+1",
  );
  await expect(output).toBeVisible();
  // Past the guard for a double press of the Enter that ran it.
  await page.waitForTimeout(350);
  await page.keyboard.press("Enter");
  await expect(output).toHaveCount(0);
  await expect(page.getByRole("option", { name: /Say Hello/ })).toBeVisible();
  const { scriptRuns, hidden } = await snapshot(page);
  expect(scriptRuns).toHaveLength(1);
  expect(hidden).toBe(0);
});

test("Tab moves the focus unless the row takes an argument", async ({
  page,
}) => {
  await search(page, "disk usage");
  const input = page.getByRole("combobox", { name: "Search" });
  await page.keyboard.press("Tab");
  await expect(input).not.toBeFocused();
  await input.focus();
  // In the output view Tab reaches the Copy button.
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Copy output" })).toBeFocused();
});

test("the argument row shows what is typed, and an empty one is no argument", async ({
  page,
}) => {
  await search(page, "say hello");
  await page.keyboard.press("Tab");
  await page.keyboard.type("Grace");
  await expect(page.getByRole("option", { name: /Say Hello/ })).toContainText(
    "Grace",
  );
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toContainText("Hello, world!");
  expect((await snapshot(page)).scriptRuns).toEqual([
    { id: "script:say-hello.sh", argument: null },
  ]);
});

test("output does not take over while another argument is typed", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setScriptDelay(500));
  await search(page, "disk usage");
  await page.keyboard.press("Enter");
  await search(page, "say hello");
  await page.keyboard.press("Tab");
  const argument = page.getByRole("combobox", {
    name: "Argument for Say Hello",
  });
  await page.keyboard.type("Ada");
  await expect(page.getByText("Running “Disk Usage”…")).toHaveCount(0);
  await expect(argument).toHaveValue("Ada");
  await expect(
    page.getByRole("region", { name: "Output of Disk Usage" }),
  ).toHaveCount(0);
  // Leaving the argument shows the output that waited.
  await page.keyboard.press("Escape");
  await expect(
    page.getByRole("region", { name: "Output of Disk Usage" }),
  ).toContainText("No such file");
});

test("outputs that waited are shown one at a time, also after clipboard history", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setScriptDelay(400));
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  await search(page, "disk usage");
  await page.keyboard.press("Enter");
  await page.evaluate(() =>
    window.__ratelrunFake?.emitPanelModeRequested("clipboard"),
  );
  await expect
    .poll(async () => (await snapshot(page)).scriptRuns.length)
    .toBe(2);
  await page.evaluate(() =>
    window.__ratelrunFake?.emitPanelModeRequested("launcher"),
  );
  await expect(
    page.getByRole("region", { name: "Output of Say Hello" }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(
    page.getByRole("region", { name: "Output of Disk Usage" }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("region")).toHaveCount(0);
});

test("a quick second Enter does not close the output it produced", async ({
  page,
}) => {
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  const output = page.getByRole("region", { name: "Output of Say Hello" });
  await expect(output).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(output).toBeVisible();
  expect((await snapshot(page)).scriptRuns).toHaveLength(1);
});

test("an output that waited closes with the first Enter", async ({ page }) => {
  await page.evaluate(() =>
    window.__ratelrunFake?.closePanelDuringNextScript(),
  );
  await search(page, "say hello");
  await page.keyboard.press("Enter");
  await expect
    .poll(async () => (await snapshot(page)).scriptRuns.length)
    .toBe(1);
  await page.evaluate(() => window.__ratelrunFake?.emitPanelShown());
  const output = page.getByRole("region", { name: "Output of Say Hello" });
  await expect(output).toBeVisible();
  // No Enter of the run can follow output shown at a later opening, so the
  // guard against a double press does not apply.
  await page.keyboard.press("Enter");
  await expect(output).toHaveCount(0);
});

test("Tab while the rows load waits for them and types the argument", async ({
  page,
}) => {
  await page.evaluate(() => window.__ratelrunFake?.setSearchDelay(300));
  await page.locator(INPUT).fill("say hello");
  await page.keyboard.press("Tab");
  await expect(
    page.getByRole("combobox", { name: "Argument for Say Hello" }),
  ).toBeFocused();
});
