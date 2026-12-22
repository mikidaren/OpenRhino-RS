import {describe,it,expect} from "vitest";
import {prepareMergeAllCoplanarFacesV2 as prepare} from "./exactMergeCoplanarV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body=(bodyId:string):KernelRenderCacheV2=>({bodyId,placement,positions:[[0,0,0],[1,0,0],[0,1,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]});
const view:KernelReadProjectionV2={documentId:"doc",revision:7,caches:[body("floor"),body("roof")],
  curveCaches:[{entityId:"rail",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}],
  unavailable:[],undoDepth:3,redoDepth:0};
function scene(){
  let revision=7;const gate=bindKernelViewportV2(view,()=>({documentId:"doc",revision}));
  const picks=createExactInteractionSelectionV2(),bodies=view.caches.map(x=>gate.resolveBody(x)!);
  const rail={documentId:"doc",revision,kind:"curve" as const,entityId:"rail"};
  expect(gate.mintCurveAuthority(rail,()=>true)).toBe(true);
  return {picks,bodies,rail,retire:()=>revision++,command:()=>prepare(resolveExactBatchSelectionV2(picks.get(),gate))};
}
describe("MergeAllCoplanarFaces exact command adapter",()=>{
  it("sends both proved roots in one transaction and preserves pick order",()=>{
    const s=scene();s.picks.marquee(view,{bodies:s.bodies,curves:[]},"replace");
    expect(s.command()).toEqual({type:"merge_all_coplanar_faces",targets:["floor","roof"]});
    s.retire();expect(s.command()).toBeUndefined();
  });
  it("never drops a selected curve, promotes a subobject, or uses a stale pick",()=>{
    const s=scene();s.picks.marquee(view,{bodies:s.bodies,curves:[s.rail]},"replace");
    expect(s.command()).toBeUndefined();
    s.picks.body(view,{intent:"subObject",pick:s.bodies[0]!}); expect(s.command()).toBeUndefined();
    expect(prepare(undefined)).toBeUndefined();
  });
});
