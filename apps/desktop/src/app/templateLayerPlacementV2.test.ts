import { expect, it } from "vitest";
import type { LayerState } from "./types";
import type { KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import {
  blueprintProvisionIdentitiesV2, captureExactLayerCreationV2, layerCreationIdentitiesV2,
  matchesLayerCreationChangeV2, matchesLayerCreationProjectionV2, resolveExactBlueprintLayerV2,
} from "./exactLayerCreationV2";
import { prepareExactBlueprintBakeV2, type PublishedExactBlueprintV2 } from "../core/blueprint/exactBlueprintBakeV2";

const uuid=(n:number)=>"d616ea62-86a0-4d16-a294-"+n.toString().padStart(12,"0");
const lease={documentId:"template-layer",revision:0};
const blank:KernelReadProjectionV2={...lease,caches:[],curveCaches:[],pointCaches:[],undoDepth:0,redoDepth:0,unavailable:[]};
const owner={};
const row:LayerState={name:"Layer 02",color:[17,129,201]};
const ids=()=>{let i=0;return ()=>uuid(++i);};
const primitive={type:"line",id:"native-line",start:{x:1,y:2,z:3},end:{x:6,y:2,z:-3}};

it("wraps the first Rhino Line only after blank owner readiness, using the actual active template row",()=>{
  type State = ReturnType<Parameters<typeof captureExactLayerCreationV2>[0]>;
  let state:State={session:{},workspaceRevision:0,layerName:row.name,layerVersion:3,
    shellLayer:row,selectionVersion:0,defaultWritable:false};
  const make=()=>captureExactLayerCreationV2(()=>state,ids(),true);
  const capture=make();
  expect(capture.kind).toBe("ready");
  if(capture.kind!=="ready")throw Error(capture.reason);
  expect(capture.surfaceOutput).toBeUndefined();
  expect(capture.wrap(primitive,lease).kind).toBe("rejected");
  state={...state,owner,revision:0,phase:"pending"};
  expect(capture.current()).toBe(true);
  state={...state,owner,lease,view:blank};
  const real=capture.wrap(primitive,lease);
  expect(real).toMatchObject({kind:"ready",command:{type:"document_edit",edit:{kind:"create_on_new_layer",edit:{
    layer:{id:uuid(1),name:row.name,color:[17,129,201,0],visible:true,locked:false},object_id:uuid(2),geometry:primitive,
  }}}});
  if(real.kind!=="ready")throw Error(real.reason);
  const shape=layerCreationIdentitiesV2(real.command);
  expect(shape).toMatchObject([{layer:uuid(1),objectId:uuid(2),entityId:"native-line",kind:"line"}]);
  state={...state,shellLayer:{...row,color:[17,129,201]}};
  expect(capture.wrap(primitive,lease)).toEqual(real);
  state={...state,shellLayer:{...row,color:[17,129,202]}};
  expect(capture.current()).toBe(false);
  expect(capture.wrap(primitive,lease).kind).toBe("rejected");
  state={...state,shellLayer:row,layerName:"Layer 01",layerVersion:4};
  expect(capture.current()).toBe(false);
  expect(capture.wrap(primitive,lease).kind).toBe("rejected");
});

it("puts the selected Layer 02 metadata and two exact outputs in one native Bake payload",()=>{
  const graph={nodes:[]}, publication:PublishedExactBlueprintV2<typeof graph>={graph,evaluationRevision:1,complete:true,
    pins:[{node:"left",port:"geometry",status:"ready"},{node:"right",port:"geometry",status:"ready"}]};
  const target=resolveExactBlueprintLayerV2(blank,row.name,row,ids());
  expect(target).toMatchObject({kind:"ready",layer:{id:uuid(1),create:{name:row.name,color:[17,129,201,0]}}});
  if(target.kind!=="ready")throw Error(target.reason);
  const plan=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},lease,node=>node+"-body",target.layer);
  if(plan.kind!=="ready")throw Error(plan.reason);
  expect(plan.request).toMatchObject({outputs:[{body:"left-body"},{body:"right-body"}],
    layer:{id:uuid(1),objects:[uuid(2),uuid(3)],create:{id:uuid(1),name:row.name,color:[17,129,201,0]}}});
  const expected=blueprintProvisionIdentitiesV2(plan.request);
  expect(expected).toMatchObject([
    {layer:uuid(1),objectId:uuid(2),entityId:"left-body",kind:"blueprint_body"},
    {layer:uuid(1),objectId:uuid(3),entityId:"right-body",kind:"blueprint_body"},
  ]);
  const receipt={kind:"edited",change:{document_changed:true,upserted:["left-body","right-body"],
    removed:[],document_upserted:[uuid(2),uuid(3)],document_removed:[]}};
  expect(matchesLayerCreationChangeV2(expected!,receipt)).toBe(true);
  const graphProjection={
    status:"ready",layers:[plan.request.layer!.create!],objects:expected!.map(i=>({
      id:i.objectId,entityId:i.entityId,layer:i.layer,owner:{kind:"model"},mode:"normal",material:null,material_source:"layer",
    })),
  };
  const read={documentGraph:graphProjection,caches:[{bodyId:"left-body"},{bodyId:"right-body"}]};
  expect(matchesLayerCreationProjectionV2(expected!,read)).toBe(true);
  for(const alternate of [{name:"Default"},{color:[17,129,202,0]},{locked:true}]){
    expect(matchesLayerCreationProjectionV2(expected!,{...read,documentGraph:{...graphProjection,
      layers:[{...graphProjection.layers[0],...alternate}]}})).toBe(false);
  }
  expect(resolveExactBlueprintLayerV2(blank,"Default",{...row,name:"Default"},ids())).toEqual({kind:"ready"});
  expect(resolveExactBlueprintLayerV2(blank,row.name,{...row,layerLocked:{meshIds:[],curveIds:[]}},ids()).kind).toBe("rejected");
});

it("provisions editable Default with the body when a named native layer was created first",()=>{
  const targetLease={...lease,revision:1};
  const shell:LayerState={name:"Default",color:[137,146,157]};
  const fabrication={id:uuid(20),name:"Fabrication",parent:null,material:null,color:[32,64,128,0] as [number,number,number,number],
    plot_color:[0,0,0,0] as [number,number,number,number],plot_weight_mm:0,visible:true,locked:false,expanded:true};
  const fabricationGraph:NonNullable<KernelReadProjectionV2["documentGraph"]>={
    status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[fabrication],objects:[],instances:[],groups:[],materials:[],definitions:[],definitionViews:[],
  };
  const native={...blank,...targetLease,undoDepth:1,documentGraph:fabricationGraph};
  const target=resolveExactBlueprintLayerV2(native,shell.name,shell,ids());
  expect(target).toMatchObject({kind:"ready",layer:{id:uuid(1),create:{id:uuid(1),name:"Default",color:[137,146,157,0],
    visible:true,locked:false,parent:null}}});
  if(target.kind!=="ready"||!target.layer?.create)throw Error("Default is not staged");
  const receipt:PublishedExactBlueprintV2<{nodes:never[]}>={
    graph:{nodes:[]},evaluationRevision:3,complete:true,pins:[{node:"moved",port:"geometry",status:"ready"}],
  };
  const plan=prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},targetLease,()=>"moved-body",target.layer);
  expect(plan).toMatchObject({kind:"ready",lease:targetLease,request:{outputs:[{node:"moved",port:"geometry",body:"moved-body"}],
    layer:{id:uuid(1),create:{id:uuid(1),name:"Default"},objects:[uuid(2)]}}});
  expect(native.documentGraph.layers).toEqual([fabrication]);

  const actualDefault={...target.layer.create,id:uuid(21)};
  const current={...native,documentGraph:{...fabricationGraph,layers:[fabrication,actualDefault]}};
  const forbidden=()=>{throw Error("An existing native layer does not need a new ID");};
  expect(resolveExactBlueprintLayerV2(current,shell.name,shell,forbidden)).toEqual({
    kind:"ready",layer:{id:actualDefault.id,mintObject:forbidden},
  });
  expect(resolveExactBlueprintLayerV2(native,fabrication.name,undefined,forbidden)).toEqual({
    kind:"ready",layer:{id:fabrication.id,mintObject:forbidden},
  });
  expect(resolveExactBlueprintLayerV2(blank,shell.name,shell,forbidden)).toEqual({kind:"ready"});
  for(const mask of [{layerHidden:{meshIds:[],curveIds:[]}},{layerLocked:{meshIds:[],curveIds:[]}}]){
    expect(resolveExactBlueprintLayerV2(native,shell.name,{...shell,...mask},forbidden).kind).toBe("rejected");
  }
});
