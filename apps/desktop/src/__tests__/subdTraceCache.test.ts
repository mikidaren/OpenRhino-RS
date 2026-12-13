import {it,expect} from "vitest";
import {assertSubDTraceCache} from "../core/geometry/subdTraceCache";
import {createSubDPlaneCage,subdCageToMesh,subdivideOnce} from "../core/geometry/subd";
it("checks a requested descendant, not unrelated positions, and accepts a deliberate refresh",()=>{
  const cage=createSubDPlaneCage(4,4,2,2);
  const mesh=subdCageToMesh(cage,"sheet");
  const cache={meshId:"sheet",mesh,zh:false};
  const resolved=subdivideOnce(subdivideOnce(cage)).vertices;
  const check=()=>assertSubDTraceCache(cage,2,cache,[[0,9,1]],resolved);
  mesh.positions[4][0]+=1;
  mesh.positions[9][0]+=0.5e-9;
  expect(check).not.toThrow();
  mesh.positions[9][0]+=2e-9;
  expect(check).toThrow(/RefreshSubD/);
  cache.mesh=subdCageToMesh(cage,"sheet");
  expect(check).not.toThrow();
});
it("blocks missing, foreign, truncated or nonfinite smooth caches; skips flat soup and unrefined cages",()=>{
  const live={smooth:true};
  const cache={meshId:"a",zh:true};
  expect(()=>assertSubDTraceCache(live,2,cache,[[0]],[[0,0,0]])).toThrow(/RefreshSubD/);
  expect(()=>assertSubDTraceCache({smooth:false},0,cache,[[0]],[[0,0,0]])).not.toThrow();
  expect(()=>assertSubDTraceCache(live,0,cache,[[0]],[[0,0,0]])).not.toThrow();
  for(const mesh of [{id:"b",positions:[[0,0,0]]},{id:"a",positions:[]},{id:"a",positions:[[NaN,0,0]]}] as {id:string;positions:[number,number,number][]}[])
    expect(()=>assertSubDTraceCache(live,2,{...cache,mesh},[[0]],[[0,0,0]])).toThrow();
});
