import { expect, it } from "vitest";
import { faceCopyOffset, isFaceCopyGrip } from "./faceCopyGrip";

it.each([0,1,2])("owns Alt copy on the Rhino face move axis %i", axis=>{
  expect(isFaceCopyGrip("move",axis,"face",false)).toBe(true);
});

it("keeps extrusion, rotation, scaling, edge/vertex and SketchUp gestures separate",()=>{
  for(const kind of ["extrude","rotate","scale","plane","center"])
    expect(isFaceCopyGrip(kind,2,"face",false)).toBe(false);
  expect(isFaceCopyGrip("move",2,"edge",false)).toBe(false);
  expect(isFaceCopyGrip("move",2,"vertex",false)).toBe(false);
  expect(isFaceCopyGrip("move",2,"face",true)).toBe(false);
  for(const axis of [-1,3,0.5,NaN]) expect(isFaceCopyGrip("move",axis,"face",false)).toBe(false);
});

it("keeps the actual three-axis displacement and rejects non-finite or zero movement",()=>{
  expect(faceCopyOffset([2,3,4],[7,3,4])).toEqual([5,0,0]);
  expect(faceCopyOffset([2,3,4],[2,-2,4])).toEqual([0,-5,0]);
  expect(faceCopyOffset([2,3,4],[2,3,1])).toEqual([0,0,-3]);
  expect(faceCopyOffset([2,3,4],[2,3,4])).toBeUndefined();
  expect(faceCopyOffset([2,3,4],[2,3,4.00001])).toBeUndefined();
  expect(faceCopyOffset([2,3,4],[Infinity,3,4])).toBeUndefined();
});
