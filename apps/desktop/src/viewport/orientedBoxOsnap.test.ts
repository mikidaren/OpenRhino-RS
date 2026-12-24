import {expect,it} from "vitest";
import * as THREE from "three";
import {DEFAULT_AIDS} from "../app/constants";
import type {InteractiveSessionState,SnapHit} from "../types/blueprint";
import {WORLD_FRONT_CPLANE as FRONT} from "./cplane";
import {computeInteractivePoint,type ComputeInteractivePointContext} from "./osnap";
const a:[number,number,number]=[1,2,3],b:[number,number,number]=[3,2,6];
const base:InteractiveSessionState={commandName:"Box",stepIndex:1,prompt:"",options:{},pickedPoints:[a],exactBoxPlane:FRONT,
  pickConstraint:{kind:"cplane"},selectedTargetIds:[],sourceCurve:null,canFinishWithEnter:false};
function fixture(session=base,snap:SnapHit|null=null,project=false){
  const camera=new THREE.PerspectiveCamera(45,1,.1,100);
  camera.position.set(10,-12,14);camera.lookAt(2,1,4);camera.updateProjectionMatrix();camera.updateMatrixWorld();
  return {camera,ctx:{aids:{...DEFAULT_AIDS,osnap:true,osnapProject:project},cplane:FRONT,session,
    panes:new Map([["perspective",{camera,target:new THREE.Vector3(2,1,4)}]]),layout:"single",options:undefined,
    canvasWrapEl:null,ndcForClient:(x:number,y:number)=>new THREE.Vector2(x,y),
    findOsnapHit:()=>snap} satisfies ComputeInteractivePointContext};
}
it("keeps the actual native off-plane snap unless Project was explicitly chosen",()=>{
  const actual:SnapHit={kind:"End",point:[3,2.25,6]};
  const {ctx}=fixture(base,actual);
  expect(computeInteractivePoint(0,0,"perspective",false,ctx)?.point).toEqual(actual.point);
  const projected=fixture(base,actual,true);
  expect(computeInteractivePoint(0,0,"perspective",false,projected.ctx)?.point).toEqual(b);
});
it("uses the signed normal for a physical height ray instead of Z",()=>{
  const s:InteractiveSessionState={...base,stepIndex:2,pickedPoints:[a,b],pickConstraint:{kind:"surface-distance",basePoint:b,axis:[0,-1,0]}};
  const {ctx,camera}=fixture(s),q=new THREE.Vector3(3,-2,6).project(camera);
  const hit=computeInteractivePoint(q.x,q.y,"perspective",false,{...ctx,aids:{...ctx.aids,gridSnap:false}});
  expect(hit?.point[0]).toBe(3);expect(hit?.point[1]).toBeCloseTo(-2,10);expect(hit?.point[2]).toBe(6);
});
it("projects a real roof snap onto the signed normal, not world Z",()=>{
  const s:InteractiveSessionState={...base,stepIndex:2,pickedPoints:[a,b],pickConstraint:{kind:"surface-distance",basePoint:b,axis:[0,-1,0]}};
  const {ctx}=fixture(s,{kind:"End",point:[9,-2,42]});
  expect(computeInteractivePoint(0,0,"perspective",false,ctx)?.point).toEqual([3,-2,6]);
});
