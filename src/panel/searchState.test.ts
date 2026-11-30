import { describe, expect, it } from "vitest";
import type { SearchResult } from "../bridge/types";
import {
  decideQueuedRun,
  INITIAL_SEARCH,
  isFresh,
  mustQueue,
  QUEUED_RUN_MAX_WAIT_MS,
  retainedSelection,
  type SearchState,
} from "./searchState";

function row(id: string): SearchResult {
  return {
    id,
    title: id,
    subtitle: null,
    kind: "app",
    icon: null,
    revealable: true,
    argument: null,
  };
}

function answer(
  query: string,
  ids: readonly string[],
  complete: boolean,
  generation = 1,
): SearchState {
  return {
    results: ids.map(row),
    answered: { query, generation },
    complete,
    error: null,
  };
}

const queued = { query: "re", generation: 1, queuedAt: 1000 };

describe("freshness", () => {
  it("holds only for an answer to this query and panel opening", () => {
    const state = answer("re", ["app:a"], false);
    expect(isFresh(state, "re", 1)).toBe(true);
    expect(isFresh(state, "rep", 1)).toBe(false);
    expect(isFresh(state, "re", 2)).toBe(false);
    expect(isFresh(INITIAL_SEARCH, "", 0)).toBe(false);
    expect(isFresh({ ...state, error: "boom" }, "re", 1)).toBe(false);
  });
});

describe("queued runs", () => {
  it("run at once on rows on screen, even incomplete ones", () => {
    expect(mustQueue(answer("re", ["app:a"], false), "re", 1)).toBe(false);
    expect(mustQueue(answer("re", ["app:a"], true), "re", 1)).toBe(false);
  });

  it("wait while the rows on screen are older or there are none yet", () => {
    expect(mustQueue(answer("r", ["app:a"], true), "re", 1)).toBe(true);
    expect(mustQueue(answer("re", [], false), "re", 1)).toBe(true);
    expect(mustQueue(INITIAL_SEARCH, "re", 1)).toBe(true);
  });

  it("wait for the complete answer before running", () => {
    const now = queued.queuedAt + 10;
    expect(
      decideQueuedRun(answer("r", ["app:a"], true), queued, "re", 1, now),
    ).toBe("wait");
    expect(
      decideQueuedRun(answer("re", ["app:a"], false), queued, "re", 1, now),
    ).toBe("wait");
    expect(decideQueuedRun(answer("re", [], false), queued, "re", 1, now)).toBe(
      "wait",
    );
    expect(
      decideQueuedRun(answer("re", ["file:x"], true), queued, "re", 1, now),
    ).toBe("run");
  });

  it("settle for the rows that are in after the wait limit", () => {
    const late = queued.queuedAt + QUEUED_RUN_MAX_WAIT_MS;
    expect(
      decideQueuedRun(answer("re", ["app:a"], false), queued, "re", 1, late),
    ).toBe("run");
    // Nothing to run yet: keep waiting for the answer to complete.
    expect(
      decideQueuedRun(answer("re", [], false), queued, "re", 1, late),
    ).toBe("wait");
  });

  it("are dropped by more typing, a reopened panel or a failed search", () => {
    const state = answer("re", ["app:a"], true);
    expect(decideQueuedRun(state, queued, "rep", 1, 0)).toBe("drop");
    expect(decideQueuedRun(state, queued, "re", 2, 0)).toBe("drop");
    expect(
      decideQueuedRun({ ...state, error: "boom" }, queued, "re", 1, 0),
    ).toBe("drop");
  });
});

describe("selection", () => {
  it("follows the selected row when rows are replaced", () => {
    const rows = ["file:x", "app:a", "app:b"].map(row);
    expect(retainedSelection("app:a", rows)).toBe(1);
  });

  it("falls back to the first row when the selected one is gone", () => {
    const rows = ["file:x", "app:b"].map(row);
    expect(retainedSelection("app:a", rows)).toBe(0);
    expect(retainedSelection(null, rows)).toBe(0);
  });
});
