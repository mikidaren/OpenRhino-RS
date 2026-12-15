import { expect, it } from "vitest";
import { makePencilSurface, preparePencilSurfacePull } from "./pencilSurface";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { triangleMetrics } from "./triangleMetrics";
import { beginPushPull } from "../../app/rhino/pushPullEdit";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import type { Pt } from "./math";

const tri: Pt[] = [[0,0,0],[4,0,0],[0,3,0],[0,0,0]];
const quad: Pt[] = [[40_000_000,2,1],[40_000_000,6,1],[40_000_000,6,4],[40_000_000,2,4],[40_000_000,2,1]];

it("fills an exact closed triangle but does not mutate or round the authored edges",()=>{
  const before=structuredClone(tri), face=makePencilSurface(tri,"Sketched")!;
  expect(face.positions).toEqual(tri.slice(0,-1));
  expect(face.indices).toEqual([2,0,1]);
  expect(face.edges).toEqual([tri[0],tri[1],tri[1],tri[2],tri[2],tri[0]]);
  expect(face.layer).toBe("Sketched");
  expect(hasClosedTriangleShell(face)).toBe(false);
  expect(triangleMetrics(face.positions,face.indices).surfaceArea).toBe(6);
  face.positions[0]![0]=99;
  expect(tri).toEqual(before);
});

it("supports closed simple tilted and concave outlines by exact perimeter and triangulated area",()=>{
  const concave:Pt[]=[[0,0,0],[4,0,0],[4,1,0],[1,1,0],[1,3,0],[0,3,0],[0,0,0]];
  const m=makePencilSurface(concave)!;
  expect(m.positions).toEqual(concave.slice(0,-1));
  expect(m.indices.length).toBe(12);
  expect(triangleMetrics(m.positions,m.indices).surfaceArea).toBe(6);
  const tilt:Pt[]=quad.map(([_,y,z])=>[y,z,2*y+3*z]);
  expect(makePencilSurface(tilt)?.positions).toEqual(tilt.slice(0,-1));
});

it("does not guess closure or create a face for a crossing, repeated, degenerate, or nonplanar chain",()=>{
  const bad:Pt[][]=[
    tri.slice(0,-1),
    [...tri.slice(0,-1),[0,0,1e-12]],
    [[0,0,0],[1,0,0],[2,0,0],[0,0,0]],
    [[0,0,0],[3,3,0],[0,4,0],[3,0,0],[0,0,0]],
    [[0,0,0],[4,0,0],[4,3,0],[0,3,.01],[0,0,0]],
    [[0,0,0],[4,0,0],[0,3,0],[4,0,0],[0,0,0]],
    [[0,0,0],[Infinity,0,0],[0,3,0],[0,0,0]],
  ];
  for(const points of bad)expect(makePencilSurface(points)).toBeNull();
});

it.each([{points:tri},{points:quad}])("uses the complete authored region in a certified signed Push/Pull",({points})=>{
  const source={...makePencilSurface(points)!,id:"pencil"};
  const original=structuredClone(source);
  const actual=extractCoplanarFaceRegion(source,0)!;
  const pull=preparePencilSurfacePull(source,actual)!;
  expect(pull).toBeTypeOf("function");
  for(const n of [-2,2]){
    const model=pull(n);
    expect(model.id).toBe("pencil");
    expect(model.layer).toBe(source.layer);
    expect(hasClosedTriangleShell(model)).toBe(true);
    expect(triangleMetrics(model.positions,model.indices).signedVolume).toBeCloseTo(actual.area*2,6);
  }
  expect(source).toEqual(original);
  expect(preparePencilSurfacePull(source,{...actual,meshId:"other"})).toBeUndefined();
  expect(preparePencilSurfacePull({...source,edges:source.edges.slice(2)},actual)).toBeUndefined();
  if(actual.triangleIndices.length>1){
    expect(preparePencilSurfacePull(source,{...actual,triangleIndices:[0],area:actual.area/2})).toBeUndefined();
  }
});

it("only arms the open Pencil face through the existing SketchUp Push/Pull opt-in",()=>{
  const source={...makePencilSurface(tri)!,id:"pencil"};
  const face=extractCoplanarFaceRegion(source,0)!;
  const usual=beginPushPull(source,face,true);
  expect(usual.supportsShellPreview).toBe(false);
  const sketch=beginPushPull(source,face,true,()=>true,true);
  expect(sketch.preview(2).kind).toBe("shell");
  const result=sketch.confirm(2,source,face,true);
  expect(triangleMetrics(result.positions,result.indices).signedVolume).toBe(12);
  expect(hasClosedTriangleShell(result)).toBe(true);
});
