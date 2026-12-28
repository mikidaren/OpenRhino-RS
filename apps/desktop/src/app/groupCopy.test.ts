import { describe, expect, it } from "vitest";
import type { BlockInstance, ObjectGroup } from "./appHelpers";
import {
  cloneCopiedBlockInstances,
  cloneCopiedGroups,
  cloneCopiedGroupsForStations,
} from "./groupCopy";

describe("groupCopy", () => {
  it("clones a single complete Group NN with incremented name and keeps original intact", () => {
    const groups: ObjectGroup[] = [{ name: "Group 01", ids: ["m1", "c1"] }];
    const idMap = new Map([
      ["m1", "m2"],
      ["c1", "c2"],
    ]);
    const next = cloneCopiedGroups(groups, idMap);
    expect(next).toEqual([
      { name: "Group 01", ids: ["m1", "c1"] },
      { name: "Group 02", ids: ["m2", "c2"] },
    ]);
    expect(groups).toHaveLength(1);
  });

  it("ignores partial group copies", () => {
    const groups: ObjectGroup[] = [{ name: "Group 01", ids: ["m1", "m2"] }];
    const idMap = new Map([["m1", "m3"]]);
    expect(cloneCopiedGroups(groups, idMap)).toBeUndefined();
  });

  it("clones nested groups and uses (Copy) / (Copy 2) for custom names", () => {
    const groups: ObjectGroup[] = [
      { name: "Column", ids: ["a", "b"] },
      { name: "Column (Copy)", ids: ["x"] },
      { name: "Bay", ids: ["a", "b", "c"] },
    ];
    const idMap = new Map([
      ["a", "a1"],
      ["b", "b1"],
      ["c", "c1"],
    ]);
    const next = cloneCopiedGroups(groups, idMap)!;
    expect(next).toHaveLength(5);
    expect(next[3]).toEqual({ name: "Column (Copy 2)", ids: ["a1", "b1"] });
    expect(next[4]).toEqual({ name: "Bay (Copy)", ids: ["a1", "b1", "c1"] });
  });

  it("adds copies into active edit group while also cloning strictly smaller sub-groups", () => {
    const groups: ObjectGroup[] = [
      { name: "Outer", ids: ["a", "b", "c"] },
      { name: "Inner", ids: ["a", "b"] },
    ];
    const idMap = new Map([
      ["a", "a1"],
      ["b", "b1"],
    ]);
    const next = cloneCopiedGroups(groups, idMap, "Outer")!;
    expect(next[0]).toEqual({ name: "Outer", ids: ["a", "b", "c", "a1", "b1"] });
    expect(next[2]).toEqual({ name: "Inner (Copy)", ids: ["a1", "b1"] });
  });

  it("clones complete groups for each station in arrays", () => {
    const groups: ObjectGroup[] = [{ name: "Group 01", ids: ["m1", "c1"] }];
    const next = cloneCopiedGroupsForStations(
      groups,
      ["m1"],
      ["c1"],
      ["m2", "m3"],
      ["c2", "c3"],
    )!;
    expect(next).toEqual([
      { name: "Group 01", ids: ["m1", "c1"] },
      { name: "Group 02", ids: ["m2", "c2"] },
      { name: "Group 03", ids: ["m3", "c3"] },
    ]);
  });

  it("clones complete block instances with transformed insertion, scale, and angle", () => {
    const instances: BlockInstance[] = [
      { id: "b1", blockName: "Chair", insertion: [2, 0, 0], scale: 1, angleDeg: 0, objectIds: ["m1", "c1"] },
      { id: "b2", blockName: "Table", insertion: [5, 0, 0], scale: 1, angleDeg: 0, objectIds: ["t1", "t2"] },
    ];
    const idMap = new Map([
      ["m1", "m1_copy"],
      ["c1", "c1_copy"],
      ["t1", "t1_copy"], // partial Table — must not clone
    ]);
    let seq = 0;
    const next = cloneCopiedBlockInstances(
      instances,
      idMap,
      ([x, y, z]) => [y === 0 ? 0 : -y, x, z],
      () => `blk_${++seq}`,
      2,
      90,
    )!;
    expect(next).toHaveLength(3);
    expect(next[2]).toMatchObject({
      id: "blk_1",
      blockName: "Chair",
      insertion: [0, 2, 0],
      scale: 2,
      angleDeg: 90,
      objectIds: ["m1_copy", "c1_copy"],
    });
  });
});
