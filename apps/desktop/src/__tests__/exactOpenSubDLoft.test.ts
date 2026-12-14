import { describe, expect, it } from "vitest";
import { createCheckedSubDLoftCage, createExactOpenSubDLoftCage, createSubDLoftCage } from "../core/geometry/subdR7";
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

it("checks every exact and resampled panel, preserving RGB and genuine three-dimensional lofts",()=>{
  const profiles:Pt[][]=[[[0,0,7],[4,0,7]],[[0,1,7],[3,1,7]],[[4,2,7],[0,2,7]]];
  const options={closed:false, color:[120,145,165] as Pt};
  expect(createExactOpenSubDLoftCage(profiles,options)).toBeNull();
  expect(createCheckedSubDLoftCage(profiles,options)).toBeNull();
  expect(createSubDLoftCage(profiles,options).faces).toHaveLength(2);
  profiles[2][0][2]=8;
  expect(createExactOpenSubDLoftCage(profiles,options)?.cage.color).toEqual(options.color);
  expect(createCheckedSubDLoftCage(profiles,options)).toEqual(createSubDLoftCage(profiles,options));
  profiles[2]=[[0,2,7],[4,2,7]];
  expect(createCheckedSubDLoftCage(profiles,options)?.color).toEqual(options.color);
});

it("never substitutes demo profiles or drops collapsed command rows",()=>{
  expect(createCheckedSubDLoftCage([],{})).toBeNull();
  const tiny:Pt[]=[[0,0,0],[1e-10,0,0]];
  expect(createCheckedSubDLoftCage([rows[0],tiny],{closed:false})).toBeNull();
  expect(createCheckedSubDLoftCage([rows[0],tiny,rows[1]],{closed:false})).toBeNull();
  expect(createSubDLoftCage().faces.length).toBeGreaterThan(0);
});

it("rejects a later zero-area strip or a pinched final station, not just an empty loft",()=>{
  const a:Pt[]=[[0,0,0],[4,0,0]], b:Pt[]=[[0,1,0],[4,1,0]];
  const folded:Pt[]=[[1,1,0],[5,1,0]];
  const pinched:Pt[]=[[0,2,0],[4,1,0]];
  for (const last of [folded,pinched]) {
    expect(createCheckedSubDLoftCage([a,b,last],{closed:false})).toBeNull();
    expect(createExactOpenSubDLoftCage([a,b,last])).toBeNull();
  }
  const lifted:Pt[]=[[1,1,0.001],[5,1,0.001]];
  expect(createExactOpenSubDLoftCage([a,b,lifted])?.cage.faces).toHaveLength(2);
  expect(createCheckedSubDLoftCage([a,b,lifted],{closed:false})?.faces).toHaveLength(2);
});
