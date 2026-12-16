import {expect,it} from "vitest";
import { extrudeCurveLocal } from "../../core/geometry/localOps";
import { dotPt, type Pt } from "../../core/geometry/math";
import { extrudeCurveMesh } from "../../core/geometry/meshBuilders";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { hasClosedTriangleShell } from "../../core/meshVolumeGate";
import { applyInteractivePoint, startInteractiveSession } from "../../rhino/interactive";
import { cplaneFromPoints, cplanePointToWorld, cplaneZAxis, WORLD_FRONT_CPLANE } from "../../viewport/cplane";
import type { TriMeshData } from "../../types/blueprint";
import { stageAxisCap } from "./capAxis";
import { stageCapWithTranslatedFallback } from "./capWithTranslatedFallback";
import { stageTranslatedCap } from "./capTranslatedShell";

const tilt=cplaneFromPoints([1,2,4],[2,2,4],[1,3,5])!;
function liveRectangle(frame=tilt,width=4,depth=3) {
  const start=startInteractiveSession("Rectangle",{},[],null,undefined,frame);
  const first=applyInteractivePoint(start,cplanePointToWorld(frame,0,0),"Default",[]);
  const finished=applyInteractivePoint(first.session!,cplanePointToWorld(frame,width,depth),"Default",[]);
  expect(finished.status).toBe("commit");
  return finished.newCurves![0]!;
}
function authoredOpenShell(height=2){return extrudeCurveLocal(liveRectangle(),height,false);}
function assertClosed(mesh:TriMeshData, original:TriMeshData, expected:number) {
  expect(mesh.positions.slice(0,original.positions.length)).toEqual(original.positions);
  expect(mesh.indices.slice(0,original.indices.length)).toEqual(original.indices);
  expect(mesh.normals.slice(0,original.normals.length)).toEqual(original.normals);
  expect(mesh.edges).toEqual(original.edges);
  expect(hasClosedTriangleShell(mesh)).toBe(true);
  expect(triangleMetrics(mesh.positions,mesh.indices).signedVolume).toBeCloseTo(expected,9);
}
function expectUnchangedRefusal(mesh:TriMeshData) {
  const original=structuredClone(mesh);
  expect(()=>stageTranslatedCap(mesh)).toThrow(/translated planar ends|closed solid/);
  expect(mesh).toEqual(original);
}

it("caps a true interactive tilted CPlane rectangle after the real typed open world-Z extrusion",()=>{
  const source=authoredOpenShell(),before=structuredClone(source);
  expect(source.indices).toHaveLength(24);
  expect(hasClosedTriangleShell(source)).toBe(false);
  expect(()=>stageAxisCap(source)).toThrow(/axis-plane/); // unchanged production red
  const output=stageTranslatedCap(source);
  expect(output.openings).toBe(2);
  expect(Math.abs(output.translation[2])).toBe(2);
  expect(output.translation.slice(0,2)).toEqual([0,0]);
  expect(output.mesh.indices).toHaveLength(36);
  assertClosed(output.mesh,source,4*3*2*Math.SQRT1_2);
  expect(source).toEqual(before);
});

it("accepts negative and oblique exact travel independent of triangle stream start",()=>{
  const source=authoredOpenShell(-2);
  source.indices=[...source.indices.slice(15),...source.indices.slice(0,15)];
  assertClosed(stageTranslatedCap(source).mesh,source,4*3*2*Math.SQRT1_2);
  const direction:Pt=[1,-2,3];
  const oblique=extrudeCurveMesh(liveRectangle(),{x:1,y:-2,z:3},false);
  assertClosed(stageTranslatedCap(oblique).mesh,oblique,4*3*Math.abs(dotPt(cplaneZAxis(tilt),direction)));
});

it("rejects an almost identical single drifted upper corner without changing the source",()=>{
  const mesh=authoredOpenShell();
  const [topCorner]=mesh.positions.filter(p=>p[2]===Math.max(...mesh.positions.map(q=>q[2])));
  // All render duplicates of that ONE geometric corner move together.
  // Rings remain connected, and 1e-10 is well below the plane check scale.
  mesh.positions=mesh.positions.map(p=>p.every((n,i)=>n===topCorner![i])?[p[0],p[1],p[2]+1e-10]:p);
  expectUnchangedRefusal(mesh);
});

it("rejects matching translated ends when both are genuinely warped",()=>{
  const profile=liveRectangle();
  profile.points[2]!.z+=1e-10;
  // This builder still makes one connected strip with exactly replayable
  // travel; congruent ends are not enough to permit a non-planar cap.
  expectUnchangedRefusal(extrudeCurveLocal(profile,2,false));
});

it("rejects disconnected walls, reversed shell, missing triangles and tangent travel",()=>{
  const open=authoredOpenShell();
  const backwards=structuredClone(open);
  for(let i=0;i<backwards.indices.length;i+=3)
    [backwards.indices[i+1],backwards.indices[i+2]]=[backwards.indices[i+2]!,backwards.indices[i+1]!];
  expectUnchangedRefusal(backwards);
  expectUnchangedRefusal({...open,indices:open.indices.slice(3)});
  const moved=structuredClone(open);
  // Keep a well-formed second open shell, but offset it; never synthesize four
  // caps across unrelated objects or take the two largest rings.
  const otherPositions=moved.positions.map(p=>[p[0]+100,p[1],p[2]] as Pt);
  expectUnchangedRefusal({...open,positions:[...open.positions,...otherPositions],normals:[...open.normals,...open.normals],
    indices:[...open.indices,...open.indices.map(i=>i+open.positions.length)]});
  expectUnchangedRefusal(extrudeCurveLocal(liveRectangle(WORLD_FRONT_CPLANE),2,false));
});


it("preserves the original stage for valid axis caps and only falls back on the tilted case",()=>{
  const flat=liveRectangle({...tilt,name:"World Top",xAxis:[1,0,0],yAxis:[0,1,0]});
  const rectangular=extrudeCurveLocal(flat,2,false);
  const original=stageAxisCap(rectangular);
  const proposed=stageCapWithTranslatedFallback(rectangular);
  expect(proposed).toEqual({...original,family:"axis"});
  expect(stageCapWithTranslatedFallback(authoredOpenShell()).family).toBe("translated");
  const invalid=authoredOpenShell();
  invalid.indices.pop();
  const err=(f:()=>unknown)=>{try{f();}catch(error){return (error as Error).message;}};
  expect(err(()=>stageCapWithTranslatedFallback(invalid))).toBe(err(()=>stageAxisCap(invalid)));
  const previouslyUnsupported=extrudeCurveMesh(flat,{x:1,y:0,z:2},false);
  expect(stageTranslatedCap(previouslyUnsupported).tiltedEnds).toBe(false);
  expect(err(()=>stageCapWithTranslatedFallback(previouslyUnsupported))).toBe(err(()=>stageAxisCap(previouslyUnsupported)));
  expect(()=>stageCapWithTranslatedFallback(previouslyUnsupported)).toThrow();
});

it("closes a concave tilted profile without filling its missing corner or changing its material",()=>{
  const profile=liveRectangle();
  profile.points=[[0,0],[4,0],[4,1],[1,1],[1,4],[0,4]].map(([x,y])=>({x:x!,y:y!,z:y!+4}));
  const source=extrudeCurveLocal(profile,2,false);
  source.color=[12,81,233];
  source.opacity=.63;
  source.roughness=.27;
  source.metalness=.41;
  const result=stageCapWithTranslatedFallback(source);
  expect(result.family).toBe("translated");
  assertClosed(result.mesh,source,14); // footprint 7 × world-Z travel 2
  expect([result.mesh.color,result.mesh.opacity,result.mesh.roughness,result.mesh.metalness])
    .toEqual([[12,81,233],.63,.27,.41]);
});

it("does not cap a self-crossing tilted end or synthesize per-vertex paint",()=>{
  const shape=liveRectangle();
  shape.points=[[0,0],[4,4],[0,4],[3,0]].map(([x,y])=>({x:x!,y:y!,z:y!+4}));
  expectUnchangedRefusal(extrudeCurveLocal(shape,2,false));
  const decorated=authoredOpenShell();
  decorated.vertexColors=decorated.positions.map(()=>[200,50,20]);
  expectUnchangedRefusal(decorated);
});
