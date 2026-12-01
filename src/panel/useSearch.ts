import { useCallback, useEffect, useRef, useState } from "react";
import {
  bridge,
  errorMessage,
  type Listener,
  type SearchScope,
  type SearchUpdated,
} from "../bridge";
import { currentLocale } from "../i18n";
import { useBridgeEvent } from "../shared/useBridgeEvent";
import {
  INITIAL_SEARCH as INITIAL,
  isFresh,
  type SearchState,
} from "./searchState";
import { firstSequence, SearchUpdates } from "./searchUpdates";

export { isFresh, type SearchState } from "./searchState";

const onSearchUpdated = (listener: Listener<SearchUpdated>) =>
  bridge.onSearchUpdated(listener);

/**
 * Pushes an incomplete answer on: the first call searches the same query
 * again, a second call for the same query treats the answer on screen as
 * complete. Does nothing unless the answer on screen is this query's and
 * incomplete.
 */
export type EnsureComplete = () => void;

/**
 * Searches whenever `query` or `generation` changes, in `scope` (the
 * panel's mode). A change of mode always comes with a new generation (the
 * panel clears its query), so the rows of one scope are never taken for
 * the other's. Answers that arrive
 * after a newer request was sent are dropped, so a slow provider can never
 * overwrite the results of what the user typed since. A new generation (the
 * panel reopened) clears the previous rows at once.
 *
 * Every request carries a sequence that only grows, starting from the page's
 * start time (see `firstSequence`), so the core cancels only searches the UI
 * has moved past, whatever order the requests reach it in, also after the
 * page reloads.
 *
 * An incomplete answer is fetched again when the core announces more rows
 * for the same query, also when the announcement overtook the answer or came
 * before the answer rendered (see `SearchUpdates`). Meanwhile the rows on
 * screen answer that query, so they stay fresh and a run aimed at them goes
 * ahead (see `searchState`).
 */
export function useSearch(
  query: string,
  generation: number,
  scope: SearchScope,
): [SearchState, EnsureComplete] {
  const [state, setState] = useState<SearchState>(INITIAL);
  const [revision, setRevision] = useState(0);
  const latest = useRef(firstSequence(performance.timeOrigin));
  const shownGeneration = useRef(generation);
  const [updates] = useState(() => new SearchUpdates());
  /** The query whose answer was already searched again by `ensureComplete`. */
  const retried = useRef<string | null>(null);
  const searchedKey = useRef<string | null>(null);
  const current = useRef({ state, query, generation });
  useEffect(() => {
    current.current = { state, query, generation };
  });

  const searchAgain = () => setRevision((value) => value + 1);

  useBridgeEvent<SearchUpdated>(onSearchUpdated, (update) => {
    if (updates.event(update.query)) searchAgain();
  });

  useEffect(() => {
    latest.current += 1;
    const request = latest.current;
    if (shownGeneration.current !== generation) {
      shownGeneration.current = generation;
      setState(INITIAL);
    }
    const key = `${generation}\u0000${query}`;
    if (searchedKey.current !== key) {
      // A query typed again gets its own retry.
      searchedKey.current = key;
      retried.current = null;
    }
    updates.send(query, generation);
    bridge
      .search({ query, locale: currentLocale(), sequence: request, scope })
      .then((response) => {
        if (request !== latest.current) return;
        const announced = updates.answer(query, generation, response.complete);
        setState({
          results: response.results,
          answered: { query, generation },
          complete: response.complete,
          error: null,
        });
        if (announced) searchAgain();
      })
      .catch((error: unknown) => {
        console.error("Search failed", error);
        if (request !== latest.current) return;
        updates.settle(query, generation);
        setState({
          results: [],
          answered: { query, generation },
          complete: true,
          error: errorMessage(error),
        });
      });
    // `scope` changes only with `generation`; listed so it is never stale.
  }, [query, generation, scope, revision, updates]);

  const ensureComplete = useCallback<EnsureComplete>(() => {
    const { state: shown, query: text, generation: opened } = current.current;
    if (!isFresh(shown, text, opened) || shown.complete) return;
    const key = `${opened}\u0000${text}`;
    if (retried.current !== key) {
      retried.current = key;
      setRevision((value) => value + 1);
      return;
    }
    updates.settle(text, opened);
    setState((previous) =>
      isFresh(previous, text, opened)
        ? { ...previous, complete: true }
        : previous,
    );
  }, [updates]);

  return [state, ensureComplete];
}
