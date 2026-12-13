import { expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../../core/geometry/subd";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import { subPt, crossPt, dotPt } from "../../core/geometry/math";
import type { TriMeshData } from "../../types/blueprint";
import { splitPatch, splitPlane } from "./splitMesh";

const source={...subdCageToMesh({...createSubDBoxCage(2,2,2),smooth:false},"source"),opacity:0.6,layer:"壳"};
const z=(value:number)=>({axis:2,value});
const apply=(mesh:TriMeshData,value:number)=>splitPatch(mesh,z(value),[mesh],{},["a","b"]);
function area(mesh:TriMeshData) {
  let sum=0;
  for(let i=0;i<mesh.indices.length;i+=3){
    const [a,b,c]=mesh.indices.slice(i,i+3).map(j=>mesh.positions[j]);
    const n=crossPt(subPt(b,a),subPt(c,a));
    expect(dotPt(n,mesh.normals[mesh.indices[i]])).toBeGreaterThan(0);
    sum+=Math.hypot(...n)/2;
  }
  return sum;
}
it("clips the surfaces and display edges, not centroids; no cap or volume",()=>{
  const before=structuredClone(source);
  const patch=apply(source,0);
  expect(patch.selectedMeshIds).toEqual(["a","b"]);
  const cuts=patch.sceneMeshes.map((mesh,i)=>{
    expect(mesh.opacity).toBe(.6);
    expect(mesh.layer).toBe("壳");
    expect(mesh.positions.every(p=>i?p[2]<=0:p[2]>=0)).toBe(true);
    expect(mesh.edges.every(p=>i?p[2]<=0:p[2]>=0)).toBe(true);
    expect(mesh.edges.length).toBe(32); // 4 rim, 4 clipped vertical, 8 section segments
    expect(area(mesh)).toBeCloseTo(12,10);
    expect(canMeasureVolume(mesh,4)).toBe(false);
    return [...new Set(mesh.positions.filter(p=>p[2]===0).map(p=>p.join(",")))].sort();
  });
  expect(cuts[0]).toHaveLength(8);
  expect(cuts[0]).toEqual(cuts[1]);
  expect(source).toEqual(before);
});
it("requires explicit plane, supports document units, preserves total area off center",()=>{
  const plane=splitPlane("Point=450, 0, 0 Axis=X","mm");
  expect(plane).toEqual({axis:0,value:0.45});
  const parts=splitPatch(source,plane,[source],{},["a","b"]).sceneMeshes;
  expect(area(parts[0])+area(parts[1])).toBeCloseTo(area(source),10);
  for(const raw of ["","Axis=X","Axis=ZZ Point=0,0,0","Axis=X Point=1ft,0,0 Foo=Yes","Axis=Y Point=0,NaN,0"])
    expect(()=>splitPlane(raw,"m")).toThrow();
});
it("rejects misses, vertex hits, slivers, invalid data and ID collisions",()=>{
  for(const v of [2,1,1-1e-10,NaN]) expect(()=>apply(source,v)).toThrow();
  expect(()=>apply({...source,indices:[1,1,2]},0)).toThrow();
  expect(()=>apply({...source,indices:[0,1,999]},0)).toThrow();
  expect(()=>apply({...source,vertexColors:[]},0)).toThrow();
  expect(()=>splitPatch(source,z(0),[source],{},["source","b"])).toThrow();
});
