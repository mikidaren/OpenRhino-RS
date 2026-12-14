import { it,expect } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../../core/geometry/subd";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import { computeMeshStats } from "../../core/geometry/localOps";
import { splitPatch } from "./splitMesh";
import { capAxis } from "./capAxis";

const box={...subdCageToMesh({...createSubDBoxCage(2,2,2),smooth:false},"shell"),layer:"壳",opacity:0.6};
function halves(axis:number){
  return splitPatch(box,{axis,value:0},[box],{},["a","b"]).sceneMeshes;
}
it("caps both sides of each axial split, keeping authored side geometry and attributes",()=>{
  for(const axis of [0,1,2]) for(const mesh of halves(axis)){
    const original=structuredClone(mesh);
    const out=capAxis(mesh);
    expect(mesh).toEqual(original);
    expect(out.indices.slice(0,mesh.indices.length)).toEqual(mesh.indices);
    expect(out.positions.slice(0,mesh.positions.length)).toEqual(mesh.positions);
    expect(out.normals.slice(0,mesh.normals.length)).toEqual(mesh.normals);
    expect(out.edges).toEqual(mesh.edges);
    expect(out).toMatchObject({id:mesh.id,name:mesh.name,layer:"壳",opacity:.6});
    const stats=computeMeshStats(out);
    expect(stats.triangles).toBe(22);
    expect(stats.area).toBe(16);
    expect(stats.volume).toBe(4);
    expect(canMeasureVolume(out,stats.volume)).toBe(true);
  }
});
it("leaves closed, double, warped, concave and ambiguous boundaries untouched",()=>{
  const [m]=halves(2);
  const double={...m,indices:[] as number[]};
  for(let k=0;k<m.indices.length;k+=3){
    const tri=m.indices.slice(k,k+3);
    if(!tri.every(i=>m.positions[i][2]===1)) double.indices.push(...tri);
  }
  const concave=structuredClone(m), warped=structuredClone(m);
  for(const [target,axis] of [[concave,1],[warped,2]] as const) {
    for(const p of target.positions) if(p[0]===0 && p[1]===-1 && p[2]===0) p[axis]=.25;
  }
  const reversed=structuredClone(m);
  [reversed.indices[0],reversed.indices[1]]=[reversed.indices[1],reversed.indices[0]];
  for(const bad of [box,double,concave,warped,reversed]){
    const before=structuredClone(bad);
    expect(()=>capAxis(bad)).toThrow();
    expect(bad).toEqual(before);
  }
});
