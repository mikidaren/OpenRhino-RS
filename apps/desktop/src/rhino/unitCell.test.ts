import { expect, it } from "vitest";
import type { CurveData, InteractiveSessionState as Session } from "../types/blueprint";
import { WORLD_FRONT_CPLANE } from "../viewport/cplane";
import { beginCell } from "./unitCell";
import { applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, finishInteractiveSession } from "./interactive";

const line:CurveData = {id:"a",points:[{x:1,y:2,z:3},{x:0,y:0,z:0}],kind:"Line",closed:false};
const start = ()=>beginCell({...WORLD_FRONT_CPLANE,origin:[40,-6,9]},[],[line]).session!;
const text = (s:Session,v:string)=>applyInteractiveTextInput(s,v,[0,0,0],"Default",[],"mm").session!;

it("projects signed spacing to the active CPlane; accepts only after Enter",()=>{
  let s=["2","2","1"].reduce(text,start());
  s=applyInteractivePoint(s,[100,50,5],"Default",[]).session!;
  const preview=computeInteractivePreview(s,[103,30,3],[]);
  expect(preview.curves.map(c=>c.points[0])).toEqual([{x:1,y:2,z:1},{x:4,y:2,z:3},{x:4,y:2,z:1}]);
  s=applyInteractivePoint(s,[103,30,3],"Default",[]).session!;
  expect(computeInteractivePreview(s,[0,0,0],[]).curves).toEqual(preview.curves);
  expect(finishInteractiveSession(s,"Default").cellEdit?.offsets).toEqual([[0,0,-2],[3,0,0],[3,0,-2]]);
});

it("allows one axis with document units and rejects unsupported levels",()=>{
  const s=["1","3"].reduce(text,start());
  expect(text(s,"2")).toBe(s);
  const staged=["1","0,0","0,1500"].reduce(text,s);
  expect(finishInteractiveSession(staged,"Default").cellEdit?.offsets).toEqual([[0,0,1.5],[0,0,3]]);
});

it("guards empty, oversized, coincident and invalid input before preview",()=>{
  expect(beginCell(WORLD_FRONT_CPLANE,[],[]).status).toBe("cancel");
  const s=start();
  for (const v of ["0","-1","1.2","Infinity","1001"]) expect(text(s,v)).toBe(s);
  const x=text(s,"100");
  expect(text(x,"100")).toBe(x);
  const first=["2","2","1","0,0"].reduce(text,s);
  expect(text(first,"0,5")).toBe(first);
  expect(finishInteractiveSession(first,"Default").status).toBe("continue");
});
