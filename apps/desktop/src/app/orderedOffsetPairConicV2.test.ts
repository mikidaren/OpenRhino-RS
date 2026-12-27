import {it,expect,vi} from "vitest";
import * as THREE from "three";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelCurveRenderCacheV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {orderedWorkbenchV2} from "./orderedWorkbenchV2";
import type {OffsetPairGhostV2,OffsetPairPortV2} from "./orderedExactEditV2";
import {createWorkbenchOffsetPairPortV2} from "./useExactWorkbenchV2";
import {mountExactOutputsPreviewV2,type ExactOutputsPreviewV2} from "../viewport/exactOutputsPreviewSceneV2";
import type {InteractiveSessionState} from "../types/blueprint";

it.each([["circle",true],["arc",false]] as const)(
  "routes a %s pick through the existing BothSides preview, draw, and commit flow",async(shape,bound)=>{
    const lease={documentId:"conic-pair",revision:7};
    const chart={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    const cache=(entityId:string,r:number):KernelCurveRenderCacheV2=>({
      entityId,representation:"conic_polyline",placement:{...chart,origin:{x:r,y:0,z:0}},
      positions:[[0,0,0],[-r,r,0],[-2*r,0,0],...(shape==="circle"?[[-r,-r,0],[0,0,0]] as const:[])],
    });
    const source={id:"native-source-row",entityId:shape,name:"Profile",mode:"normal",owner:{kind:"model"},
      material:null,material_source:"layer",layer:"source-layer"} as const;
    const graph={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],
      layers:[{id:source.layer,parent:null,name:"Profile layer",material:null,color:[0,0,0,0],plot_color:[0,0,0,0],
        plot_weight_mm:0,visible:true,locked:false,expanded:true}],materials:[],groups:[],definitions:[],instances:[],
      definitionViews:[],objects:[source]} as const;
    const empty={...lease,caches:[],unavailable:[],undoDepth:7,redoDepth:0};
    const published:KernelReadProjectionV2={...empty,curveCaches:[cache(shape,5)],...(bound?{documentGraph:graph}:{})};
    const ids=["offset:1","offset:2"];
    const projection:KernelReadProjectionV2={...empty,curveCaches:[cache(ids[0],4),cache(ids[1],6)]};
    const mark=vi.fn(()=>true),commit=vi.fn(async()=>({kind:"published"}));
    const side=vi.fn<NonNullable<OffsetPairGhostV2["side"]>>(async()=>"same");
    const ghost:OffsetPairGhostV2={lease:{...lease,owner:"offset",generation:1,outputs:ids.map(id=>({id,kind:"curve"})),
      ...(bound?{boundOffset:{base:{graph,source,layer:"Profile layer",material:"layer color"},ids,objects:["row1","row2"]}}:{})},
      projection,mark,commit,side,cancel:async()=>({kind:"unchanged"})};
    // Inject at the native port boundary; use the real workbench and detached viewport painter.
    const prepare=vi.fn<OffsetPairPortV2["peek"]>(async()=>ghost);
    let overlay:ExactOutputsPreviewV2|undefined,mode:InteractiveSessionState|null=null;
    const getMode=()=>mode,report=vi.fn(),execute=vi.fn(async()=>({kind:"published"}));
    const {port}=createWorkbenchOffsetPairPortV2(()=>({current:()=>true,prepare}),v=>{overlay=v;},
      v=>{if(overlay===v)overlay=undefined;},report);
    const binding=bindKernelViewportV2(published,()=>lease);
    const pick={...lease,kind:"curve" as const,entityId:shape};
    expect(binding.mintCurveAuthority(pick,()=>true)).toBe(true);
    const tool=orderedWorkbenchV2({selection:()=>({}),published:()=>published,current:()=>lease,binding:()=>binding,
      blocked:()=>false,mint:()=>"offset",clear:vi.fn(),execute,session:getMode,setSession:s=>{mode=s;},
      paint:vi.fn(),peek:async()=>undefined,report,pairPreview:port});
    expect(tool.start("Offset","BothSides=Yes","m",chart)).toBe(true);
    expect(tool.pickCurve(pick)).toBe(true);
    expect(tool.text("Distance=1m")).toBe(true);
    const input=getMode()!.exactCurveConstruction!;
    const pointer=[7,1,0] as [number,number,number];
    expect(input.preview(pointer)).toBeNull();
    input.hover!(pointer);await tool.settled();
    expect(prepare).toHaveBeenCalledOnce();
    expect(prepare.mock.calls[0].slice(0,2)).toEqual([lease,{type:"curve_edit",edits:[{
      operation:"offset_picked",curve:shape,chart,distance:1,both_sides:true,pick:[7,1],output_prefix:"offset",
    }]}]);
    expect(overlay?.projection).toBe(projection);
    const scene=new THREE.Scene(),camera=new THREE.PerspectiveCamera();
    const dispose=mountExactOutputsPreviewV2(scene,published,overlay,()=>{});
    try {
      const lines:THREE.Line[]=[];
      scene.traverse(n=>{if(n instanceof THREE.Line)lines.push(n);});
      expect(lines.map(l=>l.geometry.attributes.position.count)).toEqual(shape==="circle"?[5,5]:[3,3]);
      expect(lines.every(l=>!(l instanceof THREE.LineSegments))).toBe(true);
      const draw=(line:THREE.Line)=>line.onAfterRender({
        getRenderTarget:()=>null,getContext:()=>({isContextLost:()=>false}),
      } as THREE.WebGLRenderer,scene,camera,line.geometry,line.material as THREE.Material,null!);
      draw(lines[0]);await Promise.resolve();expect(commit).not.toHaveBeenCalled();
      draw(lines[1]);await Promise.resolve();expect(commit).not.toHaveBeenCalled();
      if(bound)expect(report).toHaveBeenCalledWith("info",expect.stringContaining("on layer “Profile layer”"));
      input.point(pointer);await tool.settled();
      expect(side).toHaveBeenCalledWith([7,1]);expect(mark).toHaveBeenCalledWith(ids);expect(commit).toHaveBeenCalledOnce();
      expect(execute).not.toHaveBeenCalled();expect(tool.active()).toBe(false);
    } finally {dispose?.();}
  },
);
