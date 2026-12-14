import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { measureOutline } from "../ai/selectedOutline";

const outline = (xy: number[][]): CurveData => ({
  kind: "Polyline", closed: true,
  points: xy.map(([x,y,z = -1.25]) => ({ x: 1e9+x, y: 1e9+y, z })),
});

it("measures a clockwise concave survey ring without changing its closing vertex or winding", () => {
  const curve = outline([[0,0],[0,3],[2,3],[2,1],[4,1],[4,0],[0,0]]);
  const before = JSON.stringify(curve);
  expect(measureOutline(curve)).toEqual({ area: 8, z: -1.25, perimeter: 14, spanX: 4, spanY: 3 });
  expect(JSON.stringify(curve)).toBe(before);
});

it("rejects open, sampled, sloped and self-crossing outlines even with nonzero signed area", () => {
  const curve = outline([[0,0],[3,0],[3,2],[0,2]]);
  expect(measureOutline({ ...curve, closed: false })).toBeNull();
  expect(measureOutline({ ...curve, kind: "Circle" })).toBeNull();
  expect(measureOutline(outline([[0,0],[4,0],[4,2,0],[0,2]]))).toBeNull();
  expect(measureOutline(outline([[0,0],[4,2],[0,2],[2,0]]))).toBeNull();
});

it("counts the diagonal closing edge once and reports world-axis spans", () => {
  const curve = outline([[0,0],[3,0],[3,4]]);
  expect(measureOutline(curve)).toEqual({ area: 6, z: -1.25, perimeter: 12, spanX: 3, spanY: 4 });
});
