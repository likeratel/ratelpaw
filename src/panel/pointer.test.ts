import { describe, expect, it } from "vitest";
import { pointerMoved } from "./pointer";

describe("pointer movement", () => {
  it("only records the first position seen", () => {
    expect(pointerMoved(null, { x: 10, y: 20 })).toBe(false);
  });

  it("counts a new position", () => {
    expect(pointerMoved({ x: 10, y: 20 }, { x: 11, y: 20 })).toBe(true);
    expect(pointerMoved({ x: 10, y: 20 }, { x: 10, y: 19 })).toBe(true);
  });

  it("ignores a mousemove at the same place (a list scrolled under it)", () => {
    expect(pointerMoved({ x: 10, y: 20 }, { x: 10, y: 20 })).toBe(false);
  });
});
