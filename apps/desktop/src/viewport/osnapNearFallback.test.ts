import * as THREE from "three";
import { expect, it } from "vitest";
import { DEFAULT_AIDS } from "../app/constants";
import { startInteractiveSession } from "../rhino/interactive";
import type { CurveData } from "../types/blueprint";
import { computeInteractivePoint, findOsnapHit, type FindOsnapHitContext, type SnapSegment } from "./osnap";

const curve: CurveData = {id:"ridge",kind:"Line",closed:false,points:[{x:-1,y:0,z:4},{x:1,y:0,z:4}]};
const ridge: SnapSegment = {a:[-1,0,4],b:[1,0,4],closedCurve:false,curve,segmentIndex:0};
function scene(): FindOsnapHitContext {
  const camera = new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
  camera.position.z = 20;
  camera.updateMatrixWorld();
  return {
    aids:{...DEFAULT_AIDS,osnap:true,osnapFilters:{
      end:true,near:true,point:false,mid:false,cen:false,int:false,perp:false,tan:false,quad:false,grid:false,
    }},
    panes:new Map([["top",{camera,target:new THREE.Vector3()}]]),
    canvasWrapEl:{getBoundingClientRect:() => ({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,
    layout:"single",options:undefined,
    snapCandidates:[{kind:"End",point:[.05,0,2]}],
    snapSegments:[ridge],
  };
}
const locate = (ctx: FindOsnapHitContext) => findOsnapHit(500,500,"top",ctx);

it("skips the segment scan when even a centred Near cannot win over a discrete hit", () => {
  const ctx = scene();
  let visits = 0;
  const segments = ctx.snapSegments!;
  ctx.snapSegments = new Proxy(segments,{
    get(target,key,receiver) {
      if (key === Symbol.iterator) visits++;
      return Reflect.get(target,key,receiver);
    },
  });
  expect(locate(ctx)).toMatchObject({kind:"End",point:[.05,0,2]});
  expect(visits).toBe(0);
  // A disabled point filter and an out-of-aperture candidate cannot suppress Near.
  ctx.snapCandidates = [{kind:"Point",point:[0,0,2]},{kind:"End",point:[.2,0,2]}];
  expect(locate(ctx)).toMatchObject({kind:"Near",point:[0,0,4]});
  expect(visits).toBe(1);
});

it("preserves Near-only hover and a confirmed Pencil edge's source receipt", () => {
  const ctx = scene();
  ctx.aids.osnapFilters = {...ctx.aids.osnapFilters!,end:false};
  expect(locate(ctx)).toMatchObject({kind:"Near",point:[0,0,4],screenX:500,screenY:500});
  expect(locate(ctx)?.pencilEdge).toBeUndefined();
  ctx.certifyNear = (source,point,t) => {
    expect(source).toBe(ridge);
    expect(t).toBe(.5);
    return {curve,point,segmentIndex:0};
  };
  expect(locate(ctx)?.pencilEdge).toEqual({curve,point:[0,0,4],segmentIndex:0});
});

it("still solves mixed modes Int and Perp ahead of an offset endpoint", () => {
  const ctx = scene();
  ctx.snapSegments = [ridge,{a:[0,-1,4],b:[0,1,4],closedCurve:false}];
  ctx.aids.osnapFilters = {...ctx.aids.osnapFilters!,int:true};
  expect(locate(ctx)).toMatchObject({kind:"Int",point:[0,0,4]});
  ctx.aids.osnapFilters = {...ctx.aids.osnapFilters!,int:false,perp:true};
  ctx.snapSegments = [ridge];
  ctx.prevPoint = [0,1,4];
  expect(locate(ctx)).toMatchObject({kind:"Perp",point:[0,0,4]});
});

it("preserves the exact constrained height in preview and click modes", () => {
  const ctx = scene();
  const session = startInteractiveSession("Line",{},[]);
  session.pickConstraint = {kind:"height",basePoint:[7,8,0]};
  const pick = (shiftKey: boolean) => computeInteractivePoint(500,500,"top",shiftKey,{
    ...ctx,session,ndcForClient:() => new THREE.Vector2(),findOsnapHit:(x,y,preset) => findOsnapHit(x,y,preset,ctx),
  });
  const preview = pick(false);
  expect(preview).toMatchObject({point:[7,8,2],snap:{kind:"End",point:[.05,0,2]}});
  ctx.certifyNear = () => {throw Error("must not certify a losing Near");};
  expect(pick(true)).toEqual(preview);
});

it("certifies the exact winning discrete Mid only for one same-source visible Pencil segment",()=>{
  const ctx=scene();
  ctx.aids.osnapFilters={...ctx.aids.osnapFilters!,end:false,near:false,mid:true};
  ctx.snapCandidates=[{kind:"Mid",point:[0,0,4]}];
  expect(locate(ctx)).toMatchObject({kind:"Mid",point:[0,0,4]});
  expect(locate(ctx)?.pencilEdge).toBeUndefined();
  const accepted={curve,point:[0,0,4] as [number,number,number],segmentIndex:0};
  let calls=0;
  ctx.certifyNear=(candidate,point,t)=>{
    calls++;expect(candidate).toBe(ridge);expect(point).toEqual([0,0,4]);expect(t).toBe(.5);return accepted;
  };
  expect(locate(ctx)?.pencilEdge).toEqual(accepted);
  expect(calls).toBe(1);
  ctx.snapSegments=[ridge,{...ridge,a:[0,-1,4],b:[0,1,4]}];
  expect(locate(ctx)?.pencilEdge).toBeUndefined();
  expect(calls).toBe(1);
  ctx.snapSegments=[ridge];
  ctx.certifyNear=()=>undefined;
  expect(locate(ctx)?.pencilEdge).toBeUndefined();
});
