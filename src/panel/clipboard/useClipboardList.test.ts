import { describe, expect, it } from "vitest";
import {
  INITIAL_CLIPBOARD_LIST,
  isClipboardFresh,
  type ClipboardListState,
} from "./clipboardListState";

const answered: ClipboardListState = {
  ...INITIAL_CLIPBOARD_LIST,
  answered: "abc",
  answeredRevision: 2,
};

describe("isClipboardFresh", () => {
  it("accepts rows answering this query as of the latest reload", () => {
    expect(isClipboardFresh(answered, "abc", 2)).toBe(true);
  });

  it("rejects rows from before a reload", () => {
    expect(isClipboardFresh(answered, "abc", 3)).toBe(false);
  });

  it("rejects rows for another query, no answer yet, or a failed list", () => {
    expect(isClipboardFresh(answered, "ab", 2)).toBe(false);
    expect(isClipboardFresh(INITIAL_CLIPBOARD_LIST, "", 0)).toBe(false);
    expect(isClipboardFresh({ ...answered, error: "broken" }, "abc", 2)).toBe(
      false,
    );
  });
});
