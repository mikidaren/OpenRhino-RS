import {expect,it} from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession } from "./interactive";
import { arcPointOnPlane, centerArcOnPlane } from "./centerArc";
import { cplaneFromPoints, cplanePointToWorld, dotPt, WORLD_TOP_CPLANE, type CPlanePt } from "../viewport/cplane";
import { commandDrawingFrame } from "../viewport/osnap";

const layer="Default";
const tilted=()=>cplaneFromPoints([3,7,11],[5,7,11],[3,8,12])!;
const pick=(s:ReturnType<typeof startInteractiveSession>,p:CPlanePt)=>applyInteractivePoint(s,p,layer,[]);
const start=(frame=tilted())=>startInteractiveSession("ArcCenter",{},[],null,undefined,frame);

it("uses true center, start, end direction on a non-XY CPlane; preview and commit match",()=>{
  const frame=tilted(), initial=start(frame);
  const center=cplanePointToWorld(frame,1,2);
  const origin=cplanePointToWorld(frame,3,2);
  const direction=cplanePointToWorld(frame,1,7); // an angle witness, not a new radius
  expect(initial.prompt).toBe("Center of arc:");
  expect(commandDrawingFrame("top",initial,thatOtherPlane())).toEqual(initial.centerArcPlane);
  const first=pick(initial,center).session!;
  expect(first.prompt).toBe("Arc start point:");
  const second=pick(first,origin).session!;
  expect(second.prompt).toBe("Arc end direction:");
  const preview=computeInteractivePreview(second,direction,[]).curves[0]!;
  const committed=pick(second,direction);
  expect(committed.status).toBe("commit");
  const curve=committed.newCurves![0]!;
  expect(curve).toEqual(preview);
  expect(curve.kind).toBe("Arc");
  expect(curve.closed).toBe(false);
  const p=curve.points.map(v=>[v.x,v.y,v.z] as CPlanePt);
  expect(p[0]).toEqual(origin);
  for(const q of p){
    expect(arcPointOnPlane(frame,q)).toBe(true);
    expect(Math.hypot(...q.map((v,i)=>v-center[i]!))).toBeCloseTo(2,10);
  }
  p[p.length-1]!.forEach((v,i)=>expect(v).toBeCloseTo(cplanePointToWorld(frame,1,4)[i]!,11));
});
function thatOtherPlane(){return {...WORLD_TOP_CPLANE,origin:[0,0,99] as CPlanePt};}

it("uses the requested clockwise sweep and refuses same-ray, off-plane and zero radius",()=>{
  const frame=tilted();
  const c=cplanePointToWorld(frame,0,0),p=cplanePointToWorld(frame,2,0),q=cplanePointToWorld(frame,0,3);
  const off:CPlanePt=[q[0],q[1],q[2]+.01];
  expect(centerArcOnPlane(frame,c,p,q,"CW")?.sweepRadians).toBeCloseTo(-3*Math.PI/2);
  expect(centerArcOnPlane(frame,c,p,cplanePointToWorld(frame,5,0),"CCW")).toBeNull();
  expect(centerArcOnPlane(frame,c,p,off,"CCW")).toBeNull();
  expect(centerArcOnPlane(frame,c,c,q,"CCW")).toBeNull();
  const first=pick(start(frame),c).session!;
  expect(pick(first,c).session).toEqual(first);
  const second=pick(first,p).session!;
  expect(pick(second,off).session).toEqual(second);
  expect(pick(second,off).newCurves).toBeUndefined();
  expect(computeInteractivePreview(second,off,[]).curves).toEqual([]);
  const updated=applyInteractiveTextInput(second,"Direction=CW",q,layer,[]).session!;
  expect(pick(updated,q).logMessage).toMatch(/270\.0° CW/);
  expect(applyInteractiveTextInput(updated,"Direction=typo",q,layer,[]).session).toEqual(updated);
});

it("does not adopt a mutated work-plane reference or change legacy two-point-arc ordering",()=>{
  const live=tilted(),session=start(live);
  const pickedFrame=commandDrawingFrame("perspective",session,live)!;
  live.xAxis[0]=999;
  live.origin[2]=500;
  expect(pickedFrame.xAxis[0]).toBe(1);
  expect(pickedFrame.origin[2]).toBe(11);
  expect(dotPt(pickedFrame.xAxis,pickedFrame.yAxis)).toBeCloseTo(0,12);
  const old=startInteractiveSession("Arc",{},[],null,undefined,live);
  expect(old.centerArcPlane).toBeUndefined();
  expect(old.prompt).toBe("Start point of arc:");
  const begin=pick(old,[0,0,0]).session!;
  expect(begin.prompt).toBe("End point of arc:");
  const end=pick(begin,[4,0,0]).session!;
  expect(end.prompt).toBe("Point on arc:");
  expect(pick(end,[2,2,0]).newCurves?.[0]?.kind).toBe("Arc");
});
