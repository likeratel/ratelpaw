import { describe, expect, it } from "vitest";
import {
  buildQuicklinkUrl,
  checkedUrl,
  MAX_QUICKLINK_URL,
  needsQuery,
  templateProblem,
} from "./quicklink";

// The same cases as `quicklink.rs`, so the UI and the core agree.
describe("quicklinks", () => {
  it("encodes the query as a URL component", () => {
    const template = "https://www.google.com/search?q={query}";
    expect(buildQuicklinkUrl(template, "rust & 한글")).toBe(
      "https://www.google.com/search?q=rust%20%26%20%ED%95%9C%EA%B8%80",
    );
    // encodeURIComponent keeps ', but the URL parser escapes it in a query.
    expect(buildQuicklinkUrl(template, "-_.!~*'()")).toBe(
      "https://www.google.com/search?q=-_.!~*%27()",
    );
    expect(
      buildQuicklinkUrl("https://example.com/{query}/x?q={query}", "a/b"),
    ).toBe("https://example.com/a%2Fb/x?q=a%2Fb");
    expect(buildQuicklinkUrl(template, "javascript:alert(1)")).toBe(
      "https://www.google.com/search?q=javascript%3Aalert(1)",
    );
    expect(buildQuicklinkUrl("mailto:{query}", "me@example.com")).toBe(
      "mailto:me%40example.com",
    );
    expect(buildQuicklinkUrl(template, "\ud800")).toBeNull();
  });

  it("opens a template without a placeholder as it is", () => {
    expect(needsQuery("https://github.com")).toBe(false);
    expect(buildQuicklinkUrl("https://github.com/notifications", null)).toBe(
      "https://github.com/notifications",
    );
  });

  it("allows only http, https and mailto", () => {
    for (const ok of [
      "https://www.google.com/search?q={query}",
      "HTTP://example.com",
      "mailto:someone@example.com?subject={query}",
    ])
      expect(templateProblem(ok)).toBeNull();
    for (const [refused, problem] of [
      ["javascript:alert({query})", "scheme"],
      ["file:///etc/passwd", "scheme"],
      ["ms-settings:privacy", "scheme"],
      ["vscode://file/{query}", "scheme"],
      ["{query}", "scheme"],
      ["https:example.com", "scheme"],
      ["https://", "invalid"],
      ["https://exa mple.com", "spaces"],
      ["", "length"],
      [`https://example.com/${"a".repeat(MAX_QUICKLINK_URL)}`, "length"],
    ] as const)
      expect(templateProblem(refused)).toBe(problem);
    expect(checkedUrl("file:///tmp/x")).toBeNull();
    expect(buildQuicklinkUrl("javascript:alert(1)", null)).toBeNull();
  });

  it("never lets the query choose the host", () => {
    for (const template of [
      "https://{query}.example.com",
      "https://{query}",
      "https://example.com{query}",
      "https://example.com:{query}/",
      "https://{query}@example.com/",
      "https://user:{query}@example.com/",
      "HTTPS://EXAMPLE.COM{query}",
    ])
      expect(templateProblem(template), template).toBe("host");
    for (const template of [
      "https://example.com/{query}",
      "https://example.com?{query}",
      "https://example.com#{query}",
      "https://example.com\\{query}",
      "mailto:{query}",
    ])
      expect(templateProblem(template), template).toBeNull();
    expect(buildQuicklinkUrl("https://example.com/{query}", "//evil.com")).toBe(
      "https://example.com/%2F%2Fevil.com",
    );
  });

  it("refuses a dot query only in the path", () => {
    const path = "https://example.com/docs/{query}";
    for (const dots of [".", ".."]) {
      expect(buildQuicklinkUrl(path, dots)).toBeNull();
      expect(
        buildQuicklinkUrl("https://example.com/?q={query}", dots),
      ).not.toBeNull();
    }
    expect(buildQuicklinkUrl(path, "...")).toBe("https://example.com/docs/...");
    // A mail address is not a path: `.` stays as it is.
    expect(buildQuicklinkUrl("mailto:{query}", ".")).toBe("mailto:.");
    expect(buildQuicklinkUrl(path, "%2e%2e")).toBe(
      "https://example.com/docs/%252e%252e",
    );
  });
});
