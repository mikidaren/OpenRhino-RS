import { expect, it, vi } from "vitest";
import type { TriMeshData } from "../../types/blueprint";
import { executeGapFillR67Command } from "./gapFillR67";

it.each([0, 1, 2])("CreateSolid never replaces a mesh or guesses ownership (%i selected)", (count) => {
  const scene: TriMeshData[] = ["block-member", "other"].map(id => ({
    id, name: id, layer: "0", color: [100, 100, 100],
    positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
    indices: [0, 1, 2], normals: [], edges: [],
  }));
  const before = structuredClone(scene);
  const log = vi.fn(), write = vi.fn();
  const meshes = vi.fn(() => scene);
  const selectedMeshes = vi.fn(() => scene.slice(0, count));
  expect(executeGapFillR67Command("_CreateSolid", "", {
    meshes, selectedMeshes, log, addMesh: write, updateMesh: write, removeMeshes: write,
  })).toBe(true);
  expect(write).not.toHaveBeenCalled();
  expect(scene).toEqual(before);
  expect(meshes).not.toHaveBeenCalled();
  expect(selectedMeshes).not.toHaveBeenCalled();
  expect(log).toHaveBeenCalledTimes(1);
  expect(log).toHaveBeenCalledWith("error", expect.stringMatching(/CreateSolid.*unavailable.*unchanged/i));
});
