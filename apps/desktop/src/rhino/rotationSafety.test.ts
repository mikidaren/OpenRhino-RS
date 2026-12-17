import { expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { affinePointTransform, type TransformMeshLocalOptions } from "../core/geometry/localOps";
import { finiteRotationAngle, stageFiniteRotation } from "./rotationSafety";

const line: CurveData = {
  id:"line",kind:"Line",closed:false,points:[{x:2,y:0,z:0},{x:3,y:0,z:0}],
};
const mesh: TriMeshData = {
  id:"mesh",name:"Mesh",layer:"Default",color:[50,60,70],
  positions:[[4,0,1],[5,0,1],[4,1,1]],indices:[0,1,2],
  normals:[[0,0,1],[0,0,1],[0,0,1]],edges:[[4,0,1],[5,0,1]],
};
function run(affine: TransformMeshLocalOptions, curves: CurveData[]=[], meshes: TriMeshData[]=[]) {
  const transform=affinePointTransform(affine);
  return stageFiniteRotation(affine, c=>({...c,points:c.points.map(p=>{
    const [x,y,z]=transform([p.x,p.y,p.z]);return {x,y,z};
  })}),meshes,curves);
}

it.each([Infinity, -Infinity, 1e308, -1e308])("rejects a rotation angle that overflows the angle conversion: %s", angle => {
  expect(finiteRotationAngle(angle)).toBe(false);
  expect(run({pivot:[0,0,0],rotateDeg:[0,0,angle]},[line],[mesh])).toBeNull();
});

it.each([90,180])("rejects formerly distinct vertices coalescing at a finite pivot, %i degrees", angle => {
  const affine:TransformMeshLocalOptions={pivot:[1e30,1e30,0],rotateDeg:[0,0,angle]};
  expect(finiteRotationAngle(angle)).toBe(true);
  expect(run(affine,[line])).toBeNull();
  expect(run(affine,[],[{...mesh,edges:[]}])).toBeNull(); // indexed triangle
  expect(run(affine,[],[{...mesh,indices:[],edges:[]}])).toBeNull(); // triangle soup
  expect(run(affine,[],[{...mesh,positions:[],normals:[],indices:[]}])).toBeNull(); // authored physical edge
  expect(line.points.map(p=>p.x)).toEqual([2,3]);
});

it("allows an ordinary rotation changing coordinate axes without coalescing the segment", () => {
  const yLine={...line,points:[{x:0,y:2,z:0},{x:0,y:3,z:0}]};
  const result=run({pivot:[0,0,0],rotateDeg:[0,0,90]},[yLine],[mesh]);
  const points=result?.curves.get(line.id!)?.points;
  expect(result?.meshes.get(mesh.id)?.indices).toEqual(mesh.indices);
  expect(points?.[0]?.x).toBeCloseTo(-2,12);
  expect(points?.[1]?.x).toBeCloseTo(-3,12);
  expect(points?.[1]?.y).toBeCloseTo(0,12);
});

it("does not reject intentionally duplicated pre-existing vertices with no new collapse", () => {
  const duplicate={...line,points:[line.points[0]!,line.points[0]!]};
  const result=run({pivot:[0,0,0],rotateDeg:[0,0,90]},[duplicate],[mesh]);
  expect(result?.curves.get(line.id!)?.points).toHaveLength(2);
  expect(result?.meshes.get(mesh.id)?.indices).toEqual(mesh.indices);
});
