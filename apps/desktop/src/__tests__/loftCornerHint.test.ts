import { expect, it } from "vitest";
import { mismatchedRectangleOrder } from "../core/blueprint/loftCornerHint";
import type { CurveData } from "../types/blueprint";

const a: CurveData = { kind: "Rectangle", closed: true,
  points: [[-2,-1],[2,-1],[2,1],[-2,1]].map(([x,y]) => ({x,y,z:7})) };
const profile = (ids: number[]): CurveData => ({ kind: "Polyline", closed: true,
  points: ids.map(i => ({...a.points[i], z: 11})) });

it("flags shifted or reversed rectangles, without modifying an intentional twist", () => {
  expect(mismatchedRectangleOrder([a, profile([0,1,2,3])])).toBe(false);
  for (const order of [[1,2,3,0],[2,3,0,1],[0,3,2,1],[0,3,2,1,0]]) {
    const b = profile(order);
    expect(mismatchedRectangleOrder([a, b])).toBe(true);
    expect(b).toEqual(profile(order));
  }
});

it("ignores different footprints, crossings, non-rectangles and longer lofts", () => {
  const b = profile([1,2,3,0]);
  expect(mismatchedRectangleOrder([a,b,b])).toBe(false);
  expect(mismatchedRectangleOrder([a,profile([1,3,2,0])])).toBe(false);
  expect(mismatchedRectangleOrder([a,{...b,closed:false}])).toBe(false);
  expect(mismatchedRectangleOrder([a,{...b,kind:"Circle"}])).toBe(false);
  expect(mismatchedRectangleOrder([a,{...b,points:b.points.map(p=>({...p,x:p.x+.01}))}])).toBe(false);
  b.points[0].z += .01;
  expect(mismatchedRectangleOrder([a,b])).toBe(false);
});
