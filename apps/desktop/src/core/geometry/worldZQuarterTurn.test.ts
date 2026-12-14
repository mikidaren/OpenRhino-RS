import { expect, it } from "vitest";
import { affinePointTransform, transformMeshLocal } from "./localOps";
import { makeBox } from "./meshBuilders";
import type { Pt } from "./math";

it.each([
  [90,0,6], [-270,0,6], [180,-6,0], [-180,-6,0], [270,0,-6], [-90,0,-6],
])("keeps exact world Z %i° axis-aligned, including elevation", (angle,x,y) => {
  const map=affinePointTransform({rotateDeg:[0,0,angle]});
  expect(map([6,0,3.3])).toEqual([x,y,3.3]);
});

it("preserves the pivot, transform order, normals and both representations of box corners", () => {
  const point=affinePointTransform({
    rotateDeg:[0,0,90],pivot:[2,1,-4],scale:[2,1,1],translate:[1,3,0],
  });
  expect(point([5,3,3.3])).toEqual([1,10,3.3]);
  const box=makeBox(6,0.2,3.3,{x:3,y:0.1,z:1.65});
  const result=transformMeshLocal(box,{rotateDeg:[0,0,90]});
  const turn=([x,y,z]:Pt):Pt=>[0-y,x,z];
  expect(result.positions).toEqual(box.positions.map(turn));
  expect(result.edges).toEqual(box.edges.map(turn));
  for (let i=0;i<result.normals.length;i++) {
    const normal=turn(box.normals[i]);
    result.normals[i].forEach((v,k)=>expect(v).toBeCloseTo(normal[k],12));
  }
});

it("does not snap off-axis rotations or near-quarter angles", () => {
  for (const angle of [37,89.999999999,-90.000000001]) {
    const [x,y]=affinePointTransform({rotateDeg:[0,0,angle]})([6,0,1]);
    expect(x).toBe(6*Math.cos(angle*Math.PI/180));
    expect(y).toBe(6*Math.sin(angle*Math.PI/180));
    expect(x).not.toBe(0);
  }
  const p=affinePointTransform({rotateDeg:[90,0,90]})([0,1,0]);
  expect(p[2]).toBeCloseTo(1,12);
});
