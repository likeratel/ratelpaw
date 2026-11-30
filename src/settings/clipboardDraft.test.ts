import { describe, expect, it } from "vitest";
import { MAX_EXCLUDED_APPS } from "../bridge/types";
import { addExcludedApp, wholeNumberIn } from "./clipboardDraft";

describe("retention fields", () => {
  const days = { min: 1, max: 365 };

  it("accepts whole numbers in range", () => {
    expect(wholeNumberIn("30", days)).toBe(30);
    expect(wholeNumberIn(" 365 ", days)).toBe(365);
    expect(wholeNumberIn("1", days)).toBe(1);
  });

  it.each([
    "",
    "0",
    "366",
    "-1",
    "+5",
    "1.5",
    "30.0",
    ".5",
    "1e2",
    "3E1",
    "0x1e",
    "abc",
    "30일",
    "٣٠",
  ])("refuses %j", (text) => {
    expect(wholeNumberIn(text, days)).toBeNull();
  });
});

describe("excluded apps", () => {
  it("adds a trimmed identifier at the end", () => {
    expect(addExcludedApp(["a.b"], "  com.example.Vault ")).toEqual({
      apps: ["a.b", "com.example.Vault"],
    });
  });

  it("refuses duplicates in any case, blanks and control characters", () => {
    expect(addExcludedApp(["Vault.exe"], "vault.EXE")).toEqual({
      problem: "settings.clipboard.excludedProblem.duplicate",
      app: "vault.EXE",
    });
    expect(addExcludedApp([], "   ")).toMatchObject({
      problem: "settings.clipboard.excludedProblem.invalid",
    });
    expect(addExcludedApp([], "a\u0007b")).toMatchObject({
      problem: "settings.clipboard.excludedProblem.invalid",
    });
    expect(addExcludedApp([], "a".repeat(256))).toMatchObject({
      problem: "settings.clipboard.excludedProblem.invalid",
    });
    // 255 emoji are 255 characters, as the core counts them.
    expect(addExcludedApp([], "😀".repeat(255))).toHaveProperty("apps");
  });

  it("stops at the core's limit", () => {
    const full = Array.from({ length: MAX_EXCLUDED_APPS }, (_, i) => `a${i}`);
    expect(addExcludedApp(full, "one.more")).toMatchObject({
      problem: "settings.clipboard.excludedProblem.full",
    });
  });
});
