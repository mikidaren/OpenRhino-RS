import {expect,it} from "vitest";
import {PerspectiveCamera,Vector3} from "three";
import {makeRectangleSurface} from "../core/geometry/rectangleSurface";
import {pickRectanglePencilRim,type RectangleRim} from "./rectanglePencilRim";
import * as contacts from "./rectanglePencilRim";
import type {Pt} from "../core/geometry/math";

const rim:RectangleRim={corners:[[0,0,0],[4,0,0],[4,3,0],[0,3,0]],edgeIds:["AB","BC","CD","DA"]};
const source={...makeRectangleSurface(rim.corners.map(([x,y,z])=>({x,y,z})))!,id:"native"};
const camera=new PerspectiveCamera(50,1,.1,100);
camera.position.set(6,-5,9);camera.lookAt(2,1.5,0);camera.updateMatrixWorld();
const frame={left:30,top:40,width:820,height:820};
const pixel=(p:Pt)=>{const v=new Vector3(...p).project(camera);return [frame.left+(v.x+1)*410,frame.top+(1-v.y)*410] as const;};
const bound=()=>({kind:"bound" as const,source});
const context={camera,frame,rim:()=>rim,probe:bound,competingCurve:()=>false};
const at=pixel([2,0,0]);

it("certifies the directed midpoint on the actual front owner",()=>{
  expect(pickRectanglePencilRim(context,...at,{kind:"Mid",point:[2,0,0]})).toEqual({source,edgeId:"AB",t:.5,point:[2,0,0]});
  expect(pickRectanglePencilRim(context,...pixel([2,3,0]),null)).toEqual({source,edgeId:"CD",t:.5,point:[2,3,0]});
});

it("does not steal a real line receipt, a foreground lookalike, or a visible competing curve",()=>{
  expect(pickRectanglePencilRim(context,...at,{kind:"Near",point:[2,0,0],pencilEdge:{curve:{id:"line",kind:"Line",closed:false,
    points:[{x:0,y:0,z:0},{x:4,y:0,z:0}]},segmentIndex:0,point:[2,0,0]}})).toBeUndefined();
  const other={...source,id:"lookalike"};
  expect(pickRectanglePencilRim({...context,probe:()=>({kind:"bound",source:other}),rim:m=>m===source?rim:undefined},...at,null)).toBeUndefined();
  expect(pickRectanglePencilRim({...context,competingCurve:()=>true},...at,null)).toBeUndefined();
  expect(pickRectanglePencilRim({...context,probe:()=>({kind:"denied"})},...at,null)).toBeUndefined();
});

it("refuses edge ambiguity and verifies a one-sided silhouette ray",()=>{
  expect(pickRectanglePencilRim(context,...pixel([0,0,0]),null)).toBeUndefined();
  const silhouette={...context,probe:(x:number,y:number)=>Math.hypot(x-at[0],y-at[1])<.1?undefined:bound()};
  expect(pickRectanglePencilRim(silhouette,...at,null)?.point).toEqual([2,0,0]);
});

it("authenticates only the actual front-ray receipt, rejecting identical caller coordinates",()=>{
  const receipt=pickRectanglePencilRim(context,...at,null)!;
  const accept=(contacts as {isRectanglePencilRimHit?:(value:unknown)=>boolean}).isRectanglePencilRimHit;
  expect(accept?.(receipt)).toBe(true);
  expect(accept?.({...receipt})).toBe(false);
  expect(accept?.({source,edgeId:"AB",t:.5,point:[2,0,0]})).toBe(false);
  expect(Object.isFrozen(receipt.point)).toBe(true);
});
