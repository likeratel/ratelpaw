import { describe, expect, it } from "vitest";
import type { Quicklink } from "../bridge/types";
import { draftOf, draftQuicklink } from "./quicklinkDraft";

const google: Quicklink = {
  id: "google",
  name: "Google",
  url: "https://www.google.com/search?q={query}",
  keyword: "g",
};

describe("adding a quicklink", () => {
  it("trims the fields and leaves out an empty keyword", () => {
    expect(
      draftQuicklink(
        { name: " GitHub ", url: " https://github.com ", keyword: " " },
        [google],
        "new",
      ),
    ).toEqual({
      link: { id: "new", name: "GitHub", url: "https://github.com" },
    });
  });

  it("refuses other schemes, bad names and taken keywords", () => {
    const add = (name: string, url: string, keyword = "") =>
      draftQuicklink({ name, url, keyword }, [google], "new");
    expect(add("Run", "javascript:alert(1)")).toEqual({
      problem: "settings.quicklinks.problem.scheme",
    });
    expect(add("Files", "file:///Users")).toEqual({
      problem: "settings.quicklinks.problem.scheme",
    });
    expect(add("", "https://a.com")).toEqual({
      problem: "settings.quicklinks.problem.name",
    });
    expect(add("A", "https://a.com", "G")).toEqual({
      problem: "settings.quicklinks.problem.keyword",
    });
    expect(add("A", "https://a.com", "two words")).toEqual({
      problem: "settings.quicklinks.problem.keyword",
    });
    expect(add("A", "https://a b.com")).toEqual({
      problem: "settings.quicklinks.problem.spaces",
    });
  });

  it("compares keywords after NFC and counts characters", () => {
    const cafe = { ...google, id: "cafe", keyword: "caf\u00e9" };
    expect(
      draftQuicklink(
        { name: "B", url: "https://b.com", keyword: "CAFE\u0301" },
        [cafe],
        "new",
      ),
    ).toEqual({ problem: "settings.quicklinks.problem.keyword" });
    const emoji = "😀".repeat(100);
    expect(
      draftQuicklink(
        { name: emoji, url: "https://b.com", keyword: "" },
        [],
        "new",
      ),
    ).toEqual({ link: { id: "new", name: emoji, url: "https://b.com" } });
    expect(
      draftQuicklink(
        { name: "Host", url: "https://{query}.example.com", keyword: "" },
        [],
        "new",
      ),
    ).toEqual({ problem: "settings.quicklinks.problem.host" });
  });

  it("stops at the limit", () => {
    const many = Array.from({ length: 100 }, (_, index) => ({
      id: `l${index}`,
      name: `L${index}`,
      url: "https://a.com",
    }));
    expect(
      draftQuicklink(
        { name: "A", url: "https://a.com", keyword: "" },
        many,
        "x",
      ),
    ).toEqual({ problem: "settings.quicklinks.problem.full" });
  });
});

describe("editing a quicklink", () => {
  it("may keep its own keyword and replaces it in place", () => {
    const edited = draftQuicklink(
      { ...draftOf(google), name: "Google Search" },
      [google],
      google.id,
    );
    expect(edited).toEqual({ link: { ...google, name: "Google Search" } });
  });

  it("still refuses another link's keyword", () => {
    const docs: Quicklink = {
      id: "docs",
      name: "Docs",
      url: "https://docs.rs/{query}",
      keyword: "d",
    };
    expect(
      draftQuicklink(
        { ...draftOf(docs), keyword: "G" },
        [google, docs],
        "docs",
      ),
    ).toEqual({ problem: "settings.quicklinks.problem.keyword" });
  });

  it("fills the form from a link without a keyword", () => {
    expect(draftOf({ id: "a", name: "A", url: "https://a.com" })).toEqual({
      name: "A",
      url: "https://a.com",
      keyword: "",
    });
  });
});
