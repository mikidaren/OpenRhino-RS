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
