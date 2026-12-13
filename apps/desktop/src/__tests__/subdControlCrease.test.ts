import { describe, expect, it } from "vitest";
import { listSubDControlEdges, setSubDControlEdgeCrease, subdCageToMesh, type SubDCage } from "../core/geometry/subd";

const make = (): SubDCage => ({
  vertices: [[0, 0, 0], [4, 0, 0], [0, 3, 2], [4, 3, 2], [0, 8, 0], [4, 8, 0]],
  faces: [[0, 1, 3, 2], [2, 3, 5, 4]],
  smooth: true, level: 2, name: "Roof fold", layer: "Shells", color: [233, 235, 236],
});

describe("strict SubD edge crease commands", () => {
  it("enumerates actual cage edges, excluding triangulation diagonals", () => {
    const edges = listSubDControlEdges(make());
    expect(edges).toHaveLength(7);
    expect(edges).toContainEqual([2, 3]);
    expect(edges).not.toContainEqual([0, 3]);
  });

  it("creases only the chosen edge, dedupes reversed pairs and changes the subdivision", () => {
    const original = make();
    const before = subdCageToMesh(original, "roof");
    const added = setSubDControlEdgeCrease(original, [[3, 2], [2, 3]], true);
    if (!added.ok) throw new Error(added.error);
    expect(added.changed).toBe(1);
    expect(added.cage.creases).toEqual([[2, 3]]);
    expect(original.creases).toBeUndefined();
    expect(added.cage.faces).toEqual(original.faces);
    expect(added.cage.vertices).toEqual(original.vertices);
    const after = subdCageToMesh(added.cage, "roof");
    expect(after.positions).not.toEqual(before.positions);
    expect(after.indices).toEqual(before.indices);
    expect(setSubDControlEdgeCrease(added.cage, [[3, 2]], true)).toEqual({
      ok: true, cage: added.cage, changed: 0,
    });
  });

  it("uncreases only the chosen edge and preserves the other creases", () => {
    const original = { ...make(), creases: [[0, 1], [2, 3]] } as SubDCage;
    const removed = setSubDControlEdgeCrease(original, [[3, 2]], false);
    if (!removed.ok) throw new Error(removed.error);
    expect(removed.changed).toBe(1);
    expect(removed.cage.creases).toEqual([[0, 1]]);
    expect(original.creases).toEqual([[0, 1], [2, 3]]);
  });

  it("rejects omitted, diagonal or nonexistent inputs atomically", () => {
    const original = { ...make(), creases: [[2, 3]] } as SubDCage;
    for (const hard of [true, false]) {
      expect(setSubDControlEdgeCrease(original, [], hard).ok).toBe(false);
      expect(setSubDControlEdgeCrease(original, [[2, 3], [0, 3]], hard).ok).toBe(false);
      expect(setSubDControlEdgeCrease(original, [[-1, 2]], hard).ok).toBe(false);
    }
    expect(original.creases).toEqual([[2, 3]]);
  });
});
