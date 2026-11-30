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
 * yet and more are coming.
 */
export function mustQueue(
  state: SearchState,
  query: string,
  generation: number,
): boolean {
  if (!isFresh(state, query, generation)) return true;
  return !state.complete && state.results.length === 0;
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
  return expired && state.results.length > 0 ? "run" : "wait";
}

/**
 * The row to select when the rows of the same query are replaced: the one
 * that was selected, wherever it moved, or the first if it is gone.
 */
export function retainedSelection(
  selectedId: string | null,
  results: readonly SearchResult[],
): number {
  if (selectedId === null) return 0;
  return Math.max(
    results.findIndex((result) => result.id === selectedId),
    0,
  );
}
