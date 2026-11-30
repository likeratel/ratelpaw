// Bookkeeping that decides when a `search-updated` event fetches the rows
// again. It is updated synchronously when a request is sent and when its
// answer arrives, not from rendered state, so an event that lands between an
// answer and the next render is never missed.

/** The largest sequence one page could plausibly send per millisecond. */
const SEQUENCES_PER_MS = 1000;

/**
 * The first `SearchRequest.sequence` a panel page sends: derived from the
 * page's start time, so a reloaded page starts above every sequence the page
 * before it could have reached and the core never cancels its searches as
 * stale, even if the panel did not reopen in between. Stays far below
 * `Number.MAX_SAFE_INTEGER` (about 2e15 today against 9e15, reached in
 * the year 2255).
 */
export function firstSequence(timeOrigin: number): number {
  return Math.floor(timeOrigin) * SEQUENCES_PER_MS;
}

interface Key {
  readonly query: string;
  readonly generation: number;
}

export class SearchUpdates {
  private sent: Key | null = null;
  private answered: (Key & { complete: boolean }) | null = null;
  /** Events for the sent query that came before its answer. */
  private early = new Set<string>();

  /** A request for `query` was sent (again). */
  send(query: string, generation: number): void {
    if (this.sent?.generation !== generation) this.early = new Set();
    this.sent = { query, generation };
  }

  /**
   * The latest request was answered. Returns whether to search again at
   * once: the answer is incomplete and its event already came.
   */
  answer(query: string, generation: number, complete: boolean): boolean {
    this.answered = { query, generation, complete };
    return this.early.delete(query) && !complete;
  }

  /** The answer on screen is treated as complete (or the search failed). */
  settle(query: string, generation: number): void {
    this.answered = { query, generation, complete: true };
  }

  /**
   * The core announced more rows for `query`. Returns whether to search
   * again now: it names the sent query, whose answer is in and incomplete.
   * If that answer is still on its way, the event is kept for `answer`.
   */
  event(query: string): boolean {
    const sent = this.sent;
    if (sent === null || sent.query !== query) return false;
    const answered = this.answered;
    if (
      answered !== null &&
      answered.query === query &&
      answered.generation === sent.generation
    )
      return !answered.complete;
    this.early.add(query);
    return false;
  }
}
