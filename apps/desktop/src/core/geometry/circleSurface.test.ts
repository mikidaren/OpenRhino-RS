import { it, expect } from "vitest";
import { createCurvePrimitive } from "../../api/bridge";
import { computeMeshStats } from "./localOps";
import { canMeasureVolume } from "../meshVolumeGate";
import { makeCircleSurface } from "./circleSurface";
import { preparePencilSurfacePull } from "./pencilSurface";
import { toPt } from "./math";
import { extractCoplanarFaceRegion } from "../../rhino/arch";

it("certifies the actual circular boundary as one open disk and permits signed closed pulls",()=>{
  const circle=createCurvePrimitive("circle",{center:[0,0,5],radius:3});
  const before=structuredClone(circle);
  const mesh=makeCircleSurface(circle)!;
  expect(circle).toEqual(before);
  expect(mesh.positions).toEqual(circle.points.map(toPt));
  expect(mesh.indices.length/3).toBe(62);
  expect(mesh.edges.length).toBe(128);
  expect(canMeasureVolume(mesh,0)).toBe(false);
  const disk={...mesh,id:"circle-face"};
  const picked=extractCoplanarFaceRegion(disk,0)!;
  expect(picked.triangleIndices).toHaveLength(62);
  const pull=preparePencilSurfacePull(disk,picked);
  expect(pull).toBeDefined();
  for (const distance of [-2,2]){
    const solid=pull!(distance),stats=computeMeshStats(solid);
    expect(solid.id).toBe(disk.id);
    expect(stats.volume).toBeCloseTo(32*9*Math.sin(Math.PI/32)*2,8);
    expect(canMeasureVolume(solid,stats.volume)).toBe(true);
  }
});

it("does not coerce an open curve, mislabeled polyline, or collapsed ring",()=>{
  const circle=createCurvePrimitive("circle",{center:[0,0,0],radius:3});
  expect(makeCircleSurface({...circle,kind:"Polyline"})).toBeNull();
  expect(makeCircleSurface({...circle,closed:false})).toBeNull();
  expect(makeCircleSurface({...circle,points:circle.points.map(()=>({x:0,y:0,z:0}))})).toBeNull();
});
