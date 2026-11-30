import { describe, expect, it } from "vitest";
import { leftOutMessage } from "./leftOut";

describe("left-out script files", () => {
  it("names each file with its reason", () => {
    expect(
      leftOutMessage(
        [
          { fileName: "x.sh", reason: "unsafeFile" },
          { fileName: "y.sh", reason: "outsideFolder" },
        ],
        2,
      ),
    ).toBe(
      "2 files were left out: x.sh (chmod go-w needed), y.sh (links outside the folder).",
    );
  });

  it("counts the files past those named", () => {
    const named = Array.from({ length: 50 }, (_, index) => ({
      fileName: `f${index}.sh`,
      reason: "unsafeFile" as const,
    }));
    const message = leftOutMessage(named, 57);
    expect(message.startsWith("57 files were left out: f0.sh")).toBe(true);
    expect(message.endsWith(", and 7 more.")).toBe(true);
  });

  it("spells out characters that would disguise a name", () => {
    expect(
      leftOutMessage([{ fileName: "a‮hs.txt", reason: "unsafeFile" }], 1),
    ).toBe("1 files were left out: a\\u{202e}hs.txt (chmod go-w needed).");
  });
});
