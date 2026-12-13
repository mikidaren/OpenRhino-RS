import { expect, it } from "vitest";
import { crossPt, dotPt, normalizePt, subPt } from "../core/geometry/math";
import type { TriMeshData } from "../types/blueprint";
import { scaleMeshAlongAxis } from "./interactive";

const roof:TriMeshData={
  id:"m",name:"roof",layer:"roof",color:[127,127,127],
  positions:[[0,0,0],[8,0,0],[8,10,4]],edges:[],indices:[0,1,2],
  normals:Array.from({length:3},()=>normalizePt([0,-4,10])),
};

it.each([2,-2])("keeps sloped roof normals and face winding aligned at k=%s",k=>{
  const original=structuredClone(roof);
  const result=scaleMeshAlongAxis(roof,[2,3,4],[0,0,1],k);
  const [a,b,c]=result.indices.map(i=>result.positions[i]);
  const u=subPt(b,a),v=subPt(c,a);
  const geometric=normalizePt(crossPt(u,v));
  for(const n of result.normals){
    expect(dotPt(u,n)).toBeCloseTo(0,12);
    expect(dotPt(v,n)).toBeCloseTo(0,12);
    expect(dotPt(n,geometric)).toBeCloseTo(1,12);
    expect(Math.hypot(...n)).toBeCloseTo(1,12);
  }
  expect(roof).toEqual(original);
});

it("preserves authored smooth normals rather than rebuilding by triangle",()=>{
  const smooth:TriMeshData={...roof,normals:[[1,0,0],[0,1,0],[0,0,1]]};
  const scaled=scaleMeshAlongAxis(smooth,[5,2,-3],[1,1,0],2);
  // I + (1/2 - 1) uuᵀ maps +X to (3/4,-1/4,0).
  expect(dotPt(scaled.normals[0],normalizePt([3,-1,0]))).toBeCloseTo(1,12);
  expect(dotPt(scaled.normals[1],normalizePt([-1,3,0]))).toBeCloseTo(1,12);
  expect(scaled.normals[2]).toEqual([0,0,1]);
});

it("preserves flattening and keeps triangle-soup attributes indexed on reflection",()=>{
  const flat=scaleMeshAlongAxis(roof,[0,0,0],[0,0,1],0);
  expect(flat.positions.every(p=>p[2]===0)).toBe(true);
  expect(flat.normals).toEqual(roof.normals);
  const reflected=scaleMeshAlongAxis({...roof,indices:[]},[0,0,0],[0,0,1],-1);
  expect(reflected.indices).toEqual([0,2,1]);
});
