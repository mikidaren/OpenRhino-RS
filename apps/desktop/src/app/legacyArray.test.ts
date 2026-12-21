import { polarTransforms } from "../rhino/polarCopies";
import { standaloneTargets } from "./standaloneTargets";
import { includesCurveTargets } from "../rhino/translateCurves";
import { applyInteractiveTextInput, applyInteractivePoint, computeInteractivePreview, startInteractiveSession } from "../rhino/interactive";
import { expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import { resolveCommandInput } from "../rhino/commands";
import { stageArrayOffsets, stageLegacyArray } from "./legacyArray";

const mesh:TriMeshData={id:"m",name:"Shell",layer:"Roof",color:[1,2,3],positions:[[1,2,3]],normals:[[0,0,1]],
  edges:[],indices:[],metalness:.7,roughness:.3,opacity:.8};
const cage:SubDCage={vertices:[[1,2,3],[0,0,0],[1,0,0]],faces:[[0,1,2]],level:1,smooth:false,
  name:"Shell",layer:"Roof",color:[1,2,3],creases:[[0,1]]};
const curve:CurveData={id:"c",kind:"Line",layer:"Datum",points:[{x:0,y:0,z:0},{x:1,y:1,z:0}],closed:false};
const run=(args:string, meshes=[mesh], curves=[curve])=>stageLegacyArray(resolveCommandInput("Array "+args)!.options,
  meshes,curves,new Map([["m",cage]]),{},new Set(["m","c"]));

it("keeps one original, separate copies and matching editable cages",()=>{
  const result=run("");
  if(!result.ok) throw Error(result.error);
  expect(result.addedMeshes).toHaveLength(2);
  expect(result.addedCurves).toHaveLength(2);
  const cages=new Map(result.subdCages);
  expect(cages.size).toBe(3);
  expect(cages.get("m")).toBe(cage);
  result.addedMeshes.forEach((m,i)=>{
    const next=cages.get(m.id)!;
    expect(next.vertices[0]).toEqual([11+i*10,2,3]);
    expect(next.vertices[0]).toEqual(m.positions[0]);
    expect(next.creases).toEqual(cage.creases);
    expect(next.faces).not.toBe(cage.faces);
    expect(m.metalness).toBe(.7);
    expect(result.addedCurves[i].points[0].x).toBe(10+i*10);
  });
});
it("preserves a signed 3D step for curve-only selections",()=>{
  const r=run("Count=2 Step=-2,0,4",[]);
  if(!r.ok) throw Error(r.error);
  expect(r.addedCurves[0].points[0]).toEqual({x:-2,y:0,z:4});
});
it("rejects invalid input, empty selection and unbounded output",()=>{
  expect(run("",[],[]).ok).toBe(false);
  for(const args of ["Count=1","Count=2.5","Count=1001","Count=","Step=","Step=0,0,0","Step=3,,4","Step=1e309","Step=1,2","Count=bad"])
    expect(run(args).ok,args).toBe(false);
  expect(run("Count=1000",[],Array(6).fill(curve)).ok).toBe(false);
});

it("uses the same non-origin pivot for preview, mesh, authored cage and line",()=>{
  const sources=structuredClone({mesh,cage,curve});
  const steps=polarTransforms([2,1,0],4,360);
  const session=startInteractiveSession("ArrayPolar",{Count:"4"},["m","c"]);
  const staged=applyInteractivePoint(session,[2,1,0],"Default",[mesh]).session!;
  const preview=computeInteractivePreview(staged,[0,0,0],[mesh],[curve]);
  const result=stageArrayOffsets(steps,[mesh],[curve],new Map([["m",cage]]),{},new Set(["m","c"]));
  if (!result.ok) throw Error(result.error);
  const cages=new Map(result.subdCages);
  expect(cages.size).toBe(4);
  expect(preview.curves).toHaveLength(3);
  result.addedMeshes.forEach((copy,i)=>{
    expect(copy.positions).toEqual(preview.meshes[i].positions);
    expect(cages.get(copy.id)!.vertices[0]).toEqual(copy.positions[0]);
    expect(cages.get(copy.id)!.creases).toEqual(cage.creases);
    expect(result.addedCurves[i].points).toEqual(preview.curves[i].points);
  });
  expect(result.addedMeshes[0].positions[0][0]).toBeCloseTo(1);
  expect(result.addedMeshes[0].positions[0][1]).toBeCloseTo(0);
  expect(result.addedCurves[0].points[0].x).toBeCloseTo(3);
  expect(result.addedCurves[0].points[0].y).toBeCloseTo(-1);
  expect({mesh,cage,curve}).toEqual(sources);
});

it("ArrayLinear previews the same mixed, signed steps as explicit copy staging",()=>{
  const session=startInteractiveSession("ArrayLinear",{Items:"3"},["m","c"]);
  const picked=applyInteractivePoint(session,[3,4,5],"Default",[mesh]).session!;
  const preview=computeInteractivePreview(picked,[1,4,9],[mesh],[curve]);
  const result=stageLegacyArray(resolveCommandInput("ArrayLinear Count=3 Step=-2,0,4")!.options,
    [mesh],[curve],new Map([["m",cage]]),{},new Set(["m","c"]));
  if(!result.ok) throw Error(result.error);
  expect(preview.curves.map(c=>c.points)).toEqual(result.addedCurves.map(c=>c.points));
  expect(preview.meshes.map(m=>m.positions)).toEqual(result.addedMeshes.map(m=>m.positions));
});

it("never stages a partial or redirected selection or a linked owner",()=>{
  const ids=["m","c"];
  const check=(selected=ids, editable=ids, blocks=new Map<string,string>(), history=new Map<string,string>(), previews:{id:string}[]=[]) =>
    standaloneTargets(ids, selected, editable, blocks, history, previews);
  expect(check(["c","m"])).toBe(true);
  expect(check(["m","other"])).toBe(false);
  expect(check(ids,["m"])).toBe(false);
  expect(check(ids,["m","m"])).toBe(false);
  expect(check(ids,ids,new Map([["c","owner"]]))).toBe(false);
  for(const link of [["m","other"],["other","c"]] as [string,string][])
    expect(check(ids,ids,new Map(),new Map([link]))).toBe(false);
  expect(check(ids,ids,new Map(),new Map(),[{id:"m"}])).toBe(false);
  expect(standaloneTargets(ids,ids,ids,new Map(),new Map(),[],[{ids:["m","elsewhere"]}])).toBe(false);
});

it("ArrayLinear accepts curves, rejects invalid Items and previews every copy inside the geometry budget",()=>{
  expect(includesCurveTargets("ArrayLinear")).toBe(true);
  const session=startInteractiveSession("ArrayLinear",{Items:"3"},["m","c"]);
  const input=(text:string)=>applyInteractiveTextInput(session,text,[0,0,0],"Default",[mesh]).session!;
  for(const text of ["1","3.5","Count=1001","Items=bad"]) expect(input(text).options.Items).toBe("3");
  const picked=applyInteractivePoint(input("Count=1000"),[0,0,0],"Default",[mesh]).session!;
  const preview=computeInteractivePreview(picked,[1,0,0],[mesh],[curve]);
  expect(preview.curves).toHaveLength(999);
  expect(preview.meshes).toHaveLength(999);
  expect(preview.curves[preview.curves.length-1]!.points[0].x).toBe(999);
});

it("does not present or stage a misleading partial interactive preview above budget",()=>{
  const large={...curve,points:Array.from({length:1000},()=>({...curve.points[0]!}))};
  const session=startInteractiveSession("ArrayLinear",{Items:"300"},["c"]);
  const picked=applyInteractivePoint(session,[0,0,0],"Default",[]).session!;
  const preview=computeInteractivePreview(picked,[1,0,0],[],[large]);
  expect(preview.curves).toEqual([]);
  expect(preview.dimensionLabel).toMatch(/reduce the count or selection/i);
  const result=stageLegacyArray({Count:"300",Step:"1,0,0"},[],[large],new Map(),{},new Set(["c"]),true);
  expect(result).toMatchObject({ok:false,error:expect.stringMatching(/preview every copy/i)});
});
