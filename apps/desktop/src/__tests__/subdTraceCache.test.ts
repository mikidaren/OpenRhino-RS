import { seamCurves } from "../core/geometry/subdSeams";
import { refreshSubD } from "../app/rhino/refreshSubD";
import { subDCurtain } from "../app/rhino/subdCurtain";
import {it,expect} from "vitest";
import {assertSubDTraceCache} from "../core/geometry/subdTraceCache";
import {createSubDPlaneCage,subdCageToMesh,subdivideOnce} from "../core/geometry/subd";
it("checks a requested descendant, not unrelated positions, and accepts a deliberate refresh",()=>{
  const cage=createSubDPlaneCage(4,4,2,2);
  const mesh=subdCageToMesh(cage,"sheet");
  const cache={meshId:"sheet",mesh,zh:false};
  const resolved=subdivideOnce(subdivideOnce(cage)).vertices;
  const check=()=>assertSubDTraceCache(cage,cache,[[0,9,1]],resolved);
  mesh.positions[4][0]+=1;
  mesh.positions[9][0]+=0.5e-9;
  expect(check).not.toThrow();
  mesh.positions[9][0]+=2e-9;
  expect(check).toThrow(/RefreshSubD/);
  cache.mesh=subdCageToMesh(cage,"sheet");
  expect(check).not.toThrow();
});
it("blocks missing, foreign, truncated or nonfinite caches",()=>{
  const live={smooth:true,faces:[]};
  const cache={meshId:"a",zh:true};
  expect(()=>assertSubDTraceCache(live,cache,[[0]],[[0,0,0]])).toThrow(/RefreshSubD/);
  expect(()=>assertSubDTraceCache({...live,smooth:false},cache,[[0]],[[0,0,0]])).toThrow(/RefreshSubD/);
  for(const mesh of [{id:"b",positions:[[0,0,0]]},{id:"a",positions:[]},{id:"a",positions:[[NaN,0,0]]}] as {id:string;positions:[number,number,number][]}[])
    expect(()=>assertSubDTraceCache(live,{...cache,mesh},[[0]],[[0,0,0]])).toThrow();
});

for(const smooth of [false,true]) it(`guards ${smooth ? "L0" : "flat"} roof seams and panel heads until explicit refresh`,()=>{
  const cage={...createSubDPlaneCage(8,4,2,1,[0,0,6]),smooth,level:0};
  const mesh=subdCageToMesh(cage,"roof");
  cage.vertices[1][2]+=0.45;
  const cache={meshId:"roof",mesh,zh:false};
  const picks=[{meshId:"roof",controlComponent:{kind:"edge" as const,vertices:[0,1] as [number,number]}}];
  const before=structuredClone({cage,mesh});
  const panel=()=>subDCurtain("BaseZ=-3000mm Mode=Panels",picks,cage,"m",cache);
  expect(panel).toThrow(/RefreshSubD/);
  expect(()=>seamCurves(cage,[[0,1]],cache)).toThrow(/RefreshSubD/);
  expect(seamCurves(cage,[[2,5]],cache)).toHaveLength(1);
  cache.mesh=refreshSubD([mesh],[],["roof"],()=>cage)[0];
  expect(seamCurves(cage,[[0,1]],cache)[0].points.map(p=>p.z)).toEqual([6,6.45]);
  const wall=panel();
  expect(wall.cage.vertices.slice(0,2)).toEqual(wall.path[0].map(id=>cage.vertices[id]));
  expect(wall.cage.vertices.slice(2).map(p=>p[2])).toEqual([-3,-3]);
  expect(wall.maxGap).toBe(0);
  expect(wall.linked).toBe(false);
  expect({mesh,cage}).toEqual(before);
});

it("checks the second triangle's repeated corner without welding coincident geometry",()=>{
  const cage={...createSubDPlaneCage(8,4,1,1),smooth:false};
  const mesh=subdCageToMesh(cage,"roof");
  expect(mesh.positions[3]).toEqual(mesh.positions[0]);
  mesh.positions[3][2]+=0.1;
  expect(()=>seamCurves(cage,[[0,1]],{meshId:"roof",mesh,zh:true})).toThrow(/RefreshSubD/);
});
