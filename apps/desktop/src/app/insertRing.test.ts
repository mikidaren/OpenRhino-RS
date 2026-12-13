import {it,expect} from "vitest";
import {resolveCommandInput} from "../rhino/commands";
import {stageNativeSubDEdit} from "./nativeSubDEdit";
import {subdivisionEdgeKey,type SubDCage} from "../core/geometry/subd";
import {seamCurves} from "../core/geometry/subdSeams";

const strip:SubDCage={
 name:"strip",layer:"Default",level:2,smooth:false,color:[10,20,30],
 vertices:[[0,0,0],[1,0,0],[2,0,0],[3,0,0],[0,2,0],[1,3,0],[2,4,0],[3,5,0]],
 faces:[[0,1,5,4],[1,2,6,5],[2,3,7,6]],creases:[[0,4]],softCreases:[[5,1,3,0]],
};
type Edge=[number,number];
const full:Edge[]=[[1,5],[4,0],[2,6],[7,3]];
async function cut(args:string,edges=full,units:"mm"|"m"="mm"){
  const parsed=resolveCommandInput("InsertEdge "+args)!;
  return stageNativeSubDEdit("InsertEdge",parsed.options,edges.map(vertices=>({meshId:"a",
    controlComponent:{kind:"edge" as const,vertices}})),new Map([["a",strip]]),undefined,units);
}
it("splits one preselected ring at equal lengths instead of equal fractions",async()=>{
  const before=structuredClone(strip);
  const result=await cut("OffsetMode=Absolute Offset=1000");
  if(!result.ok) throw Error(result.message);
  const cage=result.nextCages.get("a")!;
  expect(cage.faces).toHaveLength(6);
  expect(cage.vertices.slice(8).map(p=>p[1])).toEqual([1,1,1,1]);
  expect(cage.creases).toHaveLength(2);
  expect(cage.softCreases![0]![3]).toBeCloseTo(1);
  expect(strip).toEqual(before);
});
it("keeps exactly the inserted authored edges for SubDSeams and smooth display",async()=>{
  const result=await cut("Offset=1m OffsetMode=Absolute");
  if(!result.ok)throw Error(result.message);
  const cage=result.nextCages.get("a")!;
  const edges=result.postSelection!.flatMap(p=>p.controlComponent?.kind==="edge"?[p.controlComponent.vertices]:[]);
  expect(new Set(edges.map(e=>subdivisionEdgeKey(...e))).size).toBe(3);
  expect(edges.flat().every(v=>v>=8)).toBe(true);
  expect(seamCurves(cage,edges).map(c=>c.points.length)).toEqual([2,2,2]);
  expect(seamCurves({...cage,smooth:true},edges).map(c=>c.points.length)).toEqual([5,5,5]);
});
it("preserves the seed direction and unitless proportional behavior",async()=>{
  const reversed=await cut("OffsetMode=Absolute Offset=1",[[5,1]],"m");
  const ratio=await cut("Ratio=.25");
  const bare=await cut("");
  if(!reversed.ok||!ratio.ok||!bare.ok)throw Error("valid ring rejected");
  const ys=(c:SubDCage)=>c.vertices.slice(8).sort((a,b)=>a[0]-b[0]).map(p=>p[1]);
  expect(ys(reversed.nextCages.get("a")!)).toEqual([1,2,3,4]);
  expect(ys(ratio.nextCages.get("a")!)).toEqual([.5,.75,1,1.25]);
  expect(ys(bare.nextCages.get("a")!)).toEqual([1,1.5,2,2.5]);
});
it("never expands a partial, duplicate or mixed strip",async()=>{
  for(const edges of [full.slice(0,2),[...full,full[0]!],[[1,5],[1,2]],[[1,6]]] as Edge[][])
    expect((await cut("",edges)).ok).toBe(false);
  const picks=["a","b"].map(meshId=>({meshId,controlComponent:{kind:"edge" as const,vertices:full[0]!}}));
  expect((await stageNativeSubDEdit("InsertEdge",{},picks,new Map([["a",strip],["b",strip]]))).ok).toBe(false);
});
it("rejects invalid options, unit confusion and reaching just the shortest rail",async()=>{
  for(const raw of ["Type=Loop","Mode=Range","OffsetMode=Absolute","OffsetMode=Absolute Offset=2000",
    "OffsetMode=Absolute Offset=50garbage","OffsetMode=Absolute Offset=-1","Offset=.2mm","Ratio=0.3 Offset=.2",
    "BothSides=Yes","Offset=Infinity","Offset=1"]) expect((await cut(raw)).ok,raw).toBe(false);
});
