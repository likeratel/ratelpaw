import { describe, expect, it } from "vitest";
import { formatCopiedAt, textTitle } from "./format";

const NOW = Date.UTC(2026, 10, 30, 12, 0, 0);
const MINUTE = 60_000;

describe("clipboard formatting", () => {
  it("says how long ago an item was copied", () => {
    expect(formatCopiedAt(NOW - 10_000, NOW, "en")).toBe("now");
    expect(formatCopiedAt(NOW - 5 * MINUTE, NOW, "en")).toBe("5 minutes ago");
    expect(formatCopiedAt(NOW - 3 * 60 * MINUTE, NOW, "en")).toBe(
      "3 hours ago",
    );
    expect(formatCopiedAt(NOW - 2 * 24 * 60 * MINUTE, NOW, "en")).toBe(
      "2 days ago",
    );
    expect(formatCopiedAt(NOW - 5 * MINUTE, NOW, "ko")).toBe("5분 전");
    // A clock that went backwards is not "in 5 minutes".
    expect(formatCopiedAt(NOW + 5 * MINUTE, NOW, "en")).toBe("now");
  });

  it("titles text by its first non-blank line", () => {
    expect(textTitle("\n\n  hello   world \nsecond")).toBe("hello world");
    expect(textTitle("one\r\ntwo")).toBe("one");
    expect(textTitle("   ")).toBe("");
    expect(Array.from(textTitle("가".repeat(500)))).toHaveLength(200);
  });
});
