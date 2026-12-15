import { it,expect } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../../core/geometry/subd";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import { computeMeshStats } from "../../core/geometry/localOps";
import { splitPatch } from "./splitMesh";
import { capAxis } from "./capAxis";
import { extrudeCurveMesh } from "../../core/geometry/meshBuilders";
import { toVec3, type Pt } from "../../core/geometry/math";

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

function straightTube(axis: number, signedHeight: number) {
  const points=[[0,0],[2,0],[2,3],[0,3]].map(([x,y])=>{
    const p:Pt=[0,0,0];
    p[(axis+1)%3]=x;
    p[(axis+2)%3]=y;
    return toVec3(p);
  });
  const direction:Pt=[0,0,0]; direction[axis]=signedHeight;
  const mesh=extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3(direction),false);
  return {...mesh,id:"tube",name:"Original tube",layer:"shell",opacity:.6};
}

it("caps both opposite ends of a straight rectangular tube along every world axis and height sign",()=>{
  for(const axis of [0,1,2]) for(const height of [4,-4]){
    const shell=straightTube(axis,height), original=structuredClone(shell);
    const open=computeMeshStats(shell);
    expect(open.area).toBeCloseTo(40,10);
    expect(canMeasureVolume(shell,open.volume)).toBe(false);
    const solid=capAxis(shell), stats=computeMeshStats(solid);
    expect(shell).toEqual(original);
    expect(solid).toMatchObject({id:shell.id,name:shell.name,layer:shell.layer,opacity:.6,edges:shell.edges});
    expect(solid.indices.slice(0,shell.indices.length)).toEqual(shell.indices);
    expect(solid.positions.slice(0,shell.positions.length)).toEqual(shell.positions);
    expect(solid.normals.slice(0,shell.normals.length)).toEqual(shell.normals);
    expect(stats.triangles).toBe(12);
    expect(stats.area).toBeCloseTo(52,10);
    expect(stats.volume).toBeCloseTo(24,10);
    expect(canMeasureVolume(solid,stats.volume)).toBe(true);
  }
});

it("does not partially cap an offset, tapered, holed, inverted or multi-opening non-prism shell",()=>{
  const shell=straightTube(2,4);
  const movedEnd={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x+(z===4?.25:0),y,z])};
  const taperedEnd={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x===2&&z===4?1.7:x,y,z])};
  const warpedEnd={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x,y,x===2&&y===3&&z===4?4.125:z])};
  const holed={...shell,indices:shell.indices.slice(3)};
  const reversed={...shell,indices:shell.indices.map((v,i,a)=>i%3===1?a[i+1]:i%3===2?a[i-1]:v)};
  const [half]=halves(2);
  const disjoint={...half,positions:[...half.positions,...half.positions.map(([x,y,z]):Pt=>[x+10,y,z])],
    normals:[...half.normals,...half.normals],indices:[...half.indices,...half.indices.map(i=>i+half.positions.length)]};
  for(const input of [movedEnd,taperedEnd,warpedEnd,holed,reversed,disjoint]){
    const original=structuredClone(input);
    expect(()=>capAxis(input)).toThrow();
    expect(input).toEqual(original);
  }
});

it.each([["circle", Array.from({length:64}, (_,i)=>[3*Math.cos(i*Math.PI/32),3*Math.sin(i*Math.PI/32)])],
  ["rotated rectangle", [[0,0],[2,1],[.5,4],[-1.5,3]]],
  ["concave with a collinear knot", [[0,0],[3,0],[6,0],[6,1],[1,1],[1,4],[0,4]]]
] as const)("caps a certified %s without moving or welding walls",(_name, xy)=>{
  const points = xy.map(([x,y])=>toVec3([x,y,0]));
  const shell = {...straightTube(2,4), ...extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3([0,0,4]),false)};
  const original = structuredClone(shell);
  const result = capAxis(shell);
  expect(shell).toEqual(original);
  expect(result.positions.slice(0,shell.positions.length)).toEqual(shell.positions);
  expect(result.indices.slice(0,shell.indices.length)).toEqual(shell.indices);
  expect(result.positions.length-shell.positions.length).toBe(2*xy.length);
  expect(result.indices.length-shell.indices.length).toBe(6*(xy.length-2));
  const twiceArea=xy.reduce((s,[x,y],i)=>s+x*xy[(i+1)%xy.length][1]-y*xy[(i+1)%xy.length][0],0);
  const stats=computeMeshStats(result);
  expect(stats.volume).toBeCloseTo(twiceArea*2,9);
  expect(canMeasureVolume(result,stats.volume)).toBe(true);
});

it("preserves exact coincident render tuple splits, and distinctly refuses oblique planes",()=>{
  const points=([[0,0,0],[2,1,0],[.5,4,0],[-1.5,3,0]] as Pt[]).map(toVec3);
  const shell=extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3([0,0,4]),false);
  const split={...shell,positions:shell.indices.map(i=>shell.positions[i]),normals:shell.indices.map(i=>shell.normals[i]),
    indices:shell.indices.map((_,i)=>i)};
  const out=capAxis(split);
  expect(out.positions.slice(0,24)).toEqual(split.positions);
  expect(computeMeshStats(out).volume).toBeCloseTo(30,9);
  const obliquePoints=([[0,0,0],[2,0,0],[2,2.4,1.8],[0,2.4,1.8]] as Pt[]).map(toVec3);
  const oblique=extrudeCurveMesh({kind:"Polyline",closed:true,points:obliquePoints},toVec3([0,-2.4,3.2]),false);
  expect(()=>capAxis(oblique)).toThrow(/axis-plane/);
});

it("refuses crossed planar profiles and four openings from nested straight shells",()=>{
  const make=(xy:Pt[])=>extrudeCurveMesh({kind:"Polyline",closed:true,points:xy.map(toVec3)},toVec3([0,0,4]),false);
  const cross=make([[0,0,0],[4,4,0],[0,4,0],[3,0,0]]);
  expect(()=>capAxis(cross)).toThrow();
  const outer=straightTube(2,4), inner=make([[.5,.5,0],[1.5,.5,0],[1.5,2.5,0],[.5,2.5,0]]);
  const nested={...outer,positions:[...outer.positions,...inner.positions],normals:[...outer.normals,...inner.normals],
    indices:[...outer.indices,...inner.indices.map(i=>i+outer.positions.length)]};
  expect(()=>capAxis(nested)).toThrow();
});

it("does not certify almost-matching rims by geometric tolerance",()=>{
  const points=([[0,0,0],[2,1,0],[.5,4,0],[-1.5,3,0]] as Pt[]).map(toVec3);
  const shell=extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3([0,0,4]),false);
  const almost={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x===0&&y===0&&z===4?1e-10:x,y,z])};
  expect(()=>capAxis(almost)).toThrow();
});
