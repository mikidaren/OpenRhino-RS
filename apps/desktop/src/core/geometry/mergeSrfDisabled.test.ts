import { it, expect, vi } from "vitest";
import { executeGapFillR67Command } from "./gapFillR67";
it("does not promote fallback triangles or delete originals through legacy MergeSrf",()=>{
  const log=vi.fn(), addMesh=vi.fn(), removeMeshes=vi.fn();
  expect(executeGapFillR67Command("mergesrf","",{log,addMesh,removeMeshes})).toBe(true);
  expect(log).toHaveBeenCalledWith("error",expect.stringContaining("unavailable"));
  expect(addMesh).not.toHaveBeenCalled();
  expect(removeMeshes).not.toHaveBeenCalled();
});
