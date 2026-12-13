import { describe, expect, it } from "vitest";
import { createExactOpenSubDLoftCage } from "../core/geometry/subdR7";
import type { Pt } from "../core/geometry/math";
const rows: Pt[][] = [
 [[0,0,0],[1,0,2],[4,0,0]],
 [[0,2,0],[1,2,2],[4,2,0]],
 [[1,5,1],[2,5,3],[5,5,1]],
];
describe("exact open SubD loft", () => {
 it("preserves matching knots and exposes boundary rails", () => {
  const result=createExactOpenSubDLoftCage(rows,{creaseRails:["start","end","start"]})!;
  expect(result.cage.vertices).toEqual(rows.flat());
  expect(result.cage.vertices[0]).not.toBe(rows[0]![0]);
  expect(result.cage.faces).toEqual([[0,1,4,3],[1,2,5,4],[3,4,7,6],[4,5,8,7]]);
  expect(result.rails).toEqual({start:[0,3,6],end:[2,5,8]});
  expect(result.cage.creases).toEqual([[0,3],[3,6],[2,5],[5,8]]);
 });
 it("rejects missing, mismatched, collapsed, closed and nonfinite profiles", () => {
  expect(createExactOpenSubDLoftCage(rows.slice(0,1))).toBeNull();
  expect(createExactOpenSubDLoftCage([rows[0]!,rows[1]!.slice(0,2)])).toBeNull();
  expect(createExactOpenSubDLoftCage([rows[0]!,rows[0]!])).toBeNull();
  expect(createExactOpenSubDLoftCage(rows.map(row=>[...row,row[0]!]))).toBeNull();
  expect(createExactOpenSubDLoftCage([rows[0]!,[[0,2,0],[1,2,Infinity],[4,2,0]]])).toBeNull();
  expect(createExactOpenSubDLoftCage([[[0,0,0],[2,0,0]],[[1,0,0],[3,0,0]]])).toBeNull();
 });
});
