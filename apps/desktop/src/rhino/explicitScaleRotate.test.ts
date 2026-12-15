import {expect,it} from "vitest";
import {explicitScaleRotate} from "./explicitScaleRotate";

it("preserves named and positional scalars and anchors",()=>{
  expect(explicitScaleRotate("Scale","2 10,1,0")).toEqual({value:2,pivot:[10,1,0]});
  expect(explicitScaleRotate("Scale","ScaleFactor=-2 Center=10,1,0")).toEqual({value:-2,pivot:[10,1,0]});
  expect(explicitScaleRotate("Rotate","90 10,1,0 0,-1,0")).toEqual({value:90,pivot:[10,1,0],rotateDeg:[0,-90,0]});
  expect(explicitScaleRotate("Rotate","Center=10,1,0 Degrees=90")).toEqual({value:90,pivot:[10,1,0],rotateDeg:[0,0,90]});
});
it("rejects omitted, malformed, duplicate or unsupported explicit values",()=>{
  for(const name of ["Scale","Rotate"] as const) {
    for(const input of ["","Center=10,1,0","?" ,"2 Center=bad","2 Center=0,,0","2 3","2 Unexpected=1"])
      expect(explicitScaleRotate(name,input)).toBeNull();
  }
  for(const input of ["Factor=0","Factor=bad","Factor=2 ScaleFactor=3","Factor=2 Axis=0,0,1"])
    expect(explicitScaleRotate("Scale",input)).toBeNull();
  for(const input of ["Angle=bad","Angle=2 Axis=1,1,0","Angle=2 Axis=0,0,0","Angle=2 Degrees=3"])
    expect(explicitScaleRotate("Rotate",input)).toBeNull();
});
