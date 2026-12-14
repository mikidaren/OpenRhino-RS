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
it("leaves closed, double, warped, nonorthogonal concave and ambiguous boundaries untouched",()=>{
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

function lPrism(axis:number) {
  const positions=([-1,1].flatMap(h=>[[0,0],[6,0],[6,1],[1,1],[1,4],[0,4]].map(([x,y])=>{
    const p:[number,number,number]=[0,0,0];
    p[axis]=h; p[(axis+1)%3]=x; p[(axis+2)%3]=y;
    return p;
  })));
  const indices:number[]=[];
  for(let i=0;i<6;i++){
    const j=(i+1)%6;
    indices.push(i,j,j+6,i,j+6,i+6);
  }
  for(const [a,b,c] of [[0,1,2],[0,2,3],[0,3,4],[0,4,5]])
    indices.push(c,b,a,a+6,b+6,c+6);
  return {...box,positions,indices,edges:[],normals:positions.map(():[number,number,number]=>[0,0,1])};
}
it("caps both L-prism halves without bridging the notch or dropping split vertices",()=>{
  for(const axis of [0,1,2]){
    const prism=lPrism(axis);
    for(const m of splitPatch(prism,{axis,value:0},[prism],{},["a","b"]).sceneMeshes){
      const before=structuredClone(m);
      const out=capAxis(m);
      expect(m).toEqual(before);
      expect(out).toMatchObject({id:m.id,layer:"壳",opacity:.6,edges:m.edges});
      expect(out.indices.slice(0,m.indices.length)).toEqual(m.indices);
      expect(out.positions.slice(0,m.positions.length)).toEqual(m.positions);
      expect(out.indices.length-m.indices.length).toBe(12*3);
      const stats=computeMeshStats(out);
      expect(stats.area).toBeCloseTo(38);
      expect(stats.volume).toBeCloseTo(9);
      expect(canMeasureVolume(out,stats.volume)).toBe(true);
    }
  }
});
it("rejects an inward L shell and a pinched elbow",()=>{
  const prism=lPrism(2);
  const [m]=splitPatch(prism,{axis:2,value:0},[prism],{},["a","b"]).sceneMeshes;
  expect(()=>capAxis({...m,indices:m.indices.slice().reverse()})).toThrow(/outward/);
  const pinched=structuredClone(m);
  for(const p of pinched.positions) p[0]*=1e-10;
  expect(()=>capAxis(pinched)).toThrow();
});
