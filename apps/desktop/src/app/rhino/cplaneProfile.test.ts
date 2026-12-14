import {it,expect} from "vitest";
import type {CurveData} from "../../types/blueprint";
import {WORLD_FRONT_CPLANE,type CPlaneState} from "../../viewport/cplane";
import {cplaneProfile} from "./cplaneProfile";

const cp:CPlaneState={name:"3-Point",origin:[10,7,9],xAxis:[.6,.8,0],yAxis:[0,0,1]};
function rect(id:string,x:number,y:number):CurveData {
  return {id,kind:"Polyline",closed:true,points:[[0,0],[x,0],[x,y],[0,y]]
    .map(([u,v])=>({x:10+.6*u!,y:7+.8*u!,z:9+v!}))};
}
const wall=rect("outer",6,4), inner=rect("inner",2,1);
inner.points=inner.points.map(p=>({x:p.x+1.2,y:p.y+1.6,z:p.z+1}));

it("sends untouched world coordinates, order-independent roles and explicit closure",()=>{
  const before=structuredClone([inner,wall]);
  const plan=cplaneProfile([inner,wall],.3,cp);
  expect(plan).toEqual(cplaneProfile([wall,inner],.3,cp));
  expect(plan.placement).toEqual({origin:{x:10,y:7,z:9},x_axis:{x:.6,y:.8,z:0},
    y_axis:{x:0,y:0,z:1},normal:{x:.8,y:-.6,z:0}});
  expect([inner,wall]).toEqual(before);
  expect(plan.outer).toHaveLength(5);
  expect(plan.outer[0]).toEqual(plan.outer[4]);
  const explicit={...wall,points:[...wall.points,wall.points[0]!]};
  expect(cplaneProfile([explicit],.2,cp).outer).toEqual(plan.outer);
  // Rust must see any off-plane point and a bad frame, never a flattened version.
  const bad=structuredClone(inner);bad.points[1]!.x+=1e-5;
  expect(cplaneProfile([wall,bad],.2,cp).innerRings[0]![1]![0]).toBe(bad.points[1]!.x);
  expect(cplaneProfile([wall],.2,{...cp,xAxis:[2,0,0]}).placement.x_axis.x).toBe(2);
});

it("requires an explicit plane, positive thickness and authored closed polylines",()=>{
  for(const bad of [{...inner,closed:false},{...inner,kind:"Arc" as const},
    {...inner,id:wall.id},{...inner,points:inner.points.slice(0,2)}])
    expect(()=>cplaneProfile([wall,bad],.2,cp)).toThrow();
  expect(()=>cplaneProfile([wall],.2)).toThrow();
  expect(()=>cplaneProfile([wall],0,cp)).toThrow();
  expect(()=>cplaneProfile([wall],.2,{...cp,origin:[NaN,0,0]})).toThrow();
  expect(cplaneProfile([wall],.2,WORLD_FRONT_CPLANE).outer[1]![1]).toBe(wall.points[1]!.y);
});
