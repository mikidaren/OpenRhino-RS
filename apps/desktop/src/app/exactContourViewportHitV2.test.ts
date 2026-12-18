import {describe,expect,it} from "vitest";
import {cplanePointToWorld,cplaneZAxis,type CPlaneState} from "../viewport/cplane";
import {exactContourViewportHitV2} from "./exactContourViewportHitV2";

const q=Math.SQRT1_2;
const plane:CPlaneState={name:"captured tilted CPlane",origin:[10,20,30],xAxis:[q,q,0],yAxis:[0,0,1]};
const frame={origin:plane.origin,xAxis:plane.xAxis,yAxis:plane.yAxis,normal:cplaneZAxis(plane)};
const lease={documentId:"exact-viewport",revision:7};
const onPlane=cplanePointToWorld(plane,4,3);
const offPlane:[number,number,number]=[onPlane[0]+0.01*frame.normal[0],onPlane[1]+0.01*frame.normal[1],onPlane[2]];

describe("exactContourViewportHitV2",()=>{
  it("converts the actual ray point on a non-world plane and retains its owner and chart",()=>{
    const hit=exactContourViewportHitV2(lease,frame,{...plane,name:"renderer alias"},onPlane,null);
    expect(hit?.lease).toEqual(lease);
    expect(hit?.frame).toEqual(frame);
    expect(hit?.uv[0]).toBeCloseTo(4,12);
    expect(hit?.uv[1]).toBeCloseTo(3,12);
  });

  it("does not flatten an off-plane final point even with a valid object snap",()=>{
    expect(exactContourViewportHitV2(lease,frame,plane,offPlane,{point:onPlane})).toBeUndefined();
  });

  it("does not accept an off-plane object snap even when a legacy constraint flattened its final point",()=>{
    expect(exactContourViewportHitV2(lease,frame,plane,onPlane,{point:offPlane})).toBeUndefined();
  });

  it("uses the caller's final point, not an arbitrary companion in-plane snap",()=>{
    const snap={point:cplanePointToWorld(plane,7,2)};
    const hit=exactContourViewportHitV2(lease,frame,plane,onPlane,snap);
    expect(hit?.uv[0]).toBeCloseTo(4,12);
    expect(hit?.uv[1]).toBeCloseTo(3,12);
  });

  it("refuses changed UV charts even when they describe the same geometric plane",()=>{
    const shifted={...plane,origin:cplanePointToWorld(plane,1,0)};
    const swapped={...plane,xAxis:plane.yAxis,yAxis:plane.xAxis};
    expect(exactContourViewportHitV2(lease,frame,shifted,onPlane,null)).toBeUndefined();
    expect(exactContourViewportHitV2(lease,frame,swapped,onPlane,null)).toBeUndefined();
  });

  it("fails closed on missing/degenerate renderer frames or a nonfinite hit",()=>{
    const collapsed:CPlaneState={...plane,xAxis:[0,0,0]};
    const degenerate={...frame,xAxis:collapsed.xAxis,normal:cplaneZAxis(collapsed)};
    expect(exactContourViewportHitV2(lease,frame,undefined,onPlane,null)).toBeUndefined();
    expect(exactContourViewportHitV2(lease,degenerate,collapsed,onPlane,null)).toBeUndefined();
    expect(exactContourViewportHitV2(lease,frame,plane,[NaN,20,30],null)).toBeUndefined();
    expect(exactContourViewportHitV2(lease,frame,plane,onPlane,{point:[Infinity,20,30]})).toBeUndefined();
  });
});
