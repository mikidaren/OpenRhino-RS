import {expect,it} from "vitest";
import {rectangleInsetGeometry} from "./rectangleInsetPull";

const xy=[[0,0],[4,0],[4,4],[0,4]];
const square=xy.map(([x,y])=>({x:(x-y)*Math.SQRT1_2,y:(x+y)*Math.SQRT1_2,z:0}));
it("does not accept finite signed height that overflows wall area or produces fallback normals",()=>{
  expect(rectangleInsetGeometry(square,0.5,7e307)).toBeNull();
  expect(rectangleInsetGeometry(square,0.5,-7e307)).toBeNull();
  expect(rectangleInsetGeometry(square,0.5,1e39)).toBeNull(); // finite CPU math, infinite GPU coordinate
  expect(rectangleInsetGeometry(square,0.5,2)).not.toBeNull();
  expect(rectangleInsetGeometry(square,0.5,-2)).not.toBeNull();
});
