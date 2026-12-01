import type { SearchResult } from "../bridge/types";

// The panel's rules for which rows answer which query, and when a run the
// user asked for may go ahead. Pure functions, so they are unit tested.

export interface SearchState {
  /**
   * Rows of the latest query that answered. They stay on screen while the
   * next query loads (no flicker) but are cleared when the panel reopens.
   */
  readonly results: readonly SearchResult[];
  /** The query and generation `results` answer; null before any answer. */
  readonly answered: {
    readonly query: string;
    readonly generation: number;
  } | null;
  /**
   * False while a slow source (Spotlight) is still searching this query;
   * the rows are fetched again once the core says it has more.
   */
  readonly complete: boolean;
  readonly error: string | null;
}

export const INITIAL_SEARCH: SearchState = {
  results: [],
  answered: null,
  complete: true,
  error: null,
};

/**
 * Rows other than the web search items. The web items are offered for any
 * typed text, so they say nothing about whether the query found anything:
 * while only they are in and more rows are coming, a run waits as it would
 * with no rows (a late file may become the best match).
 */
export function foundRows(results: readonly SearchResult[]): number {
  return results.filter((result) => result.kind !== "web").length;
}

/** Whether `state` answers exactly this query, so its rows may be run. */
export function isFresh(
  state: SearchState,
  query: string,
  generation: number,
): boolean {
  return (
    state.error === null &&
    state.answered !== null &&
    state.answered.query === query &&
    state.answered.generation === generation
  );
}

/**
 * How long a queued run waits for an incomplete answer to complete before
 * it settles for the rows that are in. The timer starts at the key press;
 * the core's 1.5 s limit for late results starts earlier, when the search
 * for the typed text started, so the core has always given up (and
 * announced) by then. The announcement or the repeated search can still be
 * in flight, which `QUEUED_RUN_RETRY_MS` covers.
 */
export const QUEUED_RUN_MAX_WAIT_MS = 1600;
/**
 * After the first wait the query is searched once more; after this long it
 * is treated as complete with the rows on screen; after this long again a
 * run whose answer never came is dropped.
 */
export const QUEUED_RUN_RETRY_MS = 1000;
/** Timer checks before a queued run is given up (see `QUEUED_RUN_RETRY_MS`). */
export const QUEUED_RUN_MAX_CHECKS = 3;

/** A run asked for while the rows on screen could not serve it. */
export interface PendingRequest {
  readonly query: string;
  readonly generation: number;
  /** `performance.now()` when it was asked for. */
  readonly queuedAt: number;
}

/**
 * Whether a run asked for now must wait instead of using the rows on
 * screen: they answer an older query, or this query's answer has no rows
 * yet (web search items aside) and more are coming.
 */
export function mustQueue(
  state: SearchState,
  query: string,
  generation: number,
): boolean {
  if (!isFresh(state, query, generation)) return true;
  return !state.complete && foundRows(state.results) === 0;
}

/**
 * Whether a run asked for now goes ahead at once on `target`, the row the
 * key aimed at (undefined if there is none at that place). The rows on
 * screen answer the current query and either the target is a web search
 * item (the user sees what it searches and where: it runs as shown, late
 * files never replace it) or `mustQueue` lets the rows be used.
 */
export function runsAtOnce(
  state: SearchState,
  query: string,
  generation: number,
  target: SearchResult | undefined,
): boolean {
  if (!isFresh(state, query, generation)) return false;
  return target?.kind === "web" || !mustQueue(state, query, generation);
}

export type QueuedRunDecision = "wait" | "run" | "drop";

/**
 * What to do with a queued run now. The user has not seen the rows it will
 * run against, so it waits for the complete answer (a late file may become
 * the best match), but no longer than `QUEUED_RUN_MAX_WAIT_MS` when rows
 * are already in. It is dropped when the query changed, the panel reopened
 * or the search failed.
 */
export function decideQueuedRun(
  state: SearchState,
  queued: PendingRequest,
  query: string,
  generation: number,
  now: number,
): QueuedRunDecision {
  if (queued.query !== query || queued.generation !== generation) return "drop";
  const answered = state.answered;
  if (
    answered === null ||
    answered.query !== query ||
    answered.generation !== generation
  )
    return "wait";
  if (state.error !== null) return "drop";
  if (state.complete) return "run";
  const expired = now - queued.queuedAt >= QUEUED_RUN_MAX_WAIT_MS;
  return expired && foundRows(state.results) > 0 ? "run" : "wait";
}

/**
 * The row to select when the rows of the same query are replaced: the one
 * that was selected, wherever it moved, or the first if it is gone. A web
 * search item the user did not pick (`chosen`: moved to with the keys or
 * the pointer) was selected only because nothing else was found, so the
 * first row, the best match that arrived, is selected instead.
 */
export function retainedSelection(
  selectedId: string | null,
  results: readonly SearchResult[],
  chosen = true,
): number {
  if (selectedId === null) return 0;
  const index = results.findIndex((result) => result.id === selectedId);
  if (index === -1) return 0;
  return results[index].kind === "web" && !chosen ? 0 : index;
}

/**
 * Where a queued run for the selected row aims on the settled rows: the
 * best match (the first row) unless the user chose a row on this query's
 * rows (`chosenId`); then that row wherever it moved, or null if it is no
 * longer among them, so nothing runs rather than a row they did not choose.
 */
export function queuedSelectedIndex(
  results: readonly SearchResult[],
  chosenId: string | null,
): number | null {
  if (chosenId === null) return 0;
  const index = results.findIndex((result) => result.id === chosenId);
  return index === -1 ? null : index;
}

/** What a queued run does with the row it resolved to on the settled rows. */
export type QueuedRunOutcome =
  | { readonly kind: "run"; readonly index: number }
  /** Nothing runs; the default browser's web search item is selected. */
  | { readonly kind: "offerWeb"; readonly index: number }
  | { readonly kind: "none" };

/**
 * A queued run was asked for before the user saw this query's rows, so it
 * never runs a web search item: what was typed is not sent anywhere unseen.
 * If it lands on one, that item stays selected when the user chose it
 * (`chosen`); otherwise the default browser's item (the first web row) is
 * selected. Either way the next Enter searches.
 */
export function resolveQueuedRun(
  results: readonly SearchResult[],
  index: number,
  chosen = false,
): QueuedRunOutcome {
  const row = results[index];
  if (row === undefined) return { kind: "none" };
  if (row.kind !== "web") return { kind: "run", index };
  if (chosen) return { kind: "offerWeb", index };
  return {
    kind: "offerWeb",
    index: results.findIndex((result) => result.kind === "web"),
  };
}

/** The screen when a composing Enter was pressed (see `pressedRowIndex`). */
export interface PressedScreen {
  /** The rows on screen answered the query then. */
  readonly fresh: boolean;
  readonly query: string;
  readonly generation: number;
  readonly answered: SearchState["answered"];
  /** The row the Enter aimed at then, if any. */
  readonly rowId: string | null;
}

/** How a composing Enter is judged once the IME has committed the text. */
export type PressedRun =
  /** The rows seen at the press are still the rows: judge them as usual. */
  | { readonly kind: "asShown" }
  /**
   * Only later rows of the same query arrived: the row the user saw and
   * aimed at is still there, at this index, and runs.
   */
  | { readonly kind: "seenRow"; readonly index: number }
  /** The user did not see these rows: the queued rules apply. */
  | { readonly kind: "unseen" };

/**
 * A composing Enter counts as unseen only when the rows at the press were
 * not this query's, or the query or the panel opening changed since. When
 * only the same query's answer was replaced (late rows), the row aimed at
 * the press runs if it is still among the rows; a web search item among
 * them was on screen at the press, so it may run.
 */
export function pressedRun(
  pressed: PressedScreen,
  state: SearchState,
  query: string,
  generation: number,
): PressedRun {
  if (
    !pressed.fresh ||
    pressed.query !== query ||
    pressed.generation !== generation ||
    !isFresh(state, query, generation)
  )
    return { kind: "unseen" };
  if (pressed.answered === state.answered) return { kind: "asShown" };
  const index =
    pressed.rowId === null
      ? -1
      : state.results.findIndex((result) => result.id === pressed.rowId);
  return index === -1 ? { kind: "unseen" } : { kind: "seenRow", index };
}
