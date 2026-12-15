import { expect, it } from "vitest";
import { extractCoplanarFaceRegion, preparePushPull, pushPullFaceLocal } from "../../rhino/arch";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { computeMeshStats, extrudeCurveLocal, transformMeshLocal } from "./localOps";
import { crossPt, dotPt, normalizePt, subPt, type Pt } from "./math";
import { extrudePlanarSurface } from "./extrudePlanarSurface";
import { makePlaneSurface } from "./meshBuilders";
import { triangleMetrics } from "./triangleMetrics";

const prism = (height = 6) => ({
  ...extrudeCurveLocal({ kind:"Polyline", closed:true,
    points:[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]].map(([x,y]) => ({x,y,z:0})) }, height),
  id:"L", name:"Renamed", roughness:0.8,
});

it.each([6,-6])("shortens either end of a signed %i L extrusion without folded walls", h => {
  const source = prism(h), before = structuredClone(source);
  const cap = extractCoplanarFaceRegion(source,13)!;
  const next = pushPullFaceLocal(source,cap,-2);
  expect(source).toEqual(before);
  const shift = ([x,y,z]:Pt):Pt => [x,y,z===h ? Math.sign(h)*4 : z];
  expect(next).toEqual({ ...before, positions:before.positions.map(shift), edges:before.edges.map(shift) });
  expect(hasClosedTriangleShell(next)).toBe(true);
  expect(computeMeshStats(next)).toMatchObject({volume:200,area:244});
  const other = extractCoplanarFaceRegion(next,12)!;
  const twice = pushPullFaceLocal(next,other,-1);
  expect(computeMeshStats(twice).volume).toBeCloseTo(150,9);
  expect(hasClosedTriangleShell(twice)).toBe(true);
  expect(() => pushPullFaceLocal(twice,extractCoplanarFaceRegion(twice,12)!,-3)).toThrow(/opposite/);
});

it("keeps native caps reversible and leaves incomplete overlap evidence alone", () => {
  const mesh = prism();
  const cap = extractCoplanarFaceRegion(mesh,13)!;
  const raised = pushPullFaceLocal(mesh,cap,2);
  expect(raised.indices).toEqual(mesh.indices);
  expect(hasClosedTriangleShell(raised)).toBe(true);
  expect(computeMeshStats(raised).volume).toBeCloseTo(400,9);
  expect(pushPullFaceLocal(raised,extractCoplanarFaceRegion(raised,13)!,-2)).toEqual(mesh);
  // A notch wall has one neighbour extending away from the new strip.
  expect(pushPullFaceLocal(mesh,extractCoplanarFaceRegion(mesh,4)!,-1).indices.length).toBeGreaterThan(mesh.indices.length);
  for (const p of [...mesh.positions,...mesh.edges]) if (p[2]===6) p[0]++;
  const shear = transformMeshLocal(mesh,{ rotateDeg:[30,0,0] });
  const sheared=pushPullFaceLocal(shear,extractCoplanarFaceRegion(shear,13)!,-2);
  expect(sheared.indices).toEqual(shear.indices);
  expect(computeMeshStats(sheared).volume).toBeCloseTo(200,8);
});

it("rejects a partial cap and a push through the other cap before any change", () => {
  const mesh = prism(), before = structuredClone(mesh);
  const cap = extractCoplanarFaceRegion(mesh,13)!;
  expect(() => pushPullFaceLocal(mesh,{...cap,triangleIndices:[13]},-1)).toThrow(/complete/);
  for (const d of [-6 + 1e-13,-6,-6.1]) expect(() => pushPullFaceLocal(mesh,cap,d)).toThrow(/opposite/);
  expect(mesh).toEqual(before);
});

it("preserves the exact topology of an extruded center fan", () => {
  const mesh = extrudeCurveLocal({ kind:"Polyline", closed:true,
    points:[[0,0],[6,0],[0,4]].map(([x,y]) => ({x,y,z:0})) }, 5);
  const cap = extractCoplanarFaceRegion(mesh,7)!;
  const next = pushPullFaceLocal(mesh,cap,-2);
  expect(next.indices).toEqual(mesh.indices);
  expect(computeMeshStats(next).volume).toBeCloseTo(36,9);
  expect(hasClosedTriangleShell(next)).toBe(true);
});

it("rejects folded inward extrusion around a complete rim, before any mutation", () => {
  const mesh = prism();
  // The front wall has four inward-extending neighbours, unlike the notch.
  // Counting new triangles here used to accept four folded wall strips.
  const tilted = transformMeshLocal(mesh,{ rotateDeg:[30,0,0] });
  // Legacy extrusions with an added rim are not native two-level caps.
  // Cycle one wall triangle's indices to preserve geometry but skip native replay.
  const legacy = structuredClone(mesh);
  legacy.indices.splice(0,3,1,2,0);
  const raised = pushPullFaceLocal(legacy,extractCoplanarFaceRegion(legacy,13)!,1);
  expect(raised.indices.length).toBeGreaterThan(mesh.indices.length);
  for (const [solid,seed] of [[mesh,0],[raised,16]] as const) {
    const before = structuredClone(solid);
    const face = extractCoplanarFaceRegion(solid,seed)!;
    expect(() => pushPullFaceLocal(solid,face,-2)).toThrow(/Cannot safely push inward/);
    expect(solid).toEqual(before);
  }
  const extend = pushPullFaceLocal(tilted,extractCoplanarFaceRegion(tilted,13)!,-2,false);
  expect(computeMeshStats(extend).area).toBeCloseTo(244,8);
});

it("edits vertical ExtrudeSrf caps in default mode, and refuses inward inversion in Extend",()=>{
  const plate=makePlaneSurface(6,4,{x:0,y:0,z:0});
  plate.positions=plate.positions.map(([x,y,z])=>[z,x,y]);
  plate.edges=plate.edges.map(([x,y,z])=>[z,x,y]);
  const body={...extrudePlanarSurface(plate,2),id:"wall",name:"Facade"};
  const before=structuredClone(body);
  const cap=extractCoplanarFaceRegion(body,9)!;
  for(const mode of [false,true]) {
    const proof=preparePushPull(body,cap,mode);
    expect(proof.verified).toBe(true);
    expect(()=>proof.evaluate(-3)).toThrow(/opposite cap/);
    const next=proof.evaluate(-.5);
    expect(hasClosedTriangleShell(next)).toBe(true);
    expect(triangleMetrics(next.positions,next.indices).signedVolume).toBeCloseTo(36);
    expect(next.indices).toEqual(body.indices);
    expect(next.name).toBe("Facade");
  }
  expect(body).toEqual(before);
});

it("shortens, then grows an oblique cap without changing solid connectivity; updates slanted wall normals",()=>{
  const plate=makePlaneSurface(6,4,{x:40_000,y:50_000,z:0});
  const body={...extrudePlanarSurface(plate,2,[1,0,1]),id:"oblique"};
  const initial=structuredClone(body);
  const cap=extractCoplanarFaceRegion(body,9)!;
  expect(()=>pushPullFaceLocal(body,cap,-3)).toThrow(/opposite cap/);
  const next=pushPullFaceLocal(body,cap,-.5);
  expect(hasClosedTriangleShell(next)).toBe(true);
  expect(next.indices).toEqual(body.indices);
  expect(triangleMetrics(next.positions,next.indices).signedVolume).toBeCloseTo(24*Math.SQRT2-12,7);
  const tri=next.indices.slice(0,24);
  for(let i=0;i<tri.length;i+=3) {
    const [a,b,c]=tri.slice(i,i+3).map(v=>next.positions[v]);
    const n=normalizePt(crossPt(subPt(b,a),subPt(c,a)));
    expect(dotPt(next.normals[tri[i]],n)).toBeGreaterThan(1-1e-9);
  }
  const pickedAgain=extractCoplanarFaceRegion(next,9)!;
  const twice=pushPullFaceLocal(next,pickedAgain,.25,false);
  expect(twice.indices).toEqual(body.indices);
  expect(hasClosedTriangleShell(twice)).toBe(true);
  expect(triangleMetrics(twice.positions,twice.indices).signedVolume).toBeCloseTo(24*Math.SQRT2-6,7);
  expect(body).toEqual(initial);
});
