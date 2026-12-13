import { describe, expect, it } from "vitest";
import { deleteSubDFaces } from "./subdDeleteFaces";
import type { SubDCage } from "./subd";

const cage: SubDCage = {
  vertices: [[0, 0, 0], [1, 0, 0], [2, 0, 1], [0, 1, 0], [1, 1, 0], [2, 1, 1]],
  faces: [[0, 1, 4, 3], [1, 2, 5, 4]],
  creases: [[1, 4], [0, 1], [5, 2]],
  name: "shell", color: [10, 20, 30], layer: "Facade", smooth: true, level: 2,
};

describe("deleteSubDFaces", () => {
  it("removes only the selected cage face and preserves vertex IDs and live creases", () => {
    const src = { ...cage, materialId: "ice" };
    const { cage: edited, oldToNewFace } = deleteSubDFaces(src, [0, 0]);
    expect(oldToNewFace).toEqual([-1, 0]);
    expect(edited).toEqual({ ...src, faces: [[1, 2, 5, 4]], creases: [[1, 4], [5, 2]] });
    expect(src.faces).toHaveLength(2);
    expect(edited.vertices[1]).not.toBe(src.vertices[1]);
  });
  it("rejects invalid or empty selections and handles deleting all faces", () => {
    for (const selection of [[], [0, 2], [-1], [0.2], [NaN]]) {
      expect(() => deleteSubDFaces(cage, selection)).toThrow();
    }
    const { cage: edited, oldToNewFace } = deleteSubDFaces(cage, [1, 0]);
    expect(oldToNewFace).toEqual([-1, -1]);
    expect(edited.faces).toEqual([]);
    expect(edited.creases).toEqual([]);
    expect(edited.vertices).toEqual(cage.vertices);
  });
});
