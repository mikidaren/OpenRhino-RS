import * as THREE from "three";
import {expect,it,vi} from "vitest";
import {readExactLayerHitsV2,selectExactLayerObjectsV2} from "./exactLayerSelectionV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";

const lease={documentId:"native-layer",revision:4};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const layer=(id:string)=>({id,name:id,parent:null,visible:true,locked:false,expanded:true,material:null,
  color:[180,180,180,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0});
function setup(grouped=false,withGraph=true){
  const geometry=projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",undoDepth:2,redoDepth:0,views:[
    {entityId:"floor",display:{kind:"body",status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
      indices:[0,1,2],edges:[[0,0,0],[1,0,0],[0,0,0],[0,1,0]],triangleFaceIds:["native-face"],edgeSegmentIds:["e1","e2"]}},
    {entityId:"line",display:{kind:"curve",status:"ready",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}},
  ]}},lease)!;
  const view:KernelReadProjectionV2=withGraph?{...geometry,documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],
    layers:[layer("Floor"),layer("Guide")],instances:[],definitions:[],definitionViews:[],materials:[],
    objects:["floor","line"].map((entityId,i)=>({id:"object-"+i,entityId,name:entityId,owner:{kind:"model" as const},mode:"normal" as const,
      layer:i===0?"Floor":"Guide",material:null,material_source:"layer" as const})),
    groups:grouped?[{id:"pair",name:"Floor with line",members:["object-0","object-1"]}]:[],
  }}:geometry;
  const picks=createExactInteractionSelectionV2(),onApplied=vi.fn();
  let now=view;
  const active=()=>lease,binding={...bindKernelViewportV2(view,active),picked:vi.fn(),curve:{readLease:active,picked:vi.fn()}};
  const scene=new THREE.Scene(),display=new KernelReadDisplay(),denied=new Set<string>(),allowed=(id:string)=>!denied.has(id);
  scene.add(display.group);display.sync(undefined,view);
  const readCandidates=vi.fn((ids:ReadonlySet<string>)=>({binding,result:readExactLayerHitsV2(display,binding,ids,allowed,allowed,allowed)}));
  const select=(ids:readonly string[])=>selectExactLayerObjectsV2(view,ids,{readCandidates,currentView:()=>now,currentLease:active,picks,onApplied});
  return {view,picks,binding,display,readCandidates,select,onApplied,denied,replace:()=>{now={...view};}};
}

it("selects the current native floor by real resident authority, never a preview id, without increasing revision or undo history",()=>{
  const s=setup();
  expect(s.select(["gh-preview::rooms::geometry::item:0"])).toBeUndefined();
  expect(s.readCandidates).not.toHaveBeenCalled();
  expect(s.select(["floor","gh-preview::rooms::geometry::item:0"])).toEqual({kind:"selected",count:1});
  expect(s.readCandidates).toHaveBeenCalledWith(new Set(["floor"]));
  expect(s.picks.get().body?.pick.bodyId).toBe("floor");
  expect(s.binding.ownsBody(s.picks.get().body!.pick)).toBe(true);
  expect(s.picks.get().view?.revision).toBe(4);
  expect(s.onApplied).toHaveBeenCalledOnce();
  s.display.dispose();
});

it("authenticates a real native curve and keeps its selection when a new layer request has a stale read",()=>{
  const s=setup();
  expect(s.select(["line"])).toEqual({kind:"selected",count:1});
  const previous=s.picks.get();
  expect(previous.curve?.entityId).toBe("line");
  expect(s.binding.ownsCurve(previous.curve!)).toBe(true);
  s.replace();
  expect(s.select(["floor"])).toEqual({kind:"unchanged"});
  expect(s.picks.get()).toBe(previous);
  s.display.dispose();
});

it("selects every eligible group member through normal group authority, never just the layer's member",()=>{
  const s=setup(true);
  expect(s.select(["floor"])).toEqual({kind:"selected",count:2});
  const previous=s.picks.get();
  expect(previous.group?.bodies.map(p=>p.bodyId)).toEqual(["floor"]);
  expect(previous.group?.curves.map(p=>p.entityId)).toEqual(["line"]);
  s.denied.add("line");
  expect(s.select(["floor"])).toEqual({kind:"unchanged"});
  expect(s.picks.get()).toBe(previous);
  s.display.dispose();
});


it("keeps ordinary native Default-layer roots selectable before a layer graph has been authored",()=>{
  const s=setup(false,false);
  expect(s.select(["line","gh-preview::x"])).toEqual({kind:"selected",count:1});
  expect(s.picks.get().curve?.entityId).toBe("line");
  expect(s.binding.ownsCurve(s.picks.get().curve!)).toBe(true);
  s.display.dispose();
});
