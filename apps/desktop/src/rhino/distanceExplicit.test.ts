import {expect,it} from "vitest";
import {explicitDistance} from "./distanceExplicit";

it("measures exact named endpoints, independent of view or selection",()=>{
  expect(explicitDistance("From=0,0,0 To=2,0,0")).toEqual({from:[0,0,0],to:[2,0,0],length:2});
  expect(explicitDistance("to = 13, 24, 30 from=10,20,30")?.length).toBe(5);
  expect(explicitDistance("From=10,0,0 To=10010mm,0,0")?.length).toBeCloseTo(.01);
});
it.each(["","From=0,0,0","Start=0,0,0 To=2,0,0","From=0,0,0 To=bad","From=0,0,0 To=2,0",
  "From=0,0,0 From=2,0,0","From=0,,0 To=2,0,0","From=-1e308,0,0 To=1e308,0,0",
  "From=0,0,0 To=2,0,0 Scale=2"])("refuses invalid input %s, without guessing a point",raw=>{
  expect(explicitDistance(raw)).toBeNull();
});
