import { describe, expect, it } from "vitest";
import { leftToolbarCatalogPartA } from "./leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "./leftToolbarCatalogPartB";
import { leftToolbarCommand } from "./leftToolbarDispatch";

const groups = [...leftToolbarCatalogPartA, ...leftToolbarCatalogPartB];

describe("integrated Rhino left catalog", () => {
  it("preserves all 268 one-based positions and their native column counts", () => {
    expect(groups.map(group => group.columns)).toEqual([5, 5, 5, 4, 4, 3, 4, 8, 5, 6, 8, 5, 7, 6]);
    expect(groups.map(group => group.items.length)).toEqual([17, 17, 10, 7, 7, 5, 7, 43, 14, 26, 44, 17, 33, 21]);
    const entries = groups.flatMap(group => group.items);
    expect(new Set(entries.map(item => item.id)).size).toBe(268);
    for (const group of groups) {
      expect(group.primary === null || group.items.some(item => item.id === group.primary)).toBe(true);
      expect(new Set(group.items.map(item => item.row + ":" + item.col)).size).toBe(group.items.length);
      for (const item of group.items) {
        expect(item.row).toBeGreaterThanOrEqual(1);
        expect(item.col).toBeGreaterThanOrEqual(1);
        expect(item.col).toBeLessThanOrEqual(group.columns);
        expect(item.labelZh).toBeTruthy();
      }
    }
  });

  it("retains the documented nested target but executes no inert source macro", () => {
    const entries = groups.flatMap(group => group.items);
    expect(entries.filter(item => item.nestedGroupId).map(item => [item.id, item.nestedGroupId]))
      .toEqual([["curve-tools-2-1", "points-edit"]]);
    expect(groups[0].primary).toBe("lines-1-2");
    expect(leftToolbarCommand(groups[0].items[0])).toBe("Line");
    for (const item of entries.filter(item => /\s/.test(item.macro?.trim() ?? ""))) {
      expect(leftToolbarCommand(item)).toBeNull();
    }
  });
});
