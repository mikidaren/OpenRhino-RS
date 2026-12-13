import { expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import { resolveCommandInput } from "../rhino/commands";
import { stageLegacyArray } from "./legacyArray";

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
