import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { emptyMeshData, type Pt } from "./math";
import { extrudePlanarSurface, prepareRectangularSurfacePull, validatePlanarExtrusionSource } from "./extrudePlanarSurface";
import { expect, it } from "vitest";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { executeGapFillR67Command } from "./gapFillR67";
import { makeBox, makePlaneSurface, addTri } from "./meshBuilders";
import { triangleMetrics } from "./triangleMetrics";
import type { TriMeshData } from "../../types/blueprint";

const plane = () => ({ ...makePlaneSurface(6,4,{x:0,y:0,z:0}), id:"plane", layer:"L1" });
function run(selected: TriMeshData[]) {
  const out: TriMeshData[] = [];
  executeGapFillR67Command("extrudesrf","Height=2", {
    selectedMeshes:selected, meshes:[plane()], options:{Height:"2",Direction:"0,0,1",Steps:"4"},
    addMesh:m=>out.push(m),
  });
  return out;
}

it("builds an outward closed 48 m³ prism from a 6 × 4 plane rather than cancelling one cap", () => {
  const [mesh] = run([plane()]);
  expect(triangleMetrics(mesh.positions,mesh.indices).signedVolume).toBeCloseTo(48);
  expect(hasClosedTriangleShell(mesh)).toBe(true);
});
it("uses the vertical surface normal rather than an injected world-Z catalog default", () => {
  const source = plane();
  source.positions = source.positions.map(([x,y,z])=>[z,x,y]);
  const [mesh] = run([source]);
  expect(triangleMetrics(mesh.positions,mesh.indices).signedVolume).toBeCloseTo(48);
  expect(Math.max(...mesh.positions.map(p=>p[0]))).toBe(2);
});
it("never extrudes the last scene object or an arbitrary first selection", () => {
  expect(run([])).toHaveLength(0);
  expect(run([plane(),plane()])).toHaveLength(0);
});

it("uses only the picked side of a solid and preserves its owner", () => {
  const owner = {...makeBox(6,4,3,{x:0,y:0,z:1.5}), id:"wall"};
  const face = Array.from({length:12},(_,i)=>extractCoplanarFaceRegion(owner,i)!).find(f=>f.normal[0]===1)!;
  const before = structuredClone(owner);
  const mesh = extrudePlanarSurface(owner,2,undefined,face);
  expect(hasClosedTriangleShell(mesh)).toBe(true);
  expect(mesh.id).toBe("");
  expect(triangleMetrics(mesh.positions,mesh.indices).signedVolume).toBeCloseTo(24);
  expect([Math.min(...mesh.positions.map(p=>p[0])),Math.max(...mesh.positions.map(p=>p[0]))]).toEqual([3,5]);
  expect(owner).toEqual(before);
  expect(()=>extrudePlanarSurface(owner,1)).toThrow();
  for (const stale of [{meshId:"other"},{triangleIndices:[face.triangleIndices[0]]},{triangleIndices:[-1]}])
    expect(()=>extrudePlanarSurface(owner,2,undefined,{...face,...stale})).toThrow();
});

it("keeps outward winding for signed/oblique heights and distant survey coordinates", () => {
  const source = makePlaneSurface(6,4,{x:40_000_000,y:5_000_000,z:0});
  for (const h of [-2,2]) {
    const solid = extrudePlanarSurface(source,h,[3,0,4]);
    expect(triangleMetrics(solid.positions,solid.indices).signedVolume).toBeCloseTo(38.4,6);
    expect(hasClosedTriangleShell(solid)).toBe(true);
    expect(solid.positions.some(p=>p[2]===h*.8)).toBe(true);
  }
});

it("accepts a properly triangulated concave patch and keeps the notch", () => {
  const mesh = emptyMeshData("L");
  const pts:Pt[] = [[0,0,0],[6,0,0],[6,2,0],[2,2,0],[2,4,0],[0,4,0]];
  for (const [a,b,c] of [[0,1,3],[1,2,3],[0,3,5],[3,4,5]]) addTri(mesh,pts[a],pts[b],pts[c]);
  const solid = extrudePlanarSurface(mesh,3);
  expect(triangleMetrics(solid.positions,solid.indices).signedVolume).toBeCloseTo(48);
  expect(hasClosedTriangleShell(solid)).toBe(true);
});

it("declines malformed, coincident, disjoint, folded or tangent input rather than guessing", () => {
  const mesh = plane();
  for (const height of [0, Infinity, NaN]) expect(()=>extrudePlanarSurface(mesh,height)).toThrow();
  for (const direction of [[1,0,0],[0,0,0],[0,0,NaN]] as Pt[])
    expect(()=>extrudePlanarSurface(mesh,2,direction)).toThrow();
  const folded = plane(); folded.positions[1][2] += .1;
  const disjoint = plane(); addTri(disjoint,[10,0,0],[12,0,0],[10,1,0]);
  for (const source of [folded,disjoint,{...mesh,indices:[0,1,2,3,4,-1]},
      {...mesh,indices:[0,1,2,0,1,2]},{...mesh,indices:mesh.indices.slice(0,5)}])
    expect(()=>extrudePlanarSurface(source,2)).toThrow();
});

it("preflights the exact source region before requesting a distance", () => {
  const owner={...makeBox(6,4,3,{x:0,y:0,z:1.5}),id:"box"};
  const face=extractCoplanarFaceRegion(owner,0)!;
  const source=plane();
  const before=structuredClone({owner,source});
  expect(()=>validatePlanarExtrusionSource(source)).not.toThrow();
  expect(()=>validatePlanarExtrusionSource(owner,face)).not.toThrow();
  expect(()=>validatePlanarExtrusionSource(owner)).toThrow(/open planar face/);
  expect(()=>validatePlanarExtrusionSource(owner,{...face,meshId:"stale"})).toThrow();
  expect({owner,source}).toEqual(before);
});

it("turns the complete picked rectangular sheet into an identical-owner closed body on either side",()=>{
  const source={...plane(),name:"Rectangle Face",opacity:.65,roughness:.4};
  const face=extractCoplanarFaceRegion(source,0)!;
  const original=structuredClone(source);
  const evaluate=prepareRectangularSurfacePull(source,face)!;
  for(const height of [2,-2]){
    const result=evaluate(height);
    expect(result).toMatchObject({id:source.id,name:source.name,layer:source.layer,opacity:.65,roughness:.4});
    expect(hasClosedTriangleShell(result)).toBe(true);
    expect(triangleMetrics(result.positions,result.indices).signedVolume).toBeCloseTo(48,10);
    const z=result.positions.map(p=>p[2]);
    expect([Math.min(...z),Math.max(...z)]).toEqual([Math.min(0,height),Math.max(0,height)]);
  }
  for(const height of [0,NaN,Infinity])expect(()=>evaluate(height)).toThrow();
  expect(source).toEqual(original);
});

it("does not guess a selected side from part of a face, a trapezoid or unrelated data",()=>{
  const source=plane(), face=extractCoplanarFaceRegion(source,0)!;
  for(const patch of [{meshId:"other"},{triangleIndices:[0]},{triangleIndices:[0,0]}, {normal:[0,0,-1] as Pt}])
    expect(prepareRectangularSurfacePull(source,{...face,...patch})).toBeUndefined();
  expect(prepareRectangularSurfacePull({...source,positions:[...source.positions,[0,0,3]]},face)).toBeUndefined();
  const trapezoid={...source,positions:source.positions.map(([x,y,z]):Pt=>[x===3&&y===2?x-.5:x,y,z])};
  expect(prepareRectangularSurfacePull(trapezoid,extractCoplanarFaceRegion(trapezoid,0)!)).toBeUndefined();
  const solid={...makeBox(6,4,2,{x:0,y:0,z:1}),id:"box"};
  expect(prepareRectangularSurfacePull(solid,extractCoplanarFaceRegion(solid,0)!)).toBeUndefined();
});
