import { it, expect } from "vitest";
import { createSubDBoxCage } from "../core/geometry/subd";
import { SubDChainSession } from "./subdChainSession";

const cage = {...createSubDBoxCage(), smooth:true, level:2};
const first = cage.faces[0]!;
const edge = (a=first[0]!, b=first[1]!) => [a,b] as const;
const current = () => cage;
const begin = () => new SubDChainSession("ring", [], new Map([["m",cage]]));

it("previews smooth control paths and confirms real IDs only", () => {
  const s = begin();
  expect(s.pick("m", edge(), false, current)).toBeUndefined();
  const preview = s.selection("preview",current);
  expect(preview).toHaveLength(4);
  expect(preview.filter(p=>p.chainSeed)).toHaveLength(1);
  expect(preview.every(p=>p.controlComponent?.kind==="edge" && p.controlPath?.length===5 && !p.triangleIndices.length)).toBe(true);
  expect(s.selection("accept",current).some(p=>p.chainSeed)).toBe(false);
  expect(s.selection("cancel",current)).toEqual([]);
});
it("retains overlapping groups until both seeds are removed", () => {
  const s = begin();
  const second = edge(first[2],first[3]);
  s.pick("m",edge(),false,current);
  s.pick("m",second,false,current);
  expect(s.selection("preview",current).filter(p=>p.chainSeed)).toHaveLength(2);
  s.pick("m",edge(first[1],first[0]),true,current);
  expect(s.selection("accept",current)).toHaveLength(4);
  s.pick("m",second,true,current);
  expect(s.selection("accept",current)).toHaveLength(0);
});
it("restores existing picks, ignores stale/locked cages, rejects diagonals", () => {
  const s = begin();
  s.pick("m",edge(),false,current);
  const base = s.selection("accept",current).slice(0,1);
  const next = new SubDChainSession("loop",base,new Map([["m",cage]]));
  expect(next.pick("m",edge(first[0],first[2]),false,current)).toBeTruthy();
  expect(next.pick("m",edge(),false,()=>undefined)).toBeTruthy();
  expect(next.selection("cancel",current)).toEqual(base);
  expect(s.selection("accept",()=>({...cage}))).toEqual([]);
  expect(s.selection("accept",()=>undefined)).toEqual([]);
});

it("face-loop highlights one shared seed but accepts only authored face IDs",()=>{
  const s = new SubDChainSession("face",[],new Map([["m",cage]]));
  expect(s.pick("m",edge(),false,current)).toBeUndefined();
  const preview=s.selection("preview",current);
  expect(preview.filter(p=>p.chainSeed)).toHaveLength(1);
  const faces=s.selection("accept",current);
  expect(faces).toHaveLength(4);
  expect(faces.every(p=>p.controlComponent?.kind==="face" && p.triangleIndices.length===32)).toBe(true);
  expect(new Set(faces.flatMap(p=>p.triangleIndices)).size).toBe(128);
  expect(s.selection("cancel",current)).toEqual([]);
  s.pick("m",edge(),true,current);
  expect(s.selection("preview",current)).toEqual([]);
});
it("overlapping face strips dedupe by parent and authored face, not display triangle",()=>{
  const s = new SubDChainSession("face",[],new Map([["m",cage],["other",cage]]));
  s.pick("m",edge(),false,current);
  s.pick("m",edge(first[1],first[2]),false,current);
  s.pick("other",edge(),false,current);
  expect(s.selection("accept",current)).toHaveLength(10);
  s.pick("m",edge(),true,current);
  expect(s.selection("accept",current)).toHaveLength(8);
  expect(s.selection("accept",id=>id==="other"?cage:undefined)).toHaveLength(4);
});
