import { describe, expect, it } from "vitest";
import {
  buildQuicklinkUrl,
  checkedUrl,
  MAX_QUICKLINK_URL,
  ENGINE_TEMPLATES,
  needsQuery,
  templateProblem,
  webTemplateProblem,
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

// The same cases as `web_search.rs`.
describe("web search engines", () => {
  it("build each engine's URL with the quicklink encoder", () => {
    expect(buildQuicklinkUrl(ENGINE_TEMPLATES.google, "한글 rust")).toBe(
      "https://www.google.com/search?q=%ED%95%9C%EA%B8%80%20rust",
    );
    expect(buildQuicklinkUrl(ENGINE_TEMPLATES.naver, "한글 rust")).toBe(
      "https://search.naver.com/search.naver?query=%ED%95%9C%EA%B8%80%20rust",
    );
    expect(buildQuicklinkUrl(ENGINE_TEMPLATES.duckDuckGo, "한글 rust")).toBe(
      "https://duckduckgo.com/?q=%ED%95%9C%EA%B8%80%20rust",
    );
    expect(buildQuicklinkUrl(ENGINE_TEMPLATES.bing, "한글 rust")).toBe(
      "https://www.bing.com/search?q=%ED%95%9C%EA%B8%80%20rust",
    );
    for (const [query, encoded] of [
      ["a & b", "a%20%26%20b"],
      ["c#", "c%23"],
      ["a/b", "a%2Fb"],
      ["🦡 ratel", "%F0%9F%A6%A1%20ratel"],
      ["q=1&r=2", "q%3D1%26r%3D2"],
      ["50%", "50%25"],
    ] as const)
      expect(buildQuicklinkUrl(ENGINE_TEMPLATES.google, query)).toBe(
        `https://www.google.com/search?q=${encoded}`,
      );
  });

  it("hold a custom URL to the quicklink rules, web links with {query} only", () => {
    for (const ok of [
      "https://example.com/search?q={query}",
      "HTTP://example.com/{query}",
      "https://example.com/#{query}",
    ])
      expect(webTemplateProblem(ok)).toBeNull();
    expect(webTemplateProblem("")).toBe("empty");
    expect(webTemplateProblem("https://example.com/search")).toBe("query");
    expect(webTemplateProblem("mailto:{query}")).toBe("scheme");
    expect(webTemplateProblem("javascript:alert({query})")).toBe("scheme");
    expect(webTemplateProblem("file:///{query}")).toBe("scheme");
    expect(webTemplateProblem("https://{query}.example.com/")).toBe("host");
    expect(webTemplateProblem("https://example.com{query}")).toBe("host");
    expect(webTemplateProblem("https://user:{query}@example.com/")).toBe(
      "host",
    );
    expect(webTemplateProblem("https://example.com/?q={query} x")).toBe(
      "spaces",
    );
    expect(
      webTemplateProblem(
        `https://example.com/?q={query}${"a".repeat(MAX_QUICKLINK_URL)}`,
      ),
    ).toBe("length");
  });
});
