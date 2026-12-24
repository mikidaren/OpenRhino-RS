import {describe,expect,it,vi} from "vitest";
import {OrthographicCamera,PerspectiveCamera,Vector2,Vector3} from "three";
import {DEFAULT_AIDS} from "../app/constants";
import {contourFrameV2,contourInitialSessionV2} from "../app/exactContourAppV2";
import {exactContourViewportHitV2} from "../app/exactContourViewportHitV2";
import {primitiveBoxPlane} from "../rhino/orientedBoxGesture";
import type {CameraPreset,SnapHit} from "../types/blueprint";
import {cplaneFromPoints,cplanePointToWorld,WORLD_TOP_CPLANE,type CPlanePt,type CPlaneState} from "./cplane";
import {computeInteractivePoint,type ComputeInteractivePointContext} from "./osnap";

const cp=cplaneFromPoints([1,2,3],[2,2,3],[1,3,4])!;
const lease={documentId:"contour-ray",revision:4};
const pane=(preset:CameraPreset)=>{
  const camera=preset==="perspective"?new PerspectiveCamera(50,1,.1,150):new OrthographicCamera(-20,20,20,-20,.1,150);
  const position:CPlanePt=preset==="perspective"?[30,-40,50]:preset==="front"?[0,-30,0]:
    preset==="back"?[0,30,0]:preset==="right"?[30,0,0]:preset==="left"?[-30,0,0]:[0,0,30];
  camera.up.set(0,preset==="top"?1:0,preset==="top"?0:1);
  const target=new Vector3();camera.position.set(...position);camera.lookAt(target);camera.updateMatrixWorld();
  return {camera,target};
};
function resolve(preset:CameraPreset, plane:CPlaneState, world:CPlanePt, options:{
  snap?:SnapHit, surface?:()=>CPlanePt|null,grid?:boolean
}={}){
  const p=pane(preset),ndc=new Vector3(...world).project(p.camera);
  const ctx:ComputeInteractivePointContext={session:contourInitialSessionV2(plane),
    panes:new Map([[preset,p]]),cplane:plane,aids:{...DEFAULT_AIDS,planar:false,ortho:false,
      osnap:!!(options.snap||options.surface),osnapProject:false,gridSnap:!!options.grid,gridSnapStep:1},
    options:undefined,layout:"4view",canvasWrapEl:null,ndcForClient:()=>new Vector2(ndc.x,ndc.y),
    findOsnapHit:()=>options.snap??null,findSurfaceHit:options.surface};
  return computeInteractivePoint(0,0,preset,false,ctx);
}

describe("ExtrudeContour's first physical pick uses the same plane as its native profile",()=>{
  it.each(["perspective","front","top"] as const)("intersects the actual tilted custom CPlane ray in %s",preset=>{
    const world=cplanePointToWorld(cp,3,4),hit=resolve(preset,cp,world);
    expect(hit).not.toBeNull();
    expect(new Vector3(...hit!.point).distanceTo(new Vector3(...world))).toBeLessThan(1e-8);
    const frame=contourFrameV2(cp);
    const uv=exactContourViewportHitV2(lease,frame,cp,hit!.point,hit!.snap)?.uv;
    expect(uv?.[0]).toBeCloseTo(3,8);expect(uv?.[1]).toBeCloseTo(4,8);
  });
  it.each(["front","back","right","left"] as const)("keeps default WorldTop first pick specific to %s",preset=>{
    const frame=primitiveBoxPlane(WORLD_TOP_CPLANE,preset,true),point=cplanePointToWorld(frame,3,4);
    const hit=resolve(preset,WORLD_TOP_CPLANE,point);
    expect(contourInitialSessionV2(WORLD_TOP_CPLANE).centerArcPlane).toBeUndefined();
    expect(new Vector3(...hit!.point).distanceTo(new Vector3(...point))).toBeLessThan(1e-8);
    const uv=exactContourViewportHitV2(lease,contourFrameV2(frame),frame,hit!.point,hit!.snap)?.uv;
    expect(uv?.[0]).toBeCloseTo(3,8);expect(uv?.[1]).toBeCloseTo(4,8);
  });
  it("does not substitute a world plane when the actual custom plane is edge-on",()=>{
    expect(resolve("right",cp,cplanePointToWorld(cp,3,4))).toBeNull();
  });
  it("uses local grid increments, not world Z grid projection",()=>{
    const hit=resolve("perspective",cp,cplanePointToWorld(cp,3.2,4.4),{grid:true});
    expect(hit?.gridAdjusted).toBe(true);
    expect(new Vector3(...hit!.point).distanceTo(new Vector3(...cplanePointToWorld(cp,3,4)))).toBeLessThan(1e-8);
  });
  it("keeps explicit off-plane object snaps genuine; the contour validator rejects them",()=>{
    const snap:SnapHit={point:[0,0,0],kind:"End"};
    const hit=resolve("perspective",cp,cplanePointToWorld(cp,3,4),{snap});
    expect(hit?.point).toEqual(snap.point);
    expect(exactContourViewportHitV2(lease,contourFrameV2(cp),cp,hit!.point,hit!.snap)).toBeUndefined();
  });
  it("does not let an unrelated surface Near fallback override a custom CPlane ray",()=>{
    const surface=vi.fn(():CPlanePt=>[0,0,0]),world=cplanePointToWorld(cp,3,4);
    const hit=resolve("perspective",cp,world,{surface});
    expect(surface).not.toHaveBeenCalled();
    expect(new Vector3(...hit!.point).distanceTo(new Vector3(...world))).toBeLessThan(1e-8);
  });
});
