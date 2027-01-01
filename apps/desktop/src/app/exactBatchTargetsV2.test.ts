import {describe,it,expect} from "vitest";
import {mintExactBatchDestinationsV2,mintExactCopyDestinationsV2,resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";

const lease={documentId:"proof-doc",revision:7};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body:KernelRenderCacheV2={bodyId:"sheet",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]};
const view:KernelReadProjectionV2={...lease,caches:[body],curveCaches:[{entityId:"line",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}],
  unavailable:[],undoDepth:7,redoDepth:0,documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[],materials:[],
    groups:[],definitions:[],instances:[],definitionViews:[],objects:[{id:"linked",entityId:"line",name:"Line",layer:"layer",owner:{kind:"model"},
      mode:"normal",material:null,material_source:"layer"}]}};
const build=()=>{
  let revision=7;
  const binding=bindKernelViewportV2(view,()=>({...lease,revision}));
  const line={...lease,kind:"curve" as const,entityId:"line"};
  expect(binding.mintCurveAuthority(line,()=>true)).toBe(true);
  const sheet=binding.resolveBody(body)!;
  return {binding,line,sheet,picks:createExactInteractionSelectionV2(),retire:()=>{revision++;}};
};

describe("proven mixed exact batch selection",()=>{
  it("keeps loose open sheets and linked curves in one transaction and allocates station-major IDs",()=>{
    const {binding,line,sheet,picks}=build();
    picks.marquee(view,{bodies:[sheet],curves:[line]},"replace");
    const result=resolveExactBatchSelectionV2(picks.get(),binding)!;
    expect(result).toEqual({targets:[{kind:"entity",id:"sheet"},{kind:"entity",id:"line"}],
      bodies:[body],curves:view.curveCaches});
    let id=0;
    expect(mintExactBatchDestinationsV2(result,view,2,()=>`id-${++id}`)).toEqual([
      {kind:"entity",entity_id:"id-1",object_id:null},{kind:"entity",entity_id:"id-2",object_id:"id-3"},
      {kind:"entity",entity_id:"id-4",object_id:null},{kind:"entity",entity_id:"id-5",object_id:"id-6"},
    ]);
  });
  it("rejects a forged member, an expired current frame, and an intentional subobject selection",()=>{
    const {binding,line,sheet,picks,retire}=build();
    picks.marquee(view,{bodies:[sheet],curves:[{...line}]},"replace");
    expect(resolveExactBatchSelectionV2(picks.get(),binding)).toBeUndefined();
    picks.body(view,{intent:"subObject",pick:sheet});
    expect(resolveExactBatchSelectionV2(picks.get(),binding)).toBeUndefined();
    picks.curve(view,line);
    expect(resolveExactBatchSelectionV2(picks.get(),binding)?.targets).toEqual([{kind:"entity",id:"line"}]);
    retire();
    expect(resolveExactBatchSelectionV2(picks.get(),binding)).toBeUndefined();
  });
});


describe("large exact root operations",()=>{
  it("keeps 257, 1024 and 10000 authentic picked root IDs; direct Copy does not inherit Array fan-out",()=>{
    for(const count of [257,1024,10000]){
      const caches=Array.from({length:count},(_,i)=>({...body,bodyId:"root-"+i}));
      const current:KernelReadProjectionV2={...view,caches,documentGraph:undefined};
      const binding=bindKernelViewportV2(current,()=>lease);
      const picks=createExactInteractionSelectionV2();
      const bodies=caches.map(c=>binding.resolveBody(c)!);
      picks.marquee(current,{bodies,curves:[]},"replace");
      const selection=resolveExactBatchSelectionV2(picks.get(),binding)!;
      expect(selection.targets.map(t=>t.id)).toEqual(caches.map(c=>c.bodyId));
      let seq=0;
      const copied=mintExactCopyDestinationsV2(selection,current,1,()=>String(++seq));
      expect(copied).toHaveLength(count);
      expect(new Set(copied.map(c=>c.kind==="entity"?c.entity_id:"")).size).toBe(count);
      expect(mintExactBatchDestinationsV2(selection,current,1,()=>String(++seq))).toHaveLength(count<=4096?count:0);
      picks.marquee(current,{bodies:[...bodies.slice(0,-1),{...bodies[bodies.length-1]!}],curves:[]},"replace");
      expect(resolveExactBatchSelectionV2(picks.get(),binding)).toBeUndefined();
    }
  });
});
