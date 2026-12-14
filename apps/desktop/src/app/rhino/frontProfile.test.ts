import {it,expect} from "vitest";
import type {CurveData} from "../../types/blueprint";
import {frontProfile} from "./frontProfile";

const poly=(id:string,ring:number[][]):CurveData=>({
  id,kind:"Polyline",closed:true,points:ring.map(([x,z])=>({x:1e8+x!,y:7,z:9+z!}))
});
const wall=poly("a",[[0,0],[6,0],[6,4],[0,4],[0,0]]);
const opening=poly("b",[[2,1],[4,1],[4,2],[2,2]]);
it("retains world coordinates and role regardless of click order",()=>{
  const result=frontProfile([opening,wall],.2);
  expect(result).toEqual(frontProfile([wall,opening],.2));
  expect(result.outer).toEqual([[0,0],[6,0],[6,4],[0,4]]);
  expect(result.inner).toEqual([[2,1],[4,1],[4,2],[2,2]]);
  expect(result.placement).toEqual({origin:{x:1e8,y:7,z:9},x_axis:{x:1,y:0,z:0},
    y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}});
  expect(wall.points).toHaveLength(5);
});
it("rejects oblique, displaced or unvalidated input rather than flattening",()=>{
  for(const bad of [wall,{...opening,closed:false},{...opening,kind:"Arc" as const},
    ...[1,4].map(n=>({...opening,points:opening.points.map((p,i)=>({...p,y:i<n ? p.y+1e-10:p.y}))}))])
    expect(()=>frontProfile([wall,bad],.2)).toThrow();
  expect(()=>frontProfile([opening],.2)).toThrow();
  expect(()=>frontProfile([opening,wall],-.2)).toThrow();
});
