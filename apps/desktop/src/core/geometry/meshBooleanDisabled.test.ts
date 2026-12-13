import { expect, it, vi } from "vitest";
import { executeGapFillR68Command } from "./gapFillR68";

it.each(["MeshBooleanUnion","MeshBooleanDifference","MeshBooleanIntersection"])("%s never falls back to centroid classification", cmd => {
  const log=vi.fn(), addMesh=vi.fn(), meshes=vi.fn(()=>[]), selectedMeshes=vi.fn(()=>[]);
  expect(executeGapFillR68Command(cmd,"",{log,addMesh,meshes,selectedMeshes})).toBe(true);
  expect(log).toHaveBeenCalledWith("error",expect.stringContaining("unavailable"));
  expect(selectedMeshes).not.toHaveBeenCalled();
  expect(meshes).not.toHaveBeenCalled();
  expect(addMesh).not.toHaveBeenCalled();
});
