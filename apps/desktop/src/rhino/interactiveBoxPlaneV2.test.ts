import {describe,it,expect} from "vitest";
import {WORLD_FRONT_CPLANE as FRONT,WORLD_RIGHT_CPLANE as RIGHT,WORLD_TOP_CPLANE as TOP,cplaneFromPoints,type CPlanePt as Pt} from "../viewport/cplane";
import {orientedBoxCommand,orientedBoxBase,boxOffset,boxHeightPoint,boxTypedPoint,primitiveBoxPlane,copyBoxPlane,boxPlaneEquals} from "./orientedBoxGesture";
import {computeInteractivePreview} from "./interactive";
import type {InteractiveSessionState} from "../types/blueprint";
const a:Pt=[1,2,3],b:Pt=[3,2,6];
describe("native oriented Box request",()=>{
  it("preserves three real world points and Front chart normal (-Y)",()=>{
    expect(orientedBoxCommand(FRONT,a,b,[3,-2,6],false,"box")).toEqual({
      type:"box",id:"box",width:2,depth:3,height:4,placement:{origin:{x:1,y:2,z:3},
        x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}}});
  });
  it("moves bottom origin along the frozen normal for negative height; does not reflect chart",()=>{
    expect(orientedBoxCommand(FRONT,a,b,[3,6,6],false,"box")).toMatchObject({height:4,placement:{
      origin:{x:1,y:6,z:3},normal:{x:0,y:-1,z:0}}});
  });
  it("uses Right plane with +X normal",()=>{
    expect(orientedBoxCommand(RIGHT,a,[1,4,6],[5,4,6],false,"box")).toMatchObject({
      width:2,depth:3,height:4,placement:{origin:{x:1,y:2,z:3},normal:{x:1,y:0,z:0}}});
  });
  it("supports a genuine tilted 45-degree frame and local chart offsets",()=>{
    const p=cplaneFromPoints([0,0,0],[1,0,0],[0,1,1])!;
    const corner=boxOffset(p,a,2,3),end=boxHeightPoint(p,corner,4);
    const result=orientedBoxCommand(p,a,corner,end,false,"box")!;
    expect(result.type).toBe("box");
    if(result.type!=="box")throw Error("not native Box");
    expect(result.width).toBeCloseTo(2,12);expect(result.depth).toBeCloseTo(3,12);expect(result.height).toBeCloseTo(4,12);
    expect(result.placement.normal.y).toBeCloseTo(-Math.SQRT1_2,12);
    expect(result.placement.normal.z).toBeCloseTo(Math.SQRT1_2,12);
  });
  it("refuses genuinely off-plane native snap and degenerate base, even at georeferenced offsets",()=>{
    expect(orientedBoxBase(FRONT,a,[3,2.001,6],false)).toBeUndefined();
    expect(orientedBoxBase(FRONT,a,[1,2,6],false)).toBeUndefined();
    expect(orientedBoxBase(FRONT,[4e7,2e7,3],[4e7+2,2e7+.01,6],false)).toBeUndefined();
    expect(orientedBoxCommand(FRONT,a,b,b,false,"box")).toBeUndefined();
  });
  it("supports Center and typed local dimensions in project units",()=>{
    expect(boxTypedPoint(FRONT,a,"200 300","cm")).toEqual(b);
    expect(boxTypedPoint(FRONT,undefined,"w1m,2m,3m","mm")).toEqual(a);
    expect(orientedBoxCommand(FRONT,a,b,[3,-2,6],true,"box")).toMatchObject({
      width:4,depth:6,height:4,placement:{origin:{x:-1,y:2,z:0}}});
  });
  it("derives actual Front/Right pane from the exact world-top plane; preserves explicit custom planes",()=>{
    expect(primitiveBoxPlane(TOP,"front",true)).toBe(FRONT);expect(primitiveBoxPlane(TOP,"right",true)).toBe(RIGHT);
    expect(primitiveBoxPlane(TOP,"front",false)).toBe(FRONT);
    const offset=copyBoxPlane(TOP);offset.origin[0]=1e-10;
    expect(primitiveBoxPlane(offset,"front",true)).toBe(offset);
    expect(boxPlaneEquals(offset,TOP)).toBe(false);
  });
  it("renders chart guides without a synthetic solid mesh",()=>{
    const s:InteractiveSessionState={commandName:"Box",stepIndex:2,prompt:"Height:",options:{},pickedPoints:[a,b],
      exactBoxPlane:FRONT,pickConstraint:{kind:"surface-distance",basePoint:b,axis:[0,-1,0]},
      selectedTargetIds:[],canFinishWithEnter:true,sourceCurve:null};
    const p=computeInteractivePreview(s,[3,-2,6],[]);
    expect(p.meshes).toEqual([]);expect(p.curves).toEqual([]);expect(p.guideLines.length).toBe(5);
    expect(p.guideLines[p.guideLines.length-1]).toMatchObject({from:b,to:[3,-2,6]});
  });
});
