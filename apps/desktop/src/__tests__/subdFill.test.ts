import { describe, expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";
import { fillSubDBoundary } from "../core/geometry/subdFill";

const top = [[4, 7], [6, 5], [4, 5], [6, 7]] as const;
const bottom = [[0, 1], [1, 2], [2, 3], [3, 0]] as const;
function tube() {
  const cage = createSubDBoxCage();
  cage.faces = cage.faces.slice(1, -1);
  return cage;
}

describe("Fill SingleFace", () => {
  it("caps only the selected hole, opposite to incident faces, without changing the input", () => {
    const cage = tube();
    cage.creases = [[4, 5]];
    const before = JSON.stringify(cage);
    const result = fillSubDBoundary(cage, top);
    if (!result.ok) throw Error(result.error);
    expect(result.faceIndex).toBe(4);
    expect(result.cage.faces).toEqual([...cage.faces, [4, 5, 6, 7]]);
    expect(result.cage.vertices).toEqual(cage.vertices);
    expect(result.cage.creases).toEqual(cage.creases);
    expect(fillSubDBoundary(result.cage, bottom).ok).toBe(true);
    expect(fillSubDBoundary(result.cage, top).ok).toBe(false);
    expect(subdCageToMesh(result.cage, "cap").positions.flat().every(Number.isFinite)).toBe(true);
    expect(JSON.stringify(cage)).toBe(before);
  });
  it("does not guess missing edges, use internal edges, or cap multiple loops", () => {
    for (const edges of [[], top.slice(1), [...top, [7, 4] as const], [...top, ...bottom],
      [[0, 1], [1, 5], [5, 4], [4, 0]] as const, [[4, 6], [6, 5], [5, 4]] as const]) {
      expect(fillSubDBoundary(tube(), edges).ok).toBe(false);
    }
  });
  it("rejects pinched vertices, inconsistent winding, duplicate caps and crossed boundaries", () => {
    const cage = tube();
    cage.faces.push([4, 1, 2]);
    expect(fillSubDBoundary(cage, top).ok).toBe(false);
    cage.faces.pop();
    cage.faces[0]!.reverse();
    expect(fillSubDBoundary(cage, top).ok).toBe(false);
    cage.faces[0]!.reverse();
    [cage.vertices[4], cage.vertices[5]] = [cage.vertices[5]!, cage.vertices[4]!];
    expect(fillSubDBoundary(cage, top).ok).toBe(false);
    expect(fillSubDBoundary({ ...tube(), faces: [[4, 5, 6, 7]] }, top).ok).toBe(false);
  });
});
