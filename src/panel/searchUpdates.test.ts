import { describe, expect, it } from "vitest";
import { firstSequence, SearchUpdates } from "./searchUpdates";

describe("search updates", () => {
  it("searches again for an event right after an incomplete answer", () => {
    // The answer has arrived but not rendered yet; the event must not wait.
    const updates = new SearchUpdates();
    updates.send("re", 1);
    expect(updates.answer("re", 1, false)).toBe(false);
    expect(updates.event("re")).toBe(true);
  });

  it("keeps an event that overtook its answer", () => {
    const updates = new SearchUpdates();
    updates.send("re", 1);
    expect(updates.event("re")).toBe(false);
    expect(updates.answer("re", 1, false)).toBe(true);
    // Consumed: the repeated answer does not search a third time.
    updates.send("re", 1);
    expect(updates.answer("re", 1, false)).toBe(false);
  });

  it("keeps an early event while older rows are on screen", () => {
    const updates = new SearchUpdates();
    updates.send("r", 1);
    updates.answer("r", 1, true);
    updates.send("re", 1);
    expect(updates.event("re")).toBe(false);
    expect(updates.answer("re", 1, false)).toBe(true);
  });

  it("ignores events for other queries, complete answers and old openings", () => {
    const updates = new SearchUpdates();
    updates.send("re", 1);
    expect(updates.event("r")).toBe(false);
    updates.answer("re", 1, true);
    expect(updates.event("re")).toBe(false);

    updates.send("re", 2);
    expect(updates.event("re")).toBe(false); // kept: the answer for 2 is due
    updates.send("re", 3);
    expect(updates.answer("re", 3, false)).toBe(false);
  });

  it("stops after the answer is settled", () => {
    const updates = new SearchUpdates();
    updates.send("re", 1);
    updates.answer("re", 1, false);
    updates.settle("re", 1);
    expect(updates.event("re")).toBe(false);
  });
});

describe("first sequence", () => {
  it("starts a reloaded page above anything the previous page sent", () => {
    const before = firstSequence(1_800_000_000_000.25);
    // The old page sent a search every 0.1 ms for an hour.
    const oldNewest = before + 10 * 3_600_000;
    const reloaded = firstSequence(1_800_000_000_000.25 + 3_600_000);
    expect(reloaded).toBeGreaterThan(oldNewest);
  });

  it("stays a safe integer until well past 2200", () => {
    const year2200 = Date.UTC(2200, 0, 1);
    expect(Number.isSafeInteger(firstSequence(year2200) + 1_000_000)).toBe(
      true,
    );
  });
});
