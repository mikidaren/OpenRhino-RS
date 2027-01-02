import {it,expect,vi} from "vitest";
import {classifyOffsetSourceV2,orderedWorkbenchV2} from "./orderedWorkbenchV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

it("consumes the single-point wholeSelection payload as an existing Split cutter, with live point identity check",async()=>{
  const lease={documentId:"doc",revision:7};
  const frame={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const view:KernelReadProjectionV2={...lease,caches:[],curveCaches:[{entityId:"line",representation:"line",positions:[[0,0,0],[2,0,0]],placement:frame}],unavailable:[],undoDepth:7,redoDepth:0};
  const line={...lease,kind:"curve" as const,entityId:"line"},node={...lease,kind:"point" as const,entityId:"node"};
  const binding={...bindKernelViewportV2(view,()=>lease),ownsPoint:(p:typeof node)=>p===node};
  expect(binding.mintCurveAuthority(line,()=>true)).toBe(true);
  const execute=vi.fn(async()=>({kind:"published"}));
  const tool=orderedWorkbenchV2({selection:()=>({}),published:()=>view,current:()=>lease,binding:()=>binding,blocked:()=>false,
    mint:()=>"split",clear:vi.fn(),execute,session:()=>null,setSession:vi.fn(),paint:vi.fn(),peek:async()=>undefined,report:vi.fn()});
  tool.start("Split","","m",frame);tool.pickCurve(line);await tool.finish();
  // Pointer event and marquee are routed identically. Cloning a pick cannot forge its live ownership.
  tool.marquee({bodies:[],curves:[],points:[{...node}]},"replace");await tool.finish();expect(execute).not.toHaveBeenCalled();
  tool.marquee({bodies:[],curves:[],points:[node]},"replace");await tool.finish();
  expect(execute).toHaveBeenCalledWith(lease,expect.objectContaining({edit:expect.objectContaining({targets:["line"],cutters:["node"],points:[]})}));
});

it("classifies committed curve bindings by entity ID (not UI name), conservatively rejecting incomplete graphs",()=>{
 const frame={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
 const view:KernelReadProjectionV2={documentId:"d",revision:2,caches:[],unavailable:[],undoDepth:2,redoDepth:0,
   curveCaches:["rail","other"].map(entityId=>({entityId,placement:frame,representation:"line",positions:[[0,0,0],[8,0,0]]}))};
 const graph:Extract<NonNullable<KernelReadProjectionV2["documentGraph"]>,{status:"ready"}>={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],
   layers:[{id:"layer-1",parent:null,name:"other",material:null,color:[0,0,0,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}],materials:[],groups:[],definitions:[],instances:[],definitionViews:[],
   objects:[{id:"row",entityId:"rail",name:"other",mode:"normal",owner:{kind:"model"},material:null,material_source:"layer",layer:"layer-1"}]};
 expect(classifyOffsetSourceV2({...view,documentGraph:graph},"rail")).toBe("bound");
 expect(classifyOffsetSourceV2({...view,documentGraph:graph},"other")).toBe("loose");
 expect(classifyOffsetSourceV2(view,"rail")).toBe("loose");expect(classifyOffsetSourceV2(view,"missing")).toBe("unknown");
 expect(classifyOffsetSourceV2({...view,documentGraph:{...graph,sourceOmissions:[{type_code:1,byte_length:8}]}},"other")).toBe("unknown");
 expect(classifyOffsetSourceV2({...view,documentGraph:{status:"unavailable",code:"budget"}},"other")).toBe("unknown");
 const nurbs:KernelReadProjectionV2={...view,documentGraph:graph,curveCaches:["rail","other"].map(entityId=>({
   entityId,placement:frame,representation:"nurbs_polyline",positions:[[0,0,0],[6,0,0],[6,4,0]],
 }))};
 expect(classifyOffsetSourceV2(nurbs,"rail")).toBe("bound");
 expect(classifyOffsetSourceV2(nurbs,"other")).toBe("loose");
 expect(classifyOffsetSourceV2({...nurbs,curveCaches:[]},"rail")).toBe("unknown");
});

import * as THREE from "three";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {createM2WorkbenchV2} from "./m2WorkbenchV2";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";
import type {KernelRenderCacheV2} from "./kernelReadProjectionV2";
it("keeps genuine native proof order and renders the second cutter group while respecting Ctrl removal",async()=>{
  const lease={documentId:"booleans",revision:3};
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const caches:KernelRenderCacheV2[]=["wall","cut1","cut2","discard"].map(bodyId=>({bodyId,placement,
    positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["f"],edgeSegmentIds:["e"]}));
  const view:KernelReadProjectionV2={...lease,caches,unavailable:[],undoDepth:3,redoDepth:0};
  const binding=bindKernelViewportV2(view,()=>lease),picks=createExactInteractionSelectionV2();
  const selection=picks.get,execute=vi.fn(async()=>({kind:"published"})),stageBoolean=vi.fn(()=>true),setPicking=vi.fn();
  const scene=new THREE.Scene(),display=new KernelReadDisplay();scene.add(display.group);display.sync(undefined,view);
  const resting=display.renderSurface("cut1")!.material;
  const unsub=picks.subscribe(()=>{
    const s=selection();display.setExactSelectionV2(s.view,s.body?.pick,s.group,s.body?.intent);
  });
  const native=caches.map(c=>binding.resolveBody(c)!);
  const common={current:()=>lease,clear:picks.clear,mint:()=>"new",report:vi.fn(),session:()=>null,setSession:vi.fn(),paint:vi.fn(),peek:async()=>undefined,execute};
  const tool=orderedWorkbenchV2({...common,selection,published:()=>view,binding:()=>binding,blocked:()=>false,
    publishBooleanPicks(v,bodies){picks.marquee(v,{bodies,curves:[]},"replace");return true;},
    makeExtra:(selected,setBooleanSelection)=>createM2WorkbenchV2({...common,selected,setBooleanSelection,stageBoolean},()=>view,setPicking)});
  try{
    tool.start("BooleanDifference","","m",placement);expect(tool.managesSelection()).toBe(true);
    tool.pickBody(native[0]);await tool.finish();
    tool.pickBody(native[1]);tool.marquee({bodies:[native[2],native[3]],curves:[]},"add");
    expect(selection().group?.bodies).toEqual(native);
    expect(display.renderSurface("cut1")!.material).not.toBe(resting);
    // A clone cannot forge a receipt to select or remove a native resident.
    tool.marquee({bodies:[{...native[1]}],curves:[]},"remove");
    expect(selection().group?.bodies).toEqual(native);
    tool.marquee({bodies:[native[3]],curves:[]},"remove");
    expect(selection().group?.bodies).toEqual(native.slice(0,3));
    expect(display.renderSurface("discard")!.material).toBe(resting);
    await tool.finish();
    expect(stageBoolean).toHaveBeenCalledWith(expect.objectContaining({command:{
      type:"boolean_sets",operation:"difference",targets:["wall"],tools:["cut1","cut2"]}}));
    expect(execute).not.toHaveBeenCalled();expect(tool.managesSelection()).toBe(false);
  }finally{unsub();display.dispose();}
});
