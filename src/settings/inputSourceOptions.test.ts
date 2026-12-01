import { describe, expect, it } from "vitest";
import { inputSourceOptions } from "./inputSourceOptions";

const abc = { id: "com.apple.keylayout.ABC", name: "ABC" };
const korean = {
  id: "com.apple.inputmethod.Korean.2SetKorean",
  name: "2-Set Korean",
};
const ready = { status: "ready", sources: [abc, korean] } as const;

describe("inputSourceOptions", () => {
  it("offers the listed sources", () => {
    expect(inputSourceOptions(ready, null)).toEqual({
      sources: [abc, korean],
      gone: null,
    });
    expect(inputSourceOptions(ready, korean.id)).toEqual({
      sources: [abc, korean],
      gone: null,
    });
  });

  it("flags a chosen source the computer no longer has, and still shows it", () => {
    const gone = "com.example.gone";
    expect(inputSourceOptions(ready, gone)).toEqual({
      sources: [abc, korean, { id: gone, name: gone }],
      gone,
    });
  });

  it("shows the chosen id without a warning while the list loads or failed", () => {
    for (const list of [{ status: "loading" }, { status: "error" }] as const)
      expect(inputSourceOptions(list, korean.id)).toEqual({
        sources: [{ id: korean.id, name: korean.id }],
        gone: null,
      });
    expect(inputSourceOptions({ status: "loading" }, null)).toEqual({
      sources: [],
      gone: null,
    });
  });
});
