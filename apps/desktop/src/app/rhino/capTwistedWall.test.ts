import {it,expect} from "vitest";
import {stageAxisCap} from "./capAxis";
import {computeMeshStats} from "../../core/geometry/localOps";
import {projectPlanarRing,simple} from "../../core/geometry/planarRing";
import type {Pt} from "../../core/geometry/math";
import type {TriMeshData} from "../../types/blueprint";

function shell(swap:boolean):TriMeshData {
  const e=5e-10;
  const lower:Pt[]=[[-1,0,0],[0,-e,0],[0,e,0],[1,0,0],[1,2,0],[-1,2,0]];
  const upper:Pt[]=lower.map(([x,y])=>[x,y,4]);
  if(swap) [upper[1],upper[2]]=[upper[2],upper[1]];
  const positions=[...lower,...upper];
  const indices:number[]=[];
  for(const i of [4,5,0,1,2,3]){const j=(i+1)%6;indices.push(i,j,j+6,i,j+6,i+6);}
  return {id:"twist",name:"twist",layer:"Default",color:[.53,.6,.67],positions,indices,normals:positions.map(()=>[0,0,1]),edges:[]};
}
it("rejects a side whose rising edges meet in the interior even when both end rings remain simple",()=>{
  const input=shell(true);
  for(const ring of [[0,1,2,3,4,5],[6,7,8,9,10,11]]){
    const projected=projectPlanarRing(input.positions,ring);
    expect(projected.ok&&simple(projected.points)).toBe(true);
  }
  const midpoint=(a:number,b:number)=>input.positions[a].map((x,i)=>(x+input.positions[b][i])/2);
  expect(midpoint(1,7)).toEqual(midpoint(2,8));
  const before=structuredClone(input);
  expect(()=>stageAxisCap(input)).toThrow(/matching axis-plane/);
  expect(input).toEqual(before);
});
it("does not drift identically spelled straight authored vertices at remote origin",()=>{
  const positions:Pt[]=[[0,0,0],[2,1,0],[1.5,4,0],[-.5,3,0],[0,0,4],[2,1,4],[1.5,4,4],[-.5,3,4]]
    .map(p=>p.map((x,i)=>x+[40_000_000,50_000_000,30_000_000][i]) as Pt);
  const indices:number[]=[];
  for(let i=0;i<4;i++){const j=(i+1)%4;indices.push(i,j,j+4,i,j+4,i+4);}
  const input={...shell(false),positions,indices,normals:positions.map(():Pt=>[0,0,1])};
  const out=stageAxisCap(input);
  expect(out.mesh.positions.slice(0,8)).toEqual(positions);
  expect(computeMeshStats(out.mesh).volume).toBeCloseTo(26,8);
});
