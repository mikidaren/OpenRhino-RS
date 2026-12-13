import { expect,it } from "vitest";
import { createSubDBoxCage } from "../core/geometry/subd";
import { SubDRegionSession } from "./subdRegionSession";
import type { SubObjectSelection } from "../types/blueprint";

const grid={...createSubDBoxCage(),smooth:false,
  vertices:Array.from({length:16},(_,i):[number,number,number]=>[i%4,Math.floor(i/4),0]),
  faces:[0,1,2,4,5,6,8,9,10].map(i=>[i,i+1,i+5,i+4])};
const live=()=>grid;
const pick=(index:number,meshId="a"):SubObjectSelection=>({
  meshId,kind:"face",controlComponent:{kind:"face",index},
  normal:[0,0,1],centroid:[0,0,0],area:0,vertexIndices:[],triangleIndices:[777],
});
const base=[pick(1),pick(4),pick(7),pick(0,"b")];
const start=()=>{
  const s=SubDRegionSession.start(base,live);
  if (typeof s==="string") throw Error(s);
  return s;
};
it("requires explicit, valid, available boundary face IDs",()=>{
  expect(typeof SubDRegionSession.start([],live)).toBe("string");
  expect(typeof SubDRegionSession.start([{...pick(1),controlComponent:undefined}],live)).toBe("string");
  expect(typeof SubDRegionSession.start([pick(9)],live)).toBe("string");
  expect(typeof SubDRegionSession.start(base,()=>undefined)).toBe("string");
});
it("previews the clicked side only; cancel and accept do not edit the original cage",()=>{
  const s=start(), original=JSON.stringify(grid);
  expect(s.pick(pick(0),live)).toBeUndefined();
  const preview=s.selection("preview",live);
  expect(preview.slice(4).map(p=>p.controlComponent)).toEqual([0,3,6].map(i=>pick(i).controlComponent));
  expect(preview.slice(4).flatMap(p=>p.triangleIndices)).toEqual([0,1,6,7,12,13]);
  expect(s.selection("cancel",live)).toEqual(base);
  expect(s.pick(pick(2),live)).toBeUndefined();
  expect(s.selection("accept",live)).toHaveLength(10);
  expect(JSON.stringify(grid)).toBe(original);
});
it("rejects unseeded parents, stale cages and non-control hits without leaking partial results",()=>{
  const s=start();
  expect(s.pick(pick(2,"c"),live)).toBeTruthy();
  expect(s.pick({...pick(0),controlComponent:undefined},live)).toBeTruthy();
  expect(s.pick(pick(0),()=>({...grid}))).toBeTruthy();
  expect(s.selection("preview",live)).toEqual(base);
  s.pick(pick(0),live);
  expect(s.selection("accept",id=>id==="a"?grid:undefined)).toEqual(base.slice(0,3));
});
it("does not flood an unrelated island on the same object",()=>{
  const split={...grid,faces:[grid.faces[0]!,grid.faces[8]!]};
  const s=SubDRegionSession.start([pick(0)],()=>split);
  if(typeof s==="string") throw Error(s);
  expect(s.pick(pick(1),()=>split)).toBeTruthy();
  expect(s.selection("accept",()=>split)).toEqual([pick(0)]);
});
