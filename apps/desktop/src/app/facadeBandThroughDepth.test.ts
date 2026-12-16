import { expect, it } from "vitest";
import { facadeBandFromDrawing, facadeBandMesh } from "./facadeBand";

const source=(role:string,x1:number,y1:number,x2:number,y2:number,z:number)=>({
  world:[[x1,y1,z],[x2,y1,z],[x2,y2,z],[x1,y2,z],[x1,y1,z]] as [number,number,number][],
  evidence:{entityId:role,layer:"TOMO_FACADE_V1_A_"+role,originOffsetMetres:[0,0,0]},
});
const base=[
  source("PLAN_X",1,0,9,.24,4.2),source("ELEV",1,4.2,9,8.4,0),
  source("DATUM",0,4.2,.3,8.4,0),source("AP_ELEV",2.5,5.1,4,6.6,0),
];
it("the guarded bridge accepts full-depth plan evidence but never promotes a 10 mm recess candidate",()=>{
  const full=facadeBandFromDrawing([...base,source("AP_PLAN",2.5,0,4,.24,4.2)],"PLAN_X");
  const recess=facadeBandFromDrawing([...base,source("AP_PLAN",2.5,0,4,.01,4.2)],"PLAN_X");
  expect(full.ok).toBe(true);
  expect(recess).toEqual({ok:false,reason:"openings"});
  if(!full.ok)throw Error("unexpected full-depth refusal");
  expect(facadeBandMesh(full.spec,"TEST")).not.toBeNull();
});
