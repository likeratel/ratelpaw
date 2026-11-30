import { describe, expect, it } from "vitest";
import { displayName } from "./displayName";

describe("displayName", () => {
  it("keeps ordinary names as they are", () => {
    expect(displayName("백업 스크립트.sh")).toBe("백업 스크립트.sh");
    expect(displayName("emoji 😀.sh")).toBe("emoji 😀.sh");
  });

  it("spells out control characters and bidi marks", () => {
    expect(displayName("report\u202ehs.txt")).toBe("report\\u{202e}hs.txt");
    expect(displayName("a\nb\tc")).toBe("a\\u{000a}b\\u{0009}c");
    expect(displayName("\u2066x\u2069\u200f\u061c\u0085")).toBe(
      "\\u{2066}x\\u{2069}\\u{200f}\\u{061c}\\u{0085}",
    );
  });

  it("spells out separators, zero-width and tag characters", () => {
    expect(displayName("a\u2028b\u2029c")).toBe("a\\u{2028}b\\u{2029}c");
    expect(displayName("zero\u200bwidth\ufeff")).toBe(
      "zero\\u{200b}width\\u{feff}",
    );
    expect(displayName("tag\u{e0041}\u{e007f}")).toBe(
      "tag\\u{e0041}\\u{e007f}",
    );
    expect(displayName("soft\u00adhyphen")).toBe("soft\\u{00ad}hyphen");
  });

  it("covers exactly Unicode's Cc, Cf, Zl and Zp", () => {
    const category = /^[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]$/u;
    const mismatches: string[] = [];
    for (let code = 0; code <= 0x10ffff; code += 1) {
      if (code >= 0xd800 && code <= 0xdfff) continue;
      const character = String.fromCodePoint(code);
      const escaped = displayName(character) !== character;
      if (escaped !== category.test(character))
        mismatches.push(code.toString(16));
    }
    expect(mismatches).toEqual([]);
  });
});
