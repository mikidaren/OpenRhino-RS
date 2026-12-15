import {expect,it} from "vitest";
import {hasClosedTriangleShell} from "../meshVolumeGate";
import {extractCoplanarFaceRegion} from "../../rhino/arch";
import {prepareRectangularSurfacePull} from "./extrudePlanarSurface";
import {makeRectangleSurface} from "./rectangleSurface";
import {triangleMetrics} from "./triangleMetrics";
import type {Vec3} from "../../types/blueprint";

const vertical:Vec3[]=[
  {x:10,y:0,z:0},{x:10,y:6,z:0},{x:10,y:6,z:4},{x:10,y:0,z:4},
];

it("authors only the actual four points, planar triangles and four visible boundary wires",()=>{
  const face=makeRectangleSurface(vertical)!;
  expect(face.indices).toHaveLength(6);
  expect(face.edges).toHaveLength(8);
  expect(new Set(face.positions.map(p=>p.join(",")))).toEqual(new Set(vertical.map(p=>[p.x,p.y,p.z].join(","))));
  const wireStarts=new Set(Array.from({length:4},(_,i)=>face.edges[i*2].join(",")));
  expect(wireStarts.size).toBe(4);
  expect(face.edges.every((p,i)=>i%2===0||p.filter((v,k)=>v!==face.edges[i-1][k]).length===1)).toBe(true);
  expect(triangleMetrics(face.positions,face.indices).surfaceArea).toBeCloseTo(24,10);
  expect(hasClosedTriangleShell(face)).toBe(false);
});

it("uses the confirmed plane orientation for the subsequent signed lift",()=>{
  const source={...makeRectangleSurface(vertical)!,id:"face"};
  const evaluate=prepareRectangularSurfacePull(source,extractCoplanarFaceRegion(source,0)!)!;
  for(const height of [-2,2]){
    const solid=evaluate(height), x=solid.positions.map(p=>p[0]);
    expect(hasClosedTriangleShell(solid)).toBe(true);
    expect(triangleMetrics(solid.positions,solid.indices).signedVolume).toBeCloseTo(48,10);
    expect([Math.min(...x),Math.max(...x)]).toEqual([10+Math.min(0,height),10+Math.max(0,height)]);
  }
});

it("rejects an incomplete, bow-tie, collapsed, nonplanar, sheared or non-finite rectangle",()=>{
  const [a,b,c,d]=vertical;
  for(const points of [[a,b,c],[a,c,b,d],[a,b,c,a],[a,b,{...c,x:10.01},d],
      [a,b,{...c,y:7},{...d,y:1}],[a,b,{...c,y:NaN},d]])
    expect(makeRectangleSurface(points)).toBeNull();
});
