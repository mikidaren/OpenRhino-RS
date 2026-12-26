import {describe,expect,it,vi} from "vitest";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {startSelectedBooleanV2,startSelectedUnionV2} from "./selectedUnionV2";
import type {ExactBooleanRequestV2,ExactUnionRequestV2} from "./exactUnionDraftV2";
function fixture(n=3){
  const selection=createExactInteractionSelectionV2(),lease={documentId:"doc",revision:4};
  const z={x:0,y:0,z:0},placement={origin:z,x_axis:{...z,x:1},y_axis:{...z,y:1},normal:{...z,z:1}};
  const caches:KernelRenderCacheV2[]=Array.from({length:n},(_,i)=>({bodyId:"body-"+i,triangleFaceIds:["native-face-"+i],placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],edgeSegmentIds:[]}));
  const view:KernelReadProjectionV2={...lease,caches,unavailable:[],undoDepth:1,redoDepth:0};
  let now=lease,published=view,plane=1,blocked=false,permitted=true;
  const binding=bindKernelViewportV2(view,()=>now);
  const group={bodies:caches.map(c=>binding.resolveBody(c)!),curves:[]};
  selection.marquee(view,group,"replace");
  const controller={canSave:()=>true,previewUnionReplacement:vi.fn(),markPreviewUnionReplacementRendered:vi.fn(),commitPreviewUnionReplacement:vi.fn(),cancelPreviewOutputs:vi.fn()};
  const owner={controller},stage=vi.fn<(req:ExactUnionRequestV2)=>void>(),report=vi.fn();
  const p={selection,owner:()=>owner,current:()=>now,published:()=>published,binding:()=>binding,planeVersion:()=>plane,blocked:()=>blocked,stage,report};
  return {p,stage,group,view,selection,start:(name="BooleanUnion")=>startSelectedUnionV2(name,"",()=>permitted,p),
    plane(){plane++;},lock(){blocked=true;},switchDoc(){now={...now,documentId:"other"};},
    graph(){published={...view,documentGraph:{status:"unavailable"} as KernelReadProjectionV2["documentGraph"]};},mode(){permitted=false;}};
}
describe("selected BooleanUnion route",()=>{
  it("retains native operand order, delegating closedness to the kernel",()=>{
    const f=fixture();expect(f.start()).toBe(true);const req=f.stage.mock.calls[0][0];expect(req.operands).toEqual(["body-0","body-1","body-2"]);expect(req.current()).toBe(true);
    req.published!();expect(f.selection.get().group).toBeUndefined();
  });
  it.each(["selection","plane","lock","mode","document","view"] as const)("invalidates a live candidate when %s changes",reason=>{
    const f=fixture();f.start();const req=f.stage.mock.calls[0][0];
    if(reason==="selection"){f.selection.clear();f.selection.marquee(f.view,f.group,"replace");}
    if(reason==="plane")f.plane();if(reason==="lock")f.lock();if(reason==="mode")f.mode();
    if(reason==="document")f.switchDoc();if(reason==="view")f.graph();
    expect(req.current()).toBe(false);if(reason==="selection"){req.published!();expect(f.selection.get().group).toBeDefined();}
  });
  it("leaves older one/two-body and other operations untouched; a too-large union never falls back",()=>{
    const two=fixture(2);expect(two.start()).toBe(false);
    const three=fixture(3);expect(three.start("BooleanDifference")).toBe(false);
    const many=fixture(17);expect(many.start()).toBe(true);expect(many.stage).not.toHaveBeenCalled();
  });
  it("a stale/mixed preselection is refused as a whole with no native call",()=>{
    const f=fixture(),fake={...f.group.bodies[0]};f.selection.marquee(f.view,{bodies:[fake,...f.group.bodies.slice(1)],curves:[]},"replace");
    expect(f.start()).toBe(true);expect(f.stage).not.toHaveBeenCalled();
    const m=fixture(),point={kind:"point" as const,entityId:"pt",revision:4,documentId:"doc"};
    m.selection.marquee(m.view,{bodies:m.group.bodies.slice(0,2),curves:[],points:[point]},"replace");
    expect(m.start()).toBe(true);expect(m.stage).not.toHaveBeenCalled();
  });
});

describe("multi-Boolean stage authority",()=>{
  it("authenticates selected original bodies before masking, then pins their immutable selection version",()=>{
    const f=fixture(),layered={...f.view,documentGraph:{status:"ready" as const,unitSystem:4,metresPerUnit:1,
      sourceOmissions:[],layers:[],materials:[],groups:[],definitions:[],objects:[],instances:[],definitionViews:[]}};
    const binding=bindKernelViewportV2(layered,()=>layered);
    let visible=true;
    const bits={bodies:layered.caches.map(c=>binding.resolveBody(c,()=>visible)!),curves:[]};
    f.selection.marquee(layered,bits,"replace");
    const owner={controller:{...f.p.owner().controller,previewBooleanReplacement:vi.fn()}};
    const stage=vi.fn<(req:ExactBooleanRequestV2)=>void>();
    const p={...f.p,owner:()=>owner,current:()=>layered,published:()=>layered,binding:()=>binding,stage};
    const command={type:"boolean_sets",operation:"difference",targets:["body-2"],tools:["body-1","body-0"]} as const;
    expect(startSelectedBooleanV2("BooleanDifference",command,()=>true,p)).toBe(true);
    const r=stage.mock.calls[0][0];expect(r.command).toEqual(command);expect(r.source).toBe(layered);expect(r.current()).toBe(true);
    visible=false;expect(binding.bodyEditSelection(bits.bodies[0])).toBeUndefined();
    expect(r.current()).toBe(true);
    f.plane();expect(r.current()).toBe(false);
  });
  it("does not stage a subset of a mixed or mismatched ordered selection",()=>{
    const f=fixture(),owner={controller:{...f.p.owner().controller,previewBooleanReplacement:vi.fn()}};
    const p={...f.p,owner:()=>owner},command={type:"boolean_many",operation:"intersection",operands:["body-1","body-2"]} as const;
    expect(startSelectedBooleanV2("BooleanIntersection",command,()=>true,p)).toBe(true);
    expect(f.stage).not.toHaveBeenCalled();
    f.selection.marquee(f.view,{bodies:f.group.bodies.slice(1),curves:[]},"replace");
    expect(startSelectedBooleanV2("BooleanIntersection",command,()=>true,p)).toBe(true);
    expect(f.stage).toHaveBeenCalledOnce();
  });
});
