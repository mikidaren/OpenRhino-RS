import { expect, it } from "vitest";
import { PerspectiveCamera, Vector2 } from "three";
import { DEFAULT_AIDS } from "../app/constants";
import { startInteractiveSession } from "../rhino/interactive";
import type { SnapHit } from "../types/blueprint";
import { cplanePointToWorld, cplaneFromPoints, WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE, type CPlanePt, type CPlaneState } from "./cplane";
import { computeInteractivePoint, type ComputeInteractivePointContext } from "./osnap";

function pick(target: CPlanePt, {
  cp = WORLD_FRONT_CPLANE, cameraAt = [6,-12,10], cmd = "Line", last, snap = null,
  planar = false, gridSnap = false, shift = false, fixed, far = 10000, captureRectangle = false,
}: {
  cp?: CPlaneState; cameraAt?: CPlanePt; cmd?: string; last?: CPlanePt; snap?: SnapHit | null;
  planar?: boolean; gridSnap?: boolean; shift?: boolean; fixed?: number; far?: number; captureRectangle?: boolean;
} = {}) {
  const camera = new PerspectiveCamera(60, 1, 0.1, far);
  camera.position.set(...cameraAt);
  camera.lookAt(...target);
  camera.updateMatrixWorld();
  const session = startInteractiveSession(cmd, {}, [], null, undefined, captureRectangle ? cp : undefined);
  if (last) session.pickedPoints = [last];
  const ctx: ComputeInteractivePointContext = {
    session, cplane:cp, referenceFixedCoordinate:fixed,
    aids: {...DEFAULT_AIDS, osnap:false, planar, gridSnap, gridSnapStep:1},
    panes: new Map([["perspective", {camera,target:camera.position.clone().set(...target)}]]),
    layout:"single", options:undefined, canvasWrapEl:null,
    ndcForClient: () => new Vector2(), findOsnapHit: () => snap,
  };
  return computeInteractivePoint(0,0,"perspective",shift,ctx);
}

it.each(["Line", "Polyline"])("%s respects the actual perspective drawing plane", cmd => {
  const hit = pick([2,0,4],{cmd});
  expect(hit?.point[0]).toBeCloseTo(2,9);
  expect(hit?.point[1]).toBe(0);
  expect(hit?.point[2]).toBeCloseTo(4,9);
});

it("snaps grid and Shift-Ortho in translated, tilted plane coordinates", () => {
  const cp = cplaneFromPoints([1,2,4],[2,2,4],[1,3,5])!;
  const target = cplanePointToWorld(cp,3.1,1.4);
  expect(pick(target,{cp,gridSnap:true})?.point).toEqual(cplanePointToWorld(cp,3,1));
  const start = cplanePointToWorld(cp,0,0.25);
  const locked = pick(target,{cp,last:start,gridSnap:true,shift:true});
  const expected = cplanePointToWorld(cp,3,0.25);
  expected.forEach((v,i)=>expect(locked?.point[i]).toBeCloseTo(v,10));
});

it("keeps true 3D OSnap except for explicit Planar normal offset", () => {
  const snap: SnapHit = {kind:"End",point:[4,7,8]};
  const last: CPlanePt = [1,2,3];
  expect(pick([2,0,4],{last,snap})?.point).toEqual([4,7,8]);
  expect(pick([2,0,4],{last,snap,planar:true})?.point).toEqual([4,2,8]);
  expect(pick([2,2,4],{last,planar:true})?.point[1]).toBe(2);
  expect(snap.point).toEqual([4,7,8]);
});

it("does not fabricate a camera-plane hit on invalid, edge-on, backward or far planes", () => {
  expect(pick([2,-12,4])).toBeNull();
  expect(pick([2,-13,4])).toBeNull();
  expect(pick([2,0,4],{cameraAt:[6,-5000,10]})).toBeNull();
  expect(pick([2,0,4],{cp:{...WORLD_FRONT_CPLANE,yAxis:[1,0,0]}})).toBeNull();
});

it("leaves world top, other commands and fixed reference tracing unchanged", () => {
  expect(pick([2,0,4],{cp:WORLD_TOP_CPLANE})?.point[2]).toBeCloseTo(0);
  expect(pick([2,0,4],{cmd:"Rectangle"})?.point[2]).toBeCloseTo(0);
  expect(pick([2,0,4],{fixed:6})?.point[2]).toBeCloseTo(6);
});

it("rejects a custom plane outside camera depth even for a forward ray", () => {
  expect(pick([2,0,4],{cameraAt:[2,-0.01,4]})).toBeNull();
  expect(pick([2,0,4],{cameraAt:[2,-6,4],far:5})).toBeNull();
  expect(pick([2,0,4],{cameraAt:[2,-0.11,4]})).not.toBeNull();
});

it("rechecks camera depth after local grid or Ortho changes a visible hit", () => {
  const cameraAt: CPlanePt = [0,-0.02,4];
  const target: CPlanePt = [0.21,0,4];
  expect(pick(target,{cameraAt})).not.toBeNull();
  expect(pick(target,{cameraAt,gridSnap:true})).toBeNull();
  expect(pick(target,{cameraAt,last:[0,0,2],shift:true})).toBeNull();
});

it("uses the explicit Rectangle frame from the first point and holds its elevation through an off-plane snap",()=>{
  expect(pick([2,0,4],{cmd:"Rectangle",captureRectangle:true})?.point[2]).toBeCloseTo(4,9);
  const hit = pick([5,2,5],{cmd:"Rectangle",captureRectangle:true,last:[2,2,3]});
  expect(hit?.point[1]).toBeCloseTo(2,9);
  expect(hit?.point[2]).toBeCloseTo(5,9);
});

it("rejects an end-on custom Rectangle pointer ray instead of falling back to XY",()=>{
  expect(pick([0,2,4],{cmd:"Rectangle",captureRectangle:true,cameraAt:[6,2,4]})).toBeNull();
});
