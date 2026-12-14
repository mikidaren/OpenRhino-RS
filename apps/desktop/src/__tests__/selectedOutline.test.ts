import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { measureOutline, measureCourtyard, courtyardReading } from "../ai/selectedOutline";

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

const outer = outline([[0,0],[0,10],[10,10],[10,0],[0,0]]);
it("deducts one strictly enclosed concave courtyard in either selection order without changing the scene", () => {
  const hole = outline([[1,1],[1,4],[3,4],[3,2],[5,2],[5,1]]);
  const before = JSON.stringify([outer,hole]);
  for (const pair of [[outer,hole],[hole,outer]]) {
    expect(courtyardReading(pair)?.sources).toEqual([outer, hole]);
    expect(measureCourtyard(pair)).toEqual({ outer: 100, hole: 8, net: 92, z: -1.25 });
  }
  expect(JSON.stringify([outer,hole])).toBe(before);
});

it("makes no deduction for ambiguous selections or unsupported geometry", () => {
  const inner = outline([[2,2],[4,2],[3,4]]);
  for (const pair of [
    [outer], [outer,inner,inner], [outer,outer],
    [outer,outline([[0,2],[4,2],[3,4]])], [outer,outline([[-1,2],[4,2],[3,4]])],
    [outer,outline([[12,2],[14,2],[13,4]])], [outer,outline([[2,2,1],[4,2,1],[3,4,1]])],
    [outer,outline([[2,2],[6,6],[2,6],[4,2]])], [outer,{...inner,kind:"Circle" as const}],
  ]) expect(measureCourtyard(pair)).toBeNull();
});

const notched = outline([[0,0],[10,0],[10,10],[6,10],[6,4],[4,4],[4,10],[0,10]]);
it("deducts an opening in one wing of a concave outline in survey coordinates", () => {
  const hole = outline([[1,5],[1,9],[3,9],[3,5]]);
  expect(measureCourtyard([hole,notched])).toEqual({ outer: 88, hole: 8, net: 80, z: -1.25 });
  const roof = outline([[0,0],[10,0],[10,10],[6,6],[0,10]]);
  expect(measureCourtyard([roof,outline([[2,2],[4,2],[3,4]])])?.net).toBe(78);
});

it("rejects bridges across or along the notch despite every corner being inside", () => {
  for (const y of [7,4]) {
    expect(measureCourtyard([notched,outline([[2,1],[8,1],[8,y],[2,y]])])).toBeNull();
  }
  expect(measureCourtyard([notched,outline([[4.5,5],[5.5,5],[5,6]])])).toBeNull();
});
