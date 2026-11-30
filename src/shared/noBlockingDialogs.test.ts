import { describe, expect, it } from "vitest";

/**
 * The dialog plugin's script replaces `window.alert`, `confirm` and
 * `prompt` with its own async versions, so a call would not block or
 * answer as written. The UI asks in place instead (see `ClearHistory`).
 */
const sources = import.meta.glob<string>("/src/**/*.{ts,tsx}", {
  query: "?raw",
  import: "default",
  eager: true,
});

const BLOCKING_DIALOG =
  /(?<![\w$.])(?:(?:window|globalThis|self)\s*\.\s*)?(?:alert|confirm|prompt)\s*\(|\b(?:window|globalThis|self)\s*\[\s*["'`](?:alert|confirm|prompt)["'`]\s*\]/;

describe("source code", () => {
  it("is checked at all", () => {
    expect(Object.keys(sources).length).toBeGreaterThan(20);
  });

  it("never calls alert, confirm or prompt outside tests", () => {
    const offenders = Object.entries(sources)
      // Tests may name the functions (quicklink tests use `javascript:alert(1)`).
      .filter(([path]) => !/\.test\.tsx?$/.test(path))
      .filter(([, text]) => BLOCKING_DIALOG.test(text))
      .map(([path]) => path);
    expect(offenders).toEqual([]);
  });

  it("recognizes the calls it forbids", () => {
    for (const call of [
      "window.confirm('x')",
      "confirm('x')",
      "if (prompt('name'))",
      "globalThis.alert(1)",
      'window["confirm"]("x")',
    ])
      expect(BLOCKING_DIALOG.test(call), call).toBe(true);
    for (const fine of [
      "t('settings.clipboard.confirmClear')",
      "const confirming = true",
      "onConfirm()",
      "props.confirm()",
    ])
      expect(BLOCKING_DIALOG.test(fine), fine).toBe(false);
  });
});
