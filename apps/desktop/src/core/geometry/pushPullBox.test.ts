import { expect, it } from "vitest";
import { extractCoplanarFaceRegion, pushPullFaceLocal } from "../../rhino/arch";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { computeMeshStats } from "./localOps";
import { makeBox } from "./meshBuilders";
import { addPt, dotPt, rotateZVector, scalePt, type Pt } from "./math";

const box = () => ({ ...makeBox(10, 8, 6, { x: 0, y: 0, z: 3 }), id: "box", roughness: 0.8 });
it.each([0, 2, 4, 6, 8, 10])("moves all corner copies on one complete Box face (triangle %i)", seed => {
  const source = box(), before = structuredClone(source);
  const face = extractCoplanarFaceRegion(source, seed)!;
  const next = pushPullFaceLocal(source, face, -2);
  expect(source).toEqual(before);
  expect(next.indices).toEqual(before.indices);
  expect(next.roughness).toBe(0.8);
  expect(next.edges).toHaveLength(24);
  expect(hasClosedTriangleShell(next)).toBe(true);
  expect(computeMeshStats(next).volume).toBeCloseTo(480 - 2 * face.area, 9);
  const plane = dotPt(face.centroid, face.normal);
  for (const key of ["positions", "edges"] as const) {
    expect(next[key]).toEqual(before[key].map(p => dotPt(p,face.normal) === plane
      ? addPt(p,scalePt(face.normal,-2)) : p));
  }
  const back = pushPullFaceLocal(next, extractCoplanarFaceRegion(next,seed)!, 2);
  expect(back.positions).toEqual(before.positions);
  expect(back.edges).toEqual(before.edges);
});

it("resizes a rotated box in its own frame and can repeat without adding seams", () => {
  const source = box();
  const turn = ([x,y,z]: Pt): Pt => rotateZVector([x,0.8*y-0.6*z,0.6*y+0.8*z], 0.06);
  for (const key of ["positions","edges","normals"] as const) source[key] = source[key].map(turn);
  const face = extractCoplanarFaceRegion(source, 10)!;
  expect(() => pushPullFaceLocal(source, face, -10)).toThrow(/opposite/);
  const first = pushPullFaceLocal(source, face, -1.5);
  const next = pushPullFaceLocal(first, extractCoplanarFaceRegion(first, 10)!, 0.5, false);
  expect(next.indices).toEqual(source.indices);
  expect(computeMeshStats(next).volume).toBeCloseTo(9*8*6, 8);
  expect(hasClosedTriangleShell(next)).toBe(true);
});

it("rejects a collapsed, crossed or incomplete Box face before commit", () => {
  const source = box(), face = extractCoplanarFaceRegion(source, 2)!;
  for (const d of [-6,-6.1]) expect(() => pushPullFaceLocal(source,face,d)).toThrow();
  expect(() => pushPullFaceLocal(source,{ ...face, triangleIndices:[2] }, 1)).toThrow();
});
