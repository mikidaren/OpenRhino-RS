import * as THREE from "three";
import {describe,expect,it,vi} from "vitest";
import {applyStageDelta,createNativeTomoAiStageProjector,type StageKey} from "./nativeTomoAiStageProjectionV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
import {applyExactLayerPanelActionV2} from "./exactDocumentEditV2";
import {applyNativeTomoAiInspectionVisibility,closeNativeTomoAiInspection,nativeTomoAiSourceMatchesV2,openNativeTomoAiInspection,readNativeTomoAiInspection} from "./nativeTomoAiInspectionV2";
import {createNativeTomoAiStageDisplayV2} from "../viewport/nativeTomoAiStageDisplayV2";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";

const source={documentId:"live",revision:37};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body=(entityId:string)=>({entityId,display:{kind:"body",status:"ready",placement,
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  triangleFaceIds:["f"],edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}});
const transform=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
const style={layer:"layer",material:null,material_source:"layer"};
const instance=(id:string,x:number)=>({
  id,name:id,owner:{kind:"model"},mode:"normal",definition:"def",native_transform:transform(x),metre_transform:transform(x),...style,
});
const read=(count:number,revision:number,move=false)=>({
  protocolVersion:2,ok:true,documentId:"tomoai-isolated-progress",revision,
  result:{op:"read",undoDepth:2,redoDepth:0,views:[],documentGraph:{
    status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],materials:[],
    groups:[{id:"floor02",name:"Floor 02",members:["root-"+(count-1)]}],
    layers:[{id:"layer",name:"Walls",parent:null,material:null,color:[1,2,3,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}],
    definitions:[{id:"def",name:"Block",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    objects:[{id:"member",name:"Post",owner:{kind:"definition",id:"def"},mode:"definition_member",entityId:"post",...style}],
    instances:Array.from({length:count},(_,i)=>instance("root-"+i,i*2+(move&&i===0?.5:0))),
    definitionViews:[{objectId:"member",definitionId:"def",view:body("post")}],
  }},
});
const key=(sequence:number):StageKey=>({source,sequence,runId:"run",previewSha256:"a".repeat(64)});
const packet=(sequence:number,count:number,move=false,pending=true)=>({
  ...key(sequence),schema:"tomoai.staged-native-viewport/1",projectWriteAuthorized:false,checkpointSha256:sequence.toString(16).padStart(64,"0"),
  revision:sequence,viewport:{read:read(count,sequence,move),pendingGroupId:pending?"floor02":null},
});

describe("isolated native TOMOAI stage presentation",()=>{
  it("names Added, Modified, Pending and the prior exact placement from stable native root IDs",()=>{
    const project=createNativeTomoAiStageProjector();
    const first=applyStageDelta(undefined,project(key(1),null,packet(1,4))!)!;
    const second=applyStageDelta(first,project(key(2),1,packet(2,5,true))!)!;
    const v=(type:string)=>second.nativeStage.fragments.get(type+":0")?.graph?.instances;
    expect(v("pending")?.map(x=>x.id)).toEqual(["root-4"]);
    expect(v("modified")?.map(x=>[x.id,x.metre_transform[0][3]])).toEqual([["root-0",.5]]);
    expect(v("before")?.map(x=>[x.id,x.metre_transform[0][3]])).toEqual([["root-0",0]]);
    expect(v("added")?.map(x=>x.id)).toEqual(["root-1","root-2","root-3"]);
    expect(first.lease).toEqual(source);
    expect(first.nativeStage.fragments.get("pending:0")?.graph?.instances[0]?.id).toBe("root-3");
  });

  it("delivers new root slices without replacing 1,024 earlier authored occurrences",()=>{
    const project=createNativeTomoAiStageProjector();
    const one=applyStageDelta(undefined,project(key(1),null,packet(1,1024,false,false))!)!;
    const delta=project(key(2),1,packet(2,1032,false,true))!;
    expect(delta.baseSequence).toBe(1);
    expect(delta.upsert.map(f=>[f.key,f.graph?.instances.length])).toEqual([["added:8",7],["pending:0",1]]);
    const two=applyStageDelta(one,delta)!;
    expect(two.nativeStage.fragments.get("added:0")).toBe(one.nativeStage.fragments.get("added:0"));
    expect(two.nativeStage.fragments.size).toBe(10);
    expect(applyStageDelta(undefined,delta)).toBeUndefined();
  });

  it("publishes native sparse row changes only against the exact detached base",()=>{
    const project=createNativeTomoAiStageProjector();
    const settled=packet(1,1024,false,false);
    const first=applyStageDelta(undefined,project(key(1),null,settled)!)!;
    const next=packet(2,1025,false,false);
    const graph=next.viewport.read.result.documentGraph;
    const last=graph.instances[1024];
    const {views:_views,documentGraph:_graph,...readMeta}=next.viewport.read.result;
    const {instances:_instances,layers:_layers,materials:_materials,groups:_groups,definitions:_definitions,
      objects:_objects,definitionViews:_definitionViews,...meta}=graph;
    const packetDelta={...next,viewport:{...next.viewport,
      read:{...next.viewport.read,result:{...readMeta,views:null,documentGraph:meta}},
      graphDelta:{baseSequence:1,tables:{instances:{upsert:[last],removed:[]},
        groups:{upsert:graph.groups,removed:[]}}},
    }};
    expect(project(key(2),null,packetDelta)).toBeUndefined();
    expect(JSON.stringify(packetDelta).length).toBeLessThan(JSON.stringify(settled).length/100);
    const delta=project(key(2),1,packetDelta)!;
    expect(delta.upsert.map(f=>[f.key,f.graph?.instances[0].id])).toEqual([["added:8","root-1024"]]);
    expect(applyStageDelta(first,delta)?.nativeStage.fragments.get("added:0")).toBe(first.nativeStage.fragments.get("added:0"));
  });

  it("renders real batched native positions non-pickably, keeps unaffected GPU chunks and never changes camera or model history",async()=>{
    const projectedRead=read(3,source.revision);
    const view=projectKernelReadReplyV2({...projectedRead,...source},source)!;
    const committed=new KernelReadDisplay();committed.sync(undefined,view);
    const project=createNativeTomoAiStageProjector();
    const one=applyStageDelta(undefined,project(key(1),null,packet(1,128,false,false))!)!;
    const two=applyStageDelta(one,project(key(2),1,packet(2,140,false,true))!)!;
    const queue=new Map<number,FrameRequestCallback>();let idx=0;
    const flush=()=>{while(queue.size){const [n,cb]=queue.entries().next().value!;queue.delete(n);cb(1);}};
    const invalidated=vi.fn(),rendered=vi.fn();
    const stage=createNativeTomoAiStageDisplayV2(committed.group,invalidated,cb=>{queue.set(++idx,cb);return idx;},n=>{queue.delete(n);});
    const camera=new THREE.PerspectiveCamera(55,1,.1,10_000);camera.position.set(2,4,9);camera.updateMatrixWorld(true);
    const pose=camera.matrixWorld.clone();
    stage.sync({...one,rendered});flush();
    const group=committed.group.getObjectByName("exact-native-agent-progress")!;
    const slice=group.getObjectByName("agent-stage:added:0")!;
    let instanced:THREE.InstancedMesh|undefined;
    slice.traverse(o=>{if(o instanceof THREE.InstancedMesh)instanced=o;});
    expect(instanced?.count).toBe(128);
    const matrix=instanced?.instanceMatrix;
    (instanced?.onAfterRender as Function)({getRenderTarget:()=>null});await Promise.resolve();
    expect(rendered).toHaveBeenCalledOnce();
    stage.sync(two);flush();
    expect(group.getObjectByName("agent-stage:added:0")).toBe(slice);
    expect(instanced?.instanceMatrix).toBe(matrix);
    expect(captureRay(group)).toEqual([]);
    expect(camera.matrixWorld.equals(pose)).toBe(true);
    expect(view.undoDepth).toBe(2);expect(view.documentGraph?.status).toBe("ready");
    expect(invalidated).toHaveBeenCalled();
    stage.dispose();committed.dispose();
    expect(group.parent).toBeNull();
  });

  it("only applies detached read packets pinned to the live run, exact sequence and native phase",()=>{
    const project=createNativeTomoAiStageProjector();
    const stale=packet(1,5);stale.source={...source,revision:36};
    expect(project(key(1),null,stale)).toBeUndefined();
    expect(project(key(1),null,{...packet(1,5),projectWriteAuthorized:true})).toBeUndefined();
    expect(project(key(1),null,packet(1,5))).toBeDefined();
  });

  it("does not confuse project inspection selection or transient eye controls with a model edit",()=>{
    const view=projectKernelReadReplyV2({...read(3,source.revision),...source},source)!;
    const append={...source,selectionIds:["root-0"]},selected={...append,selectionVersion:2,planeVersion:8};
    expect(nativeTomoAiSourceMatchesV2(append,view,()=>["root-1"])).toBe(true);
    expect(nativeTomoAiSourceMatchesV2(selected,view,()=>["root-0"])).toBe(true);
    expect(nativeTomoAiSourceMatchesV2(selected,view,()=>["root-1"])).toBe(false);
    expect(nativeTomoAiSourceMatchesV2(append,{...view,revision:38},()=>[])).toBe(false);
    const owner=vi.fn(),log=vi.fn();
    openNativeTomoAiInspection("run",view);
    try{
      expect(applyExactLayerPanelActionV2({view:()=>view,owner,session:()=>view},{kind:"visibility",name:"Walls",value:false},log)).toBe(true);
      expect(owner).not.toHaveBeenCalled();
      expect(applyNativeTomoAiInspectionVisibility(view,undefined,readNativeTomoAiInspection())).toEqual({layers:{layer:false}});
      expect(view.documentGraph?.status==="ready"&&view.documentGraph.layers[0].visible).toBe(true);
      expect(nativeTomoAiSourceMatchesV2(append,view,()=>["root-2"])).toBe(true);
      expect(applyExactLayerPanelActionV2({view:()=>view,owner,session:()=>view},{kind:"visibility",name:"Walls",value:true},log)).toBe(true);
      expect(applyNativeTomoAiInspectionVisibility(view,undefined,readNativeTomoAiInspection())).toEqual({layers:{layer:true}});
    }finally{
      closeNativeTomoAiInspection("run");
    }
    expect(applyNativeTomoAiInspectionVisibility(view,undefined,readNativeTomoAiInspection())).toBeUndefined();
  });
});

function captureRay(group:THREE.Object3D){
  group.updateMatrixWorld(true);
  return new THREE.Raycaster(new THREE.Vector3(.2,.2,5),new THREE.Vector3(0,0,-1)).intersectObject(group,true);
}
