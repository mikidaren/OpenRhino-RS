import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { whatCurveLabel } from "./circularSamples";
import { scaleCurveAlongAxis } from "./interactive";

it("only relabels the non-circular sample set; no invented ellipse or rename", () => {
  const circle: CurveData = { kind:"Circle", closed:true,
    points:Array.from({length:64},(_,i)=>({x:Math.cos(i*Math.PI/32),y:Math.sin(i*Math.PI/32),z:0})) };
  const copy = scaleCurveAlongAxis(circle,[0,0,0],[1,0,0],2);
  const before = structuredClone(copy);
  expect(whatCurveLabel(circle,false).type).toBe("Circle curve");
  expect(whatCurveLabel(copy,false)).toEqual({name:"Curve",type:"non-circular sampled curve"});
  expect(whatCurveLabel({...copy,name:"开口-02"},true)).toEqual({name:"开口-02",type:"非圆闭合采样曲线"});
  expect(copy).toEqual(before);
  expect(whatCurveLabel({...copy,kind:"Polyline"},false).type).toBe("Polyline curve");
});
