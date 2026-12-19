import {describe,expect,it} from "vitest";
import {exactLineFromWorldPointsV2,isExplicitExactLineV2,prepareExactLineV2} from "./exactLineV2";

describe("Rust-owned exact Line input",()=>{
  it("recognizes the named route without hijacking a legacy bare command",()=>{
    expect(isExplicitExactLineV2("Line"," from = 0,0,0 To=1,0,0")).toBe(true);
    expect(isExplicitExactLineV2("Line","To=1,0,0")).toBe(true);
    expect(isExplicitExactLineV2("Line","")).toBe(false);
    expect(isExplicitExactLineV2("Box","From=0,0,0")).toBe(false);
  });
  it("converts document coordinates and honors named explicit units",()=>{
    expect(prepareExactLineV2("from = 1000, -25 cm, 0 TO = 2 m, 0, 3e2mm","mm","line-1"))
      .toEqual({type:"line",id:"line-1",start:{x:1,y:-0.25,z:0},end:{x:2,y:0,z:0.3}});
    expect(prepareExactLineV2("To=2,0,0 From=1,0,0","m","line-2")?.start).toEqual({x:1,y:0,z:0});
  });
  it.each(["","From=0,0,0","From=0,0,0 From=1,0,0","From=0,0 To=1,0,0","From=0,,0 To=1,0,0",
    "From=0,0,0 To=0mm,0,0","From=0,0,0 To=1e999,0,0","From=0,0,0 To=1,0,0 junk",
    "From=0,0,0 To=1,0,0 From=2,0,0","From=0,0,0 To=1,0,0\nBox","From=0,0,0 To=0.000000001 m,0,0",
    " ".repeat(2049)])("refuses nonrepresentable or malformed input: %j",(raw)=>{
    expect(prepareExactLineV2(raw,"mm","line-1")).toBeUndefined();
  });
  it("detaches world points and rejects invalid geometry and identifiers",()=>{
    const start={x:0,y:4,z:0},end={x:2,y:4,z:0};
    const command=exactLineFromWorldPointsV2(start,end,"curve:3");
    start.x=999;end.x=999;
    expect(command).toEqual({type:"line",id:"curve:3",start:{x:0,y:4,z:0},end:{x:2,y:4,z:0}});
    expect(exactLineFromWorldPointsV2({x:NaN,y:0,z:0},end,"x")).toBeUndefined();
    expect(exactLineFromWorldPointsV2({x:-Number.MAX_VALUE,y:0,z:0},{x:Number.MAX_VALUE,y:0,z:0},"x")).toBeUndefined();
    expect(exactLineFromWorldPointsV2(start,{x:999,y:5,z:0}," ")).toBeUndefined();
  });
});
