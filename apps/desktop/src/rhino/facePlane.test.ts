import { expect, it } from "vitest";
import type { Pt } from "../core/geometry/math";
import { makeBox } from "../core/geometry/meshBuilders";
import { extractCoplanarFaceRegion } from "./arch";
import { lockFacePlane } from "./facePlane";

// Vertical gable at X=5, facing +X. The shared-edge picker
// admits small folds; adjacency alone is not a proof of a planar disk.
const gable: Pt[] = [[5,0,0],[5,6,0],[5,6,3],[5,3,5],[5,0,3]];
const tris = [0,1,2, 0,2,3, 0,3,4];
function panel(positions: Pt[], indices: number[]) {
  return {...makeBox(1,1,1,{x:0,y:0,z:0}),id:"gable",positions,indices};
}
function lock(positions: Pt[], indices: number[]) {
  const mesh = panel(positions,indices);
  const face = extractCoplanarFaceRegion(mesh,0)!;
  expect(face.triangleIndices).toHaveLength(indices.length/3);
  return lockFacePlane(mesh,face,()=>true);
}

it("uses the actual gable boundary, never diagonal edges, a fan centre or an AABB", () => {
  const regular = lock(gable,tris);
  expect(regular).toBeDefined();
  const centre: Pt = [5,3,2];
  const fan = lock([...gable,centre],[5,2,3, 5,3,4, 5,0,1, 5,4,0, 5,1,2]);
  const seams = lock(tris.map(i=>[...gable[i]]),tris.map((_,i)=>i));
  for (const plane of [regular!,fan!,seams!]) {
    expect(plane.snaps).toHaveLength(10);
    expect(plane.snaps.filter(s=>s.kind==="End").map(s=>s.point)).toEqual(expect.arrayContaining(gable));
    expect(plane.snaps.map(s=>s.point)).not.toContainEqual(centre);
    expect(plane.snaps.map(s=>s.point)).not.toContainEqual([5,3,1.5]);
    expect(plane.intersect([12,3,4],[-1,0,0])).toEqual([5,3,4]);
    expect(plane.intersect([12,1,4],[-1,0,0])).toBeUndefined();
    expect(plane.intersect([3,3,2],[1,0,0])).toBeUndefined();
    expect(plane.intersect([12,4,1.5],[-1,0,0],[5,1,1])).toEqual([5,4,1]);
    expect(plane.fourthCorner([[5,1,1],[5,3,1],[5,3,4]])).toBeUndefined();
  }
});

it("refuses perforated, folded, concave, overlapping or vertex-only joined selections", () => {
  const ring: Pt[] = [[5,0,0],[5,6,0],[5,6,4],[5,0,4],[5,2,1],[5,4,1],[5,4,2],[5,2,2]];
  expect(lock(ring,[0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7])).toBeUndefined();
  expect(lock([...gable,[5.00001,3,2]],[5,0,1, 5,1,2, 5,2,3, 5,3,4, 5,4,0])).toBeUndefined();
  expect(lock(gable.map((p,i)=>i===3 ? [5,3,2] : p),tris)).toBeUndefined();
  expect(lock(gable,[...tris,0,1,2])).toBeUndefined();
  // Even a malformed ticket must not join point contact or weld a gap.
  for (const mesh of [
    panel([...gable,[5,-1,0],[5,-1,-1]],[...tris,0,5,6]),
    panel([...gable,[5,0.00000001,0]],[0,1,2, 5,2,3, 0,3,4]),
  ]) {
    const face = extractCoplanarFaceRegion(mesh,0)!;
    const triangleIndices = Array.from({length:mesh.indices.length/3},(_,i)=>i);
    expect(lockFacePlane(mesh,{...face,triangleIndices},()=>true)).toBeUndefined();
  }
});
