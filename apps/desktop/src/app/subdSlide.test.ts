import {expect,it} from "vitest";
import {createSubDBoxCage, createSubDCylinderCage, type SubDCage} from "../core/geometry/subd";
import {resolveCommandInput} from "../rhino/commands";
import {isNativeSubDEdit, stageNativeSubDEdit} from "./nativeSubDEdit";

const roof:SubDCage={...createSubDBoxCage(),vertices:[
  [0,-2,0],[1,-4,0],[2,-6,0],
  [0,0,0],[1,0,0],[2,0,0],
  [0,3,0],[1,3,0],[2,3,0],
],faces:[[0,1,4,3],[1,2,5,4],[3,4,7,6],[4,5,8,7]],creases:[[3,4]]};
type Edge=[number,number];
const strip:Edge[]=[[3,4],[4,5]];
async function slide(raw:string, edges=strip, cage=roof, units:"mm"|"m"="m") {
  const parsed=resolveCommandInput("Slide "+raw)!;
  if(!isNativeSubDEdit(parsed.spec.name)) throw Error("Slide is not a native edit");
  return stageNativeSubDEdit(parsed.spec.name,parsed.options,
    edges.map(vertices=>({meshId:"roof",controlComponent:{kind:"edge",vertices}})),new Map([["roof",cage]]),undefined,units);
}
it("moves once per authored vertex, absolute along unequal rails; no world delta",async()=>{
  const before=JSON.stringify(roof);
  const result=await slide("1 OffsetMode=Absolute");
  if(!result.ok)throw Error(result.message);
  const next=result.nextCages.get("roof")!;
  expect(next.vertices.slice(3,6)).toEqual([[0,-1,0],[1,-1,0],[2,-1,0]]);
  expect(next.creases).toEqual(roof.creases);
  expect(next.faces).toEqual(roof.faces);
  expect(JSON.stringify(roof)).toBe(before);
});
it("propagates a fraction independently of traversal direction",async()=>{
  const p=await slide(".25",[[5,4],[4,3]]);
  const n=await slide("-.25");
  if(!p.ok||!n.ok)throw Error("valid strips rejected");
  expect(p.nextCages.get("roof")!.vertices.slice(3,6).map(v=>v[1])).toEqual([-.5,-1,-1.5]);
  expect(n.nextCages.get("roof")!.vertices.slice(3,6).map(v=>v[1])).toEqual([.75,.75,.75]);
});
it("honors one selected edge and its non-axis-aligned crossing rails",async()=>{
  const cage=structuredClone(roof);
  cage.vertices[0]=[0,-3,4];
  const result=await slide("1 OffsetMode=Absolute",[[3,4]],cage);
  if(!result.ok)throw Error(result.message);
  const vertices=result.nextCages.get("roof")!.vertices;
  expect(vertices[3]![1]).toBeCloseTo(-.6);
  expect(vertices[3]![2]).toBeCloseTo(.8);
  expect(vertices[5]).toEqual(roof.vertices[5]);
});
it("slides a closed cylinder loop exactly once per shared vertex",async()=>{
  const cage=createSubDCylinderCage(4,10,8);
  const loop:Edge[]=Array.from({length:8},(_,i)=>[8+i,8+(i+1)%8]);
  const result=await slide("Distance=2 OffsetMode=Absolute",loop,cage);
  if(!result.ok)throw Error(result.message);
  expect(result.changed).toBe(8);
  expect(result.nextCages.get("roof")!.vertices.slice(8,16).every(p=>p[2]===-2)).toBe(true);
});
it("reports both sides before moving and refuses legacy world deltas",async()=>{
  const prompt=await slide("");
  if(prompt.ok)throw Error("unexpected default geometry edit");
  expect(prompt.message).toMatch(/At vertex 3.*0 m, -2 m, 0 m.*0 m, 3 m, 0 m/);
  for (const raw of ["1","0","-.5 Smoothness=.1",".25 Direction=Along",".2 Delta=1,0,0","Vertex=0","2 OffsetMode=Absolute","Infinity","-.1 OffsetMode=Other"]) {
    expect((await slide(raw)).ok,raw).toBe(false);
  }
});
it("refuses naked, stale, duplicate, turning, disconnected or branched edges",async()=>{
  const bad:Edge[][]=[[[0,1]],[[0,8]],[[3,4],[4,3]],[[3,4],[4,7]],[[3,4],[4,5],[4,7]]];
  for(const edges of bad) expect((await slide(".2",edges)).ok).toBe(false);
  expect((await slide(".2",[[8,9],[11,12]],createSubDCylinderCage(4,10,8))).ok).toBe(false);
});
it("rejects non-manifold topology and coincident rail endpoints without mutation",async()=>{
  const cage=structuredClone(roof);
  cage.faces.push([...cage.faces[0]!]);
  expect((await slide(".3",strip,cage)).ok).toBe(false);
  cage.faces.pop();
  cage.vertices[0]=cage.vertices[3]!;
  expect((await slide(".3",strip,cage)).ok).toBe(false);
  expect(cage.vertices[4]).toEqual([1,0,0]);
});
it("uses document lengths only in Absolute mode; explicit units win",async()=>{
  for(const [raw,y] of [["1",-.001],["1000",-1],["1m",-1],["-25cm",.25],["-1ft",.3048],["2in",-.0508],["1e2mm",-.1]] as const) {
    const r=await slide(raw+" OffsetMode=Absolute",strip,roof,"mm");
    if(!r.ok)throw Error(r.message);
    expect(r.nextCages.get("roof")!.vertices[3]![1]).toBeCloseTo(y,10);
  }
  const p=await slide("-.25",strip,roof,"mm");
  if(!p.ok)throw Error(p.message);
  expect(p.nextCages.get("roof")!.vertices[3]![1]).toBeCloseTo(.75);
  for(const raw of ["-.25mm","1inch OffsetMode=Absolute","1e999 OffsetMode=Absolute","0x1 OffsetMode=Absolute","1mm2 OffsetMode=Absolute"]) {
    expect((await slide(raw,strip,roof,"mm")).ok).toBe(false);
  }
});
