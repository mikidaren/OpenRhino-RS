import {expect,it} from "vitest";
import {resolveCommandInput} from "./commands";
import {explicitArrayComplete,rectangularArrayOffsets} from "./rectangularArray";

it("generates one bounded offset per non-original cell with signed directions",()=>{
  expect(rectangularArrayOffsets([3,2,1],[5,-7,0])).toEqual([[0,-7,0],[5,0,0],[5,-7,0],[10,0,0],[10,-7,0]]);
  expect(rectangularArrayOffsets([1,3,1],[0,2,0])).toEqual([[0,2,0],[0,4,0]]);
  for(const counts of [[100,100,1],[1,1,1],[2.1,2,1]] as [number,number,number][])
    expect(rectangularArrayOffsets(counts,[5,7,0])).toBeNull();
  expect(rectangularArrayOffsets([3,2,1],[5,0,0])).toBeNull();
});
it("requires explicit input rather than counting placeholders and preserves aliases",()=>{
  expect(explicitArrayComplete(resolveCommandInput("Array Count=3")!,"linear")).toBe(false);
  expect(explicitArrayComplete(resolveCommandInput("arrl Count=3")!,"linear")).toBe(false);
  expect(explicitArrayComplete(resolveCommandInput("LinearArray 3 5,0,0")!,"linear")).toBe(true);
  expect(explicitArrayComplete(resolveCommandInput("PolarArray Count=4")!,"polar")).toBe(false);
  expect(explicitArrayComplete(resolveCommandInput("ArrayPolar Count=4 Center=1,2,0 Angle=180")!,"polar")).toBe(true);
});
