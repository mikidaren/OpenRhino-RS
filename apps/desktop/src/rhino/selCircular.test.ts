import { expect, it } from "vitest";
import { executeGapFillR610Command } from "./gapFillR610";
import { scaleCurveAlongAxis } from "./interactive";
import type { CurveData } from "../types/blueprint";

it("SelCircular checks marked samples in 3D, including uneven spacing and a repeated end", () => {
  const circle: CurveData = { id:"circle", kind:"Circle", closed:true,
    points:[0,.3,1,1.2,2,3,4,5,5.5,0].map(t => ({
      x:7+5*Math.cos(t), y:-4+3*Math.sin(t), z:3+4*Math.sin(t),
    })),
  };
  const curves = [
    circle,
    {...scaleCurveAlongAxis(circle,[0,0,0],[1,0,0],2),id:"ellipse"},
    {...scaleCurveAlongAxis(circle,[0,0,0],[1,0,0],0),id:"flat"},
    {...circle,id:"warped",points:circle.points.map((p,i)=>i===3?{...p,z:p.z+.01}:p)},
    {...circle,id:"invalid",points:[]},
  ];
  const saved = JSON.stringify(curves);
  let selected: string[] = [];
  expect(executeGapFillR610Command("selcircular","",{curves,selectCurves:ids=>{selected=ids;}})).toBe(true);
  expect(selected).toEqual(["circle"]);
  expect(JSON.stringify(curves)).toBe(saved);
});
