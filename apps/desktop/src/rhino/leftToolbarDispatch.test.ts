import { describe, expect, it } from "vitest";
import type { LeftToolbarItem } from "./leftToolbarCatalogTypes";
import { dispatchLeftToolbarItem } from "./leftToolbarDispatch";

const item: LeftToolbarItem = {
  id: "lines-1-1", label: "Single line", row: 1, col: 1,
  tier: "P0", nested: false, availability: true, command: "Line", macro: "Line",
};

describe("left toolbar variant dispatch", () => {
  it("runs a verified discrete command exactly once", () => {
    const run: string[] = [];
    const notices: string[] = [];
    expect(dispatchLeftToolbarItem(item, cmd => run.push(cmd), why => notices.push(why), false)).toBe(true);
    expect(run).toEqual(["Line"]); expect(notices).toEqual([]);
  });

  it("never runs a planned, unverified, missing, or base-token macro entry", () => {
    const run: string[] = [];
    const notices: string[] = [];
    for (const rejected of [
      {...item, availability: false as const}, {...item, availability: null},
      {...item, command: "UnregisteredCommand"},
      {...item, command: "Line _BothSides"},
      {...item, macro: "Line _BothSides"},
      {...item, macro: "Line / Polyline"},
    ]) {
      expect(dispatchLeftToolbarItem(rejected, cmd => run.push(cmd), why => notices.push(why), true)).toBe(false);
    }
    expect(run).toEqual([]);
    expect(notices).toHaveLength(6);
    expect(notices.every(why => why.includes("规划"))).toBe(true);
  });

  it("accepts only the certified dedicated implementation of a documented macro", () => {
    const run: string[] = [];
    const row = {...item, id:"circle-1-3", command:undefined, macro:"Circle _3Point"};
    expect(dispatchLeftToolbarItem(row, cmd => run.push(cmd), () => {}, false)).toBe(true);
    expect(run).toEqual(["Circle3Pt"]);
    expect(dispatchLeftToolbarItem({...row, macro: "Circle _Tangent"}, cmd => run.push(cmd), () => {}, false)).toBe(false);
    expect(dispatchLeftToolbarItem({...row,id:"lines-1-1"},cmd=>run.push(cmd),()=>{},false)).toBe(false);
    expect(run).toEqual(["Circle3Pt"]);
  });
});
