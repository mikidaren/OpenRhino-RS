import { expect, it } from "vitest";
import {
  applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview,
  finishInteractiveSession, startInteractiveSession,
} from "./interactive";
import {
  cplanePointToWorld, cplaneZAxis, pointOnCPlane, projectToCPlane, WORLD_TOP_CPLANE,
  type CPlanePt, type CPlaneState,
} from "../viewport/cplane";
import { commandDrawingFrame } from "../viewport/osnap";

const layer = "Default";
const raised: CPlaneState = {...WORLD_TOP_CPLANE, name:"Raised", origin:[8,10,2]};
const tilted: CPlaneState = {name:"Tilted", origin:[8,10,2], xAxis:[1,0,0], yAxis:[0,.6,.8]};
const start = (f: CPlaneState, options: Record<string,string> = {}, lock = true) =>
  startInteractiveSession("Plane",options,[],null,undefined,f,false,lock);
const pick = (s: ReturnType<typeof start>, p: CPlanePt) => applyInteractivePoint(s,p,layer,[]);

it.each([raised,tilted])("makes a native $name Plane on the captured frame", frame => {
  const s=start(frame), first=cplanePointToWorld(frame,0,0), last=cplanePointToWorld(frame,3,4);
  const after=pick(s,first).session!;
  const preview=computeInteractivePreview(after,last,[]).meshes[0]!;
  const result=pick(after,last);
  expect(result.status).toBe("commit");
  const mesh=result.newMeshes![0]!;
  expect(mesh.positions).toEqual(preview.positions);
  expect(mesh.indices).toEqual([0,1,2,3,4,5]);
  expect(mesh.edges).toHaveLength(8);
  expect(mesh.positions.every(p=>pointOnCPlane(frame,p))).toBe(true);
  for (const n of mesh.normals) n.forEach((value,i)=>expect(value).toBeCloseTo(cplaneZAxis(frame)[i]!,12));
  const uv=mesh.positions.map(p=>projectToCPlane(frame,p));
  expect(Math.max(...uv.map(p=>p.u))-Math.min(...uv.map(p=>p.u))).toBeCloseTo(3,10);
  expect(Math.max(...uv.map(p=>p.v))-Math.min(...uv.map(p=>p.v))).toBeCloseTo(4,10);
});

it("keeps the pick live for off-plane and degenerate inputs without writing or previewing", () => {
  const s=start(tilted), a=cplanePointToWorld(tilted,0,0), b=cplanePointToWorld(tilted,3,4);
  expect(finishInteractiveSession(s,layer)).toMatchObject({status:"continue",session:s});
  const after=pick(s,a).session!;
  const off: CPlanePt = [b[0],b[1],b[2]+.5];
  expect(computeInteractivePreview(after,off,[]).meshes).toEqual([]);
  expect(applyInteractiveTextInput(after,off.join(","),off,layer,[])).toMatchObject({status:"continue",session:after});
  expect(pick(after,cplanePointToWorld(tilted,0,5))).toMatchObject({status:"continue",session:after});
  expect(applyInteractiveTextInput(after,b.join(","),off,layer,[]).status).toBe("commit");
});

it("uses a defensive frame copy and keeps Center with local symmetrical extents", () => {
  const source: CPlaneState = {...tilted,origin:[...tilted.origin],yAxis:[...tilted.yAxis]};
  const centered=start(source,{Center:"Yes"});
  source.origin[2]=999; source.yAxis[1]=999;
  const captured=commandDrawingFrame("perspective",centered,raised)!;
  expect(captured.name).toBe(tilted.name);
  for (const field of ["origin","xAxis","yAxis"] as const)
    captured[field].forEach((value,i)=>expect(value).toBeCloseTo(tilted[field][i]!,12));
  const after=pick(centered,tilted.origin).session!;
  const result=pick(after,cplanePointToWorld(tilted,1.5,2));
  const uv=result.newMeshes![0]!.positions.map(p=>projectToCPlane(tilted,p));
  expect(Math.min(...uv.map(p=>p.u))).toBeCloseTo(-1.5,10);
  expect(Math.max(...uv.map(p=>p.u))).toBeCloseTo(1.5,10);
  expect(Math.min(...uv.map(p=>p.v))).toBeCloseTo(-2,10);
  expect(Math.max(...uv.map(p=>p.v))).toBeCloseTo(2,10);
});

it("refuses a degenerate captured frame; preserves the default when capture is out of scope", () => {
  const invalid=start({...tilted,yAxis:[2,0,0]});
  expect(invalid.planeCPlane).toBeNull();
  expect(pick(invalid,[0,0,0])).toMatchObject({status:"continue",session:invalid});
  expect(finishInteractiveSession(invalid,layer).newMeshes).toBeUndefined();
  for (const s of [start(WORLD_TOP_CPLANE),start(tilted,{},false)]) {
    expect(s.planeCPlane).toBeUndefined();
    const result=finishInteractiveSession(s,layer);
    expect(result.status).toBe("commit");
    expect(result.logMessage).toMatch(/10\.0 × D 10\.0 \(default\)/);
  }
});
