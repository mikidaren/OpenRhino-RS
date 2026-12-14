import { expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { extractCoplanarFaceRegion, pushPullFaceLocal } from "./arch";

const mesh = {
  ...makeBox(1,1,1,{x:0,y:0,z:0}),
  positions: [[0,0,0],[1,0,0],[1,1,0],[0,0,0],[1,1,0],[0,1,0],
              [1,1,0],[2,1,0],[2,2,0],[1,2,0]] as [number,number,number][],
  indices:[0,1,2,3,4,5,6,7,8,6,8,9], edges:[], normals:[],
};
it("extrudes only the picked panel, across a split diagonal but never a point contact", () => {
  const face=extractCoplanarFaceRegion(mesh,0)!;
  const next=pushPullFaceLocal(mesh,face,1,true);
  expect(next.indices.slice(0,6)).toEqual([6,7,8,6,8,9]);
  expect(face.triangleIndices).toEqual([0,1]);
  expect(extractCoplanarFaceRegion(mesh,3)!.triangleIndices).toEqual([2,3]);
  expect(next.positions.every(([x,y,z])=> !z || (x<=1 && y<=1))).toBe(true);
});
it("does not drag an adjacent disconnected fan by a single coincident vertex", () => {
  const face=extractCoplanarFaceRegion(mesh,0)!;
  expect(()=>pushPullFaceLocal(mesh,face,1,false)).toThrow(/point contact/);
  const single={...mesh, indices:mesh.indices.slice(0,6), positions:mesh.positions.slice(0,6)};
  expect(pushPullFaceLocal(single,face,1,false).positions.every(p=>p[2]===1)).toBe(true);
});
it("does not close a small gap through Extend's coincident vertex hash", () => {
  const nearby=structuredClone(mesh);
  nearby.positions[6][0]+=0.00001;
  const face=extractCoplanarFaceRegion(nearby,0)!;
  expect(face.triangleIndices).toEqual([0,1]);
  expect(()=>pushPullFaceLocal(nearby,face,1,false)).toThrow(/small gap/);
});
it("keeps both triangles of the picked box face and moves only its plane", () => {
  const box=makeBox(4,3,2,{x:0,y:0,z:1});
  const top=extractCoplanarFaceRegion(box,2)!;
  expect(top.triangleIndices).toEqual([2,3]);
  expect(top.normal[2]).toBe(1);
  const next=pushPullFaceLocal(box,top,1,false);
  expect(next.positions).toEqual(box.positions.map(([x,y,z])=>[x,y,z===2?3:z]));
});
