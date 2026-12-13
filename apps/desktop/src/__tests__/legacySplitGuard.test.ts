import { expect, it, vi } from "vitest";
import { executeGapFillR610Command } from "../rhino/gapFillR610";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";

it("legacy Split never deletes a fallback mesh or emits centroid-based fragments", () => {
  const meshes = ["a","b","c"].map(id=>subdCageToMesh({...createSubDBoxCage(2,2,2), smooth:false},id));
  const mutate = vi.fn();
  for (const ids of [[],["a","b"],["c"],["missing"]]) {
    expect(executeGapFillR610Command("split","Axis=Z Point=0,0,0",{
      meshes, selectedMeshIds:ids, lockedMeshIds:["c"],
      addMeshes:mutate, removeMeshes:mutate, updateMesh:mutate, selectMeshes:mutate,
    })).toBe(true);
  }
  expect(mutate).not.toHaveBeenCalled();
});
