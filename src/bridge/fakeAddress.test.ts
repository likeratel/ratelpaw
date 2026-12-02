import { describe, expect, it } from "vitest";
import cases from "../../src-tauri/src/launcher/address-cases.json";
import { FAKE_TLD_COUNT, fakeAddress } from "./fakeAddress";

function shown(text: string): string | null {
  return fakeAddress(text)?.shown ?? null;
}

describe("fakeAddress", () => {
  it("reads the whole IANA list", () => {
    expect(FAKE_TLD_COUNT).toBe(1435);
  });

  // The table the core is tested against too (`launcher/address.rs`).
  it.each(cases)(
    "answers $input like the core",
    ({ input, shown: expected }) => {
      expect(shown(input)).toBe(expected);
    },
  );

  it("gives domains under a known TLD https", () => {
    expect(shown("bbstudio.cc")).toBe("https://bbstudio.cc");
    expect(fakeAddress("bbstudio.cc")?.url).toBe("https://bbstudio.cc/");
    expect(shown("naver.com")).toBe("https://naver.com");
    expect(shown("docs.github.com/pulls")).toBe(
      "https://docs.github.com/pulls",
    );
    expect(shown("example.co.kr?q=1")).toBe("https://example.co.kr/?q=1");
    expect(shown("my-site.dev:8443/a")).toBe("https://my-site.dev:8443/a");
    expect(shown("BBSTUDIO.CC")).toBe("https://bbstudio.cc");
    expect(shown("bbstudio.cc/")).toBe("https://bbstudio.cc/");
  });

  it("takes ports 1 to 65535", () => {
    expect(shown("example.com:1")).toBe("https://example.com:1");
    expect(shown("example.com:65535")).toBe("https://example.com:65535");
    for (const text of ["example.com:0", "example.com:65536", "example.com:"])
      expect(shown(text), text).toBeNull();
  });

  it("gives localhost and local addresses http", () => {
    expect(shown("localhost:3000")).toBe("http://localhost:3000");
    expect(shown("192.168.0.1")).toBe("http://192.168.0.1");
    expect(shown("192.168.0.1:8080")).toBe("http://192.168.0.1:8080");
    expect(shown("100.64.0.1")).toBe("http://100.64.0.1");
    expect(shown("8.8.8.8")).toBe("https://8.8.8.8");
  });

  it("takes http and https as typed", () => {
    expect(shown("https://bbstudio.cc")).toBe("https://bbstudio.cc");
    expect(shown("HTTPS://BBSTUDIO.CC/A")).toBe("https://bbstudio.cc/A");
    expect(shown("http://intranet")).toBe("http://intranet");
    expect(shown("https://node.js")).toBe("https://node.js");
    for (const text of [
      "https://",
      "http://user@example.com",
      "https://example.com:0",
    ])
      expect(shown(text), text).toBeNull();
  });

  it("converts international domains to ASCII", () => {
    expect(shown("네이버.한국")).toBe("https://xn--950bt9s8xi.xn--3e0b707e");
    expect(shown("네이버.없음")).toBeNull();
  });

  it("refuses what is not an address", () => {
    for (const text of [
      "file.txt",
      "node.js",
      "bbstudio",
      "3.14",
      "1.2.3",
      "256.1.1.1",
      "192.168.0.01",
      "bbstudio.cc and more",
      "mailto:someone@example.com",
      "ftp://example.com",
      "user@example.com",
      "-bad.com",
      "bad-.com",
      "a..com",
      "example.com.",
      `${"a".repeat(64)}.com`,
      "1+1",
      "",
    ])
      expect(shown(text), text).toBeNull();
    expect(shown(`${"a".repeat(63)}.com`)).toBe(
      `https://${"a".repeat(63)}.com`,
    );
  });
});
