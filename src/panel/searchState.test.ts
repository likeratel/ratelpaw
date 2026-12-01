import { describe, expect, it } from "vitest";
import type { SearchResult } from "../bridge/types";
import {
  decideQueuedRun,
  foundRows,
  INITIAL_SEARCH,
  isFresh,
  mustQueue,
  QUEUED_RUN_MAX_WAIT_MS,
  pressedRun,
  queuedSelectedIndex,
  resolveQueuedRun,
  retainedSelection,
  runsAtOnce,
  type SearchState,
} from "./searchState";

function row(id: string): SearchResult {
  return {
    id,
    title: id,
    subtitle: null,
    kind: id.startsWith("web:") ? "web" : "app",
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

describe("web search items", () => {
  it("are not counted as found rows", () => {
    expect(foundRows(["web:1", "web:2"].map(row))).toBe(0);
    expect(foundRows(["app:a", "web:1"].map(row))).toBe(1);
  });

  it("alone, wait like no rows while more are coming", () => {
    const webOnly = answer("re", ["web:1", "web:2"], false);
    expect(mustQueue(webOnly, "re", 1)).toBe(true);
    const late = queued.queuedAt + QUEUED_RUN_MAX_WAIT_MS;
    expect(decideQueuedRun(webOnly, queued, "re", 1, late)).toBe("wait");
  });

  it("run once the answer is complete, or with other rows on screen", () => {
    const complete = answer("re", ["web:1", "web:2"], true);
    expect(mustQueue(complete, "re", 1)).toBe(false);
    expect(decideQueuedRun(complete, queued, "re", 1, 0)).toBe("run");
    const mixed = answer("re", ["app:a", "web:1"], false);
    expect(mustQueue(mixed, "re", 1)).toBe(false);
  });
});

describe("selection", () => {
  it("follows the selected row when rows are replaced", () => {
    const rows = ["file:x", "app:a", "app:b"].map(row);
    expect(retainedSelection("app:a", rows)).toBe(1);
  });

  it("leaves a web item it did not choose for the best match that arrived", () => {
    const rows = ["file:x", "web:1", "web:2"].map(row);
    expect(retainedSelection("web:1", rows, false)).toBe(0);
    expect(retainedSelection("web:2", rows, true)).toBe(2);
    // Other rows stay selected wherever they moved, chosen or not.
    expect(
      retainedSelection("app:a", ["file:x", "app:a"].map(row), false),
    ).toBe(1);
  });

  it("falls back to the first row when the selected one is gone", () => {
    const rows = ["file:x", "app:b"].map(row);
    expect(retainedSelection("app:a", rows)).toBe(0);
    expect(retainedSelection(null, rows)).toBe(0);
  });
});

describe("the run rule for web search items", () => {
  const webOnly = answer("re", ["web:a", "web:b"], false);
  const withFiles = answer("re", ["file", "web:a", "web:b"], false);

  it("runs a web item on fresh rows at once, even while files are coming", () => {
    expect(runsAtOnce(webOnly, "re", 1, webOnly.results[0])).toBe(true);
    expect(runsAtOnce(webOnly, "re", 1, webOnly.results[1])).toBe(true);
    expect(runsAtOnce(withFiles, "re", 1, withFiles.results[2])).toBe(true);
  });

  it("keeps the rules for other rows and stale rows", () => {
    expect(runsAtOnce(withFiles, "re", 1, withFiles.results[0])).toBe(true);
    // No row at that place on a web-only incomplete answer: it waits.
    expect(runsAtOnce(webOnly, "re", 1, undefined)).toBe(false);
    // Rows of another query never run at once, web items included.
    expect(runsAtOnce(webOnly, "red", 1, webOnly.results[0])).toBe(false);
    expect(runsAtOnce(webOnly, "re", 2, webOnly.results[0])).toBe(false);
  });

  it("never lets a queued run search the web", () => {
    const rows = withFiles.results;
    expect(resolveQueuedRun(rows, 0)).toEqual({ kind: "run", index: 0 });
    expect(resolveQueuedRun(rows, 2)).toEqual({ kind: "offerWeb", index: 1 });
    expect(resolveQueuedRun(webOnly.results, 0)).toEqual({
      kind: "offerWeb",
      index: 0,
    });
    expect(resolveQueuedRun(rows, 5)).toEqual({ kind: "none" });
  });

  it("keeps a web search item the user chose selected", () => {
    expect(resolveQueuedRun(withFiles.results, 2, true)).toEqual({
      kind: "offerWeb",
      index: 2,
    });
  });
});

describe("a queued run for the selected row", () => {
  const rows = answer("re", ["file:late", "app:a", "web:a"], true).results;

  it("aims at the best match unless the user chose a row", () => {
    expect(queuedSelectedIndex(rows, null)).toBe(0);
  });

  it("follows the chosen row to where late rows moved it", () => {
    expect(queuedSelectedIndex(rows, "app:a")).toBe(1);
  });

  it("aims at nothing when the chosen row is gone, never the first row", () => {
    expect(queuedSelectedIndex(rows, "app:gone")).toBeNull();
  });
});

describe("composing Enter", () => {
  const shown = answer("re", ["web:a", "web:b"], false);
  const pressed = {
    fresh: true,
    query: "re",
    generation: 1,
    answered: shown.answered,
    rowId: "web:b",
  };

  it("judges unchanged rows as shown", () => {
    expect(pressedRun(pressed, shown, "re", 1)).toEqual({ kind: "asShown" });
  });

  it("runs the row aimed at when only late rows of the query arrived", () => {
    const late = answer("re", ["file", "web:a", "web:b"], true);
    expect(pressedRun(pressed, late, "re", 1)).toEqual({
      kind: "seenRow",
      index: 2,
    });
    const gone = answer("re", ["file", "web:a"], true);
    expect(pressedRun(pressed, gone, "re", 1)).toEqual({ kind: "unseen" });
  });

  it("counts rows not seen at the press, or a changed query, as unseen", () => {
    const late = answer("re", ["file", "web:a", "web:b"], true);
    expect(pressedRun({ ...pressed, fresh: false }, late, "re", 1)).toEqual({
      kind: "unseen",
    });
    const other = answer("red", ["web:b"], false);
    expect(pressedRun(pressed, other, "red", 1)).toEqual({ kind: "unseen" });
    const reopened = answer("re", ["web:a", "web:b"], false, 2);
    expect(pressedRun(pressed, reopened, "re", 2)).toEqual({
      kind: "unseen",
    });
  });
});
