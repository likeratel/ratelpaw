import type { InputSource } from "../bridge";

/** `list_input_sources` as the settings window holds it. */
export type InputSourceList =
  | { readonly status: "loading" }
  | { readonly status: "error" }
  | { readonly status: "ready"; readonly sources: readonly InputSource[] };

export interface InputSourceOptions {
  /** The sources to offer, after "Don't change". */
  readonly sources: readonly InputSource[];
  /**
   * The chosen id when the list has loaded without it: the source was
   * removed or disabled, so the panel leaves the input source alone. It is
   * still offered (last), so the field shows what is stored.
   */
  readonly gone: string | null;
}

/**
 * What the input source field offers for the chosen id `selected`. An id
 * the list does not hold is added with the id as its name, so the field
 * can show it while the list loads, failed, or no longer has it.
 */
export function inputSourceOptions(
  list: InputSourceList,
  selected: string | null,
): InputSourceOptions {
  const sources = list.status === "ready" ? list.sources : [];
  if (selected === null || sources.some((source) => source.id === selected))
    return { sources, gone: null };
  return {
    sources: [...sources, { id: selected, name: selected }],
    gone: list.status === "ready" ? selected : null,
  };
}
