import {
  charCount,
  foldKeyword,
  hasSpaceOrControl,
  MAX_QUICKLINK_KEYWORD,
  MAX_QUICKLINK_NAME,
  MAX_QUICKLINKS,
  templateProblem,
} from "../bridge/quicklink";
import type { Quicklink } from "../bridge/types";
import type { MessageKey } from "../i18n";

/** Control characters (Unicode Cc), as the core refuses them. */
const CONTROL_CHARACTER = /[\u0000-\u001f\u007f-\u009f]/;

const URL_PROBLEMS: Readonly<
  Record<NonNullable<ReturnType<typeof templateProblem>>, MessageKey>
> = {
  length: "settings.quicklinks.problem.length",
  spaces: "settings.quicklinks.problem.spaces",
  scheme: "settings.quicklinks.problem.scheme",
  host: "settings.quicklinks.problem.host",
  invalid: "settings.quicklinks.problem.invalid",
};

export interface Draft {
  readonly name: string;
  readonly url: string;
  readonly keyword: string;
}

export const EMPTY_DRAFT: Draft = { name: "", url: "", keyword: "" };

/** The form's fields for an existing quicklink, to edit it. */
export function draftOf(link: Quicklink): Draft {
  return { name: link.name, url: link.url, keyword: link.keyword ?? "" };
}

/**
 * Why `draft` cannot be added to `links` (or replace the link with id
 * `id` when it is there already), or the quicklink it makes. The same
 * rules as the core's (`quicklink::validate_all`).
 */
export function draftQuicklink(
  draft: Draft,
  links: readonly Quicklink[],
  id: string,
): { readonly problem: MessageKey } | { readonly link: Quicklink } {
  const others = links.filter((link) => link.id !== id);
  if (others.length >= MAX_QUICKLINKS)
    return { problem: "settings.quicklinks.problem.full" };
  const name = draft.name.trim();
  if (
    name === "" ||
    charCount(name) > MAX_QUICKLINK_NAME ||
    CONTROL_CHARACTER.test(name)
  )
    return { problem: "settings.quicklinks.problem.name" };
  const url = draft.url.trim();
  const urlProblem = templateProblem(url);
  if (urlProblem !== null) return { problem: URL_PROBLEMS[urlProblem] };
  const keyword = draft.keyword.trim();
  if (keyword !== "") {
    const taken = others.some(
      (link) =>
        link.keyword !== undefined &&
        foldKeyword(link.keyword) === foldKeyword(keyword),
    );
    if (
      taken ||
      hasSpaceOrControl(keyword) ||
      charCount(keyword) > MAX_QUICKLINK_KEYWORD
    )
      return { problem: "settings.quicklinks.problem.keyword" };
  }
  return {
    link: keyword === "" ? { id, name, url } : { id, name, url, keyword },
  };
}
