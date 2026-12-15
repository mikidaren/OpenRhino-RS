import { expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { executeGapFillR610Command } from "./gapFillR610";
import { extrudePlanarSurface } from "../core/geometry/extrudePlanarSurface";
import { triangleMetrics } from "../core/geometry/triangleMetrics";

const outline: CurveData = { kind:"Polyline", closed:true, layer:"wall",
  points:[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]].map(([x,y])=>({x,y,z:0})) };
function planar(...selectedCurves: CurveData[]) {
  const meshes: TriMeshData[] = [];
  executeGapFillR610Command("planarsrf","", { selectedCurves, addMesh:m=>meshes.push(m) });
  return meshes;
}

it("PlanarSrf to ExtrudeSrf preserves the 50 m² L notch and only authored rim edges", () => {
  const [srf] = planar(outline);
  expect(triangleMetrics(srf.positions,srf.indices).surfaceArea).toBeCloseTo(50);
  expect(srf.edges).toHaveLength(12);
  const mesh = extrudePlanarSurface(srf,3);
  expect(triangleMetrics(mesh.positions,mesh.indices).signedVolume).toBeCloseTo(150);
});

it("supports an explicitly closed, reversed vertical outline without changing its input", () => {
  const pts = outline.points.map(({x,y})=>({x:0,y:x,z:y})).reverse();
  const points = [...pts,pts[0]];
  const [srf] = planar({...outline,points,closed:false});
  const mesh = extrudePlanarSurface(srf,2);
  expect(Math.min(...mesh.positions.map(p=>p[0]))).toBe(-2);
  expect(points).toHaveLength(7);
});

it("does not fill an open chain, crossing, fold or arbitrary first loop", () => {
  const points = outline.points;
  expect(planar({...outline,closed:false})).toHaveLength(0);
  expect(planar({...outline,points:[points[0],points[2],points[1],points[5]]})).toHaveLength(0);
  expect(planar({...outline,points:[{...points[0],z:1},...points.slice(1)]})).toHaveLength(0);
  expect(planar(outline,outline)).toHaveLength(0);
});

it("never fabricates a surface from the cursor or a previously authored bound", () => {
  expect(planar()).toHaveLength(0);
  const authored=planar(outline)[0]!;
  const addMesh=(m:TriMeshData)=>meshes.push(m);
  const meshes:TriMeshData[]=[];
  executeGapFillR610Command("planarsrf","", {meshes:[authored],addMesh});
  expect(meshes).toHaveLength(0);
  executeGapFillR610Command("planarsrf","Width=6", {options:{Width:"6",Height:"12"},addMesh});
  expect(meshes).toHaveLength(0);
  executeGapFillR610Command("planarsrf","Width=6 Height=4", {options:{Width:"6",Height:"4"},addMesh});
  expect(meshes).toHaveLength(1);
  expect(triangleMetrics(meshes[0]!.positions,meshes[0]!.indices).surfaceArea).toBeCloseTo(24);
});

it("never fills a stale or masked curve through the raw selection ID fallback", () => {
  const sources=[{...outline,id:"outline"}];
  const added:TriMeshData[]=[];
  for (const mask of [{lockedCurveIds:["outline"]},{hiddenCurveIds:["outline"]},{}]) {
    executeGapFillR610Command("planarsrf","",{
      curves:sources,selectedCurves:[],selectedCurveIds:["outline","stale"],...mask,
      addMesh:m=>added.push(m),
    });
  }
  for (const mask of [{lockedCurveIds:["outline"]},{hiddenCurveIds:["outline"]}]) {
    executeGapFillR610Command("planarsrf","",{
      curves:sources,selectedCurves:[],selectedCurveIds:["outline"],...mask,
      addMesh:m=>added.push(m),
    });
  }
  expect(added).toHaveLength(0);
});
