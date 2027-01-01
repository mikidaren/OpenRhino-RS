import { deserializeTomo3DProject, serializeTomo3DProject } from "../core/projectIO";
import { workspaceTemplateLayers } from "./constants";
import { expect, it, vi } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import type { CurveData } from "../types/blueprint";
import { collectWorkspaceLayers, createLayerPanelActions, inspectWorkspaceLayers, quickWorkspaceLayers, reconcileNativeCurrentLayerV2, workspaceLayerObjectCounts } from "./workspaceLayers";

const model = () => {
  const mesh = {...makeBox(2,3,4,{x:0,y:0,z:0}),id:"mesh",layer:"Frame"};
  const curve: CurveData = {id:"path",kind:"Line",closed:false,layer:"Frame",points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};
  const layers = [
    {name:"Default",color:[12,34,56] as [number,number,number]},
    {name:"Frame",color:[56,34,12] as [number,number,number]},
  ];
  const scene = {layers, activeLayer:"Frame", sceneMeshes:[mesh], sceneCurves:[curve],
    hiddenMeshIds:[] as string[], hiddenCurveIds:[] as string[], lockedMeshIds:[] as string[], lockedCurveIds:[] as string[]};
  const run = {commit:vi.fn(),applyMasks:vi.fn(),refuseLayerDeletion:vi.fn(()=>false),log:vi.fn()};
  return {scene,run};
};
const actions = ({scene,run}:ReturnType<typeof model>)=>{
  const info=collectWorkspaceLayers(scene.layers,scene.sceneMeshes,scene.sceneCurves);
  return createLayerPanelActions(scene, info, inspectWorkspaceLayers(info), "en", run);
};

it("projects stored layers first, then committed discovered objects without inventing a revision",()=>{
  const {scene}=model();
  const extras={...scene.sceneMeshes[0]!,id:"loose-mesh",layer:"Referenced"};
  const info=collectWorkspaceLayers(scene.layers,[...scene.sceneMeshes,extras],scene.sceneCurves);
  expect(info.map(l=>[l.name,l.meshIds,l.curveIds])).toEqual([
    ["Default",[],[]],["Frame",["mesh"],["path"]],["Referenced",["loose-mesh"],[]],
  ]);
  expect(scene.layers.map(l=>l.name)).toEqual(["Default","Frame"]);
  const withoutDeleted=collectWorkspaceLayers(scene.layers,scene.sceneMeshes,scene.sceneCurves,undefined,new Set(["mesh"]));
  expect(workspaceLayerObjectCounts(withoutDeleted)).toEqual({Default:0,Frame:1});
});

it("does not take ownership of already-hidden members, or select a protected object",()=>{
  const m=model();
  m.scene.hiddenMeshIds.push("mesh");
  m.scene.hiddenCurveIds.push("path");
  const a=actions(m);
  a.toggleLayerVisible("Frame");
  a.selectLayerObjects("Frame");
  expect(m.run.applyMasks).not.toHaveBeenCalled();
  expect(m.run.commit).not.toHaveBeenCalled();
  m.scene.hiddenCurveIds.length=0;
  a.selectLayerObjects("Frame");
  expect(m.run.commit).toHaveBeenCalledWith({selectedMeshIds:[],selectedCurveIds:["path"]});
});

it("never selects thousands of rendered Blueprint previews as CAD layer members",()=>{
  const m=model(),layers=m.scene.layers;
  m.scene.sceneMeshes=[];
  m.scene.sceneCurves=[];
  const previews=Array.from({length:6305},(_,i)=>"gh-preview::room::geometry::item:"+i);
  const info=collectWorkspaceLayers(layers,[],[]);
  info.find(row=>row.name==="Default")!.meshIds.push(...previews); // stale display index is not authority
  createLayerPanelActions(m.scene,info,inspectWorkspaceLayers(info),"en",m.run).selectLayerObjects("Default");
  expect(m.run.commit).not.toHaveBeenCalled();
  expect(m.run.log).toHaveBeenCalledWith("info",expect.stringContaining("Selection unchanged"));
});

it("selects the authored body and curve, never the display preview, and never claims a refused write",()=>{
  const m=model(),info=collectWorkspaceLayers(m.scene.layers,m.scene.sceneMeshes,m.scene.sceneCurves);
  info.find(row=>row.name==="Frame")!.meshIds.push("gh-preview::room::geometry::item:0");
  const a=createLayerPanelActions(m.scene,info,inspectWorkspaceLayers(info),"en",m.run);
  a.selectLayerObjects("Frame");
  expect(m.run.commit).toHaveBeenCalledWith({selectedMeshIds:["mesh"],selectedCurveIds:["path"]});
  expect(m.run.log).toHaveBeenCalledWith("result",expect.stringContaining("Selected 2 "));
  m.run.log.mockClear();m.run.commit.mockReturnValueOnce(false);
  a.selectLayerObjects("Frame");
  expect(m.run.log).not.toHaveBeenCalledWith("result",expect.anything());
});

it("uses current native selection for CAD IDs, while keeping any actual committed legacy mesh and curve",()=>{
  const m=model(),info=collectWorkspaceLayers(m.scene.layers,m.scene.sceneMeshes,m.scene.sceneCurves);
  info.find(row=>row.name==="Frame")!.meshIds.push("native-body");
  const selectExact=vi.fn(()=>({kind:"selected" as const,count:1}));
  const a=createLayerPanelActions(m.scene,info,inspectWorkspaceLayers(info),"en",{...m.run,selectExact});
  a.selectLayerObjects("Frame");
  expect(selectExact).toHaveBeenCalledWith(["mesh","native-body","path"]);
  expect(m.run.commit).toHaveBeenCalledWith({selectedMeshIds:["mesh"],selectedCurveIds:["path"]});
  expect(m.run.log).toHaveBeenCalledWith("result",expect.stringContaining("Selected 3 "));
});

it("recovers the Default layer in a single editable-layer deletion and reuses original geometry",()=>{
  const m=model();
  const mesh=m.scene.sceneMeshes[0]!;
  actions(m).deleteLayer("Frame");
  const [patch]=m.run.commit.mock.calls[0]!;
  expect(m.run.commit).toHaveBeenCalledTimes(1);
  expect(patch).toMatchObject({layers:[m.scene.layers[0]],activeLayer:"Default",sceneMeshes:[{layer:"Default"}]});
  expect(patch.sceneMeshes[0].positions).toBe(mesh.positions);
  expect(mesh.layer).toBe("Frame");
  const refused=model();
  refused.run.refuseLayerDeletion.mockReturnValue(true);
  actions(refused).deleteLayer("Frame");
  expect(refused.run.commit).not.toHaveBeenCalled();
});

it("moves only named stored layers; the actual saved file preserves order and current layer", () => {
  const m = model();
  m.scene.layers.push({name:"Glass",color:[10,20,30]});
  const a = actions(m);
  expect(a.moveLayer("Default", -1)).toBe(false);
  expect(a.moveLayer("Display only", 1)).toBe(false);
  expect(m.run.commit).not.toHaveBeenCalled();
  expect(a.moveLayer("Frame", 1)).toBe(true);
  const [patch] = m.run.commit.mock.calls[0]!;
  expect(Object.keys(patch)).toEqual(["layers"]);
  const file = deserializeTomo3DProject(serializeTomo3DProject({
    name:"Test", activeLayer:m.scene.activeLayer, layers:patch.layers,
  }));
  expect(file.ok && file.project.layers.map(l=>l.name)).toEqual(["Default","Glass","Frame"]);
  expect(file.ok && file.project.activeLayer).toBe("Frame");
});

it("starts Rhino with actual six template layers while preserving SketchUp's existing defaults", () => {
  const names = (p: "rhino"|"sketchup") => workspaceTemplateLayers(p).map(layer=>layer.name);
  expect(names("rhino")).toEqual(["Default","Layer 01","Layer 02","Layer 03","Layer 04","Layer 05"]);
  expect(names("sketchup")).toEqual(["Default","Architecture","Structure","Mechanical","RhinoModel","Curves"]);
});

it("omits native layers whose parents block them from the quick current-layer chooser",()=>{
  const root={id:"root",name:"Parent",parent:null,visible:true,locked:true};
  const leaf={id:"child",name:"Child",parent:"root",visible:true,locked:false};
  const opts=[{name:"Child",color:"#ffffff",visible:true,locked:false},{name:"Loose",color:"#000000",visible:true,locked:false}];
  const view={status:"ready",layers:[root,leaf]} as unknown as NonNullable<Parameters<typeof quickWorkspaceLayers>[1]>;
  expect(quickWorkspaceLayers(opts,view)).toEqual([{...opts[0],locked:true},opts[1]]);
  expect(opts[0]?.locked).toBe(false);
});

it('gives native layer color and deletion priority over legacy arrays, including native-only names',()=>{
  const m=model(),run={...m.run,tryExactLayer:vi.fn(()=>true)};
  const info=[...collectWorkspaceLayers(m.scene.layers,m.scene.sceneMeshes,m.scene.sceneCurves),{name:'NativeOnly',color:[1,2,3] as [number,number,number],meshIds:[],curveIds:[]}];
  const a=createLayerPanelActions(m.scene,info,inspectWorkspaceLayers(info),'en',run);
  a.changeLayerColor('NativeOnly','#a1b2c3');a.deleteLayer('NativeOnly');a.deleteLayer('Frame');
  expect(run.tryExactLayer.mock.calls).toEqual([[{kind:'color',name:'NativeOnly',color:[161,178,195]}],[{kind:'delete',name:'NativeOnly',activeLayer:'Frame',legacyLayer:false}],[{kind:'delete',name:'Frame',activeLayer:'Frame',legacyLayer:true}]]);
  expect(run.commit).not.toHaveBeenCalled();expect(run.refuseLayerDeletion).not.toHaveBeenCalled();
});

it("passes an actual template row's color picker change to the native command without legacy commit",()=>{
  const m=model(),run={...m.run,tryExactLayer:vi.fn(()=>true)};
  const info=collectWorkspaceLayers(m.scene.layers,m.scene.sceneMeshes,m.scene.sceneCurves);
  const a=createLayerPanelActions(m.scene,info,inspectWorkspaceLayers(info),'en',run);
  a.changeLayerColor("Default","#2263c3");
  expect(run.tryExactLayer).toHaveBeenCalledWith({kind:"color",name:"Default",color:[34,99,195],shell:{visible:true,locked:false}});
  expect(run.commit).not.toHaveBeenCalled();
});

it("counts exact v2 bodies, curves, and points on Default when no native documentGraph is present without double-counting ready graphs",()=>{
  const layers=collectWorkspaceLayers([{name:"Default",color:[12,34,56]}],[],[]);
  const noGraph={caches:[{bodyId:"b1"}],curveCaches:[{entityId:"c1"}],pointCaches:[{entityId:"p1"}]} as unknown as Parameters<typeof workspaceLayerObjectCounts>[1];
  expect(workspaceLayerObjectCounts(layers,noGraph)).toEqual({Default:3});
  const loose=collectWorkspaceLayers([{name:"Default",color:[12,34,56]}],[],[],noGraph);
  expect(loose).toEqual([{name:"Default",color:[12,34,56],meshIds:["b1"],curveIds:["c1","p1"]}]);
  expect(workspaceLayerObjectCounts(loose,noGraph)).toEqual({Default:3});

  const readyGraph={documentGraph:{status:"ready",layers:[{id:"l1",name:"Default",color:[12,34,56],visible:true,locked:false}],objects:[{id:"o1",entityId:"b1",layer:"l1",owner:{kind:"model"}}],instances:[]},caches:[{bodyId:"b1"}],curveCaches:[],pointCaches:[]} as unknown as Parameters<typeof workspaceLayerObjectCounts>[1];
  const withGraph=collectWorkspaceLayers([{name:"Default",color:[12,34,56]}],[],[],readyGraph);
  expect(workspaceLayerObjectCounts(withGraph,readyGraph)).toEqual({Default:1});
});

it("reconciles only a vanished native-only current layer at the next revision, keeping a writable native destination",()=>{
  const shell=model().scene.layers;
  const layer=(id:string,name:string,extra:Record<string,unknown>={})=>({id,name,parent:null,color:[66,77,88],visible:true,locked:false,...extra});
  const existing=layer("existing","Envelope");
  const added=layer("added","QA-Empty");
  const blocked=layer("blocked","Blocked",{locked:true});
  const child=layer("child","Blocked-child",{parent:"blocked"});
  const view=(revision:number,layers:unknown[],documentId="doc")=>({documentId,revision,caches:[],documentGraph:{status:"ready",layers,objects:[],instances:[]}} as unknown as NonNullable<Parameters<typeof reconcileNativeCurrentLayerV2>[0]>);
  const prior=view(12,[blocked,child,existing,added]),undone=view(13,[blocked,child,existing]),redo=view(14,[blocked,child,existing,added]);
  expect(reconcileNativeCurrentLayerV2(prior,undone,shell,"QA-Empty")).toBe("Envelope");
  expect(reconcileNativeCurrentLayerV2(prior,undone,shell,"Envelope")).toBeUndefined();
  expect(reconcileNativeCurrentLayerV2(undone,redo,shell,"Envelope")).toBeUndefined();
  expect(reconcileNativeCurrentLayerV2(prior,undone,shell,"Frame")).toBeUndefined();
  expect(reconcileNativeCurrentLayerV2(prior,undone,shell,"Ghost")).toBeUndefined();
  expect(reconcileNativeCurrentLayerV2(prior,view(13,[existing],"other"),shell,"QA-Empty")).toBeUndefined();
  expect(reconcileNativeCurrentLayerV2(prior,view(12,[existing]),shell,"QA-Empty")).toBeUndefined();
  expect(reconcileNativeCurrentLayerV2(prior,{...undone,documentGraph:undefined},shell,"QA-Empty")).toBe("Default");
  expect(reconcileNativeCurrentLayerV2(prior,view(13,[blocked,child]),shell,"QA-Empty")).toBe("Default");
  // Different parent layers may have identically named children. In a
  // drawing where all remaining layers are protected, choose a real unique
  // native label, never the first (ambiguous) displayed row.
  const north=layer("north","North",{locked:true}),south=layer("south","South",{locked:true});
  const twins=[layer("north-common","Common",{parent:"north"}),layer("south-common","Common",{parent:"south"}),north,south];
  const protectedShell=shell.map(row=>({...row,layerLocked:{meshIds:[],curveIds:[]}}));
  expect(reconcileNativeCurrentLayerV2(view(12,[...twins,added]),view(13,twins),protectedShell,"QA-Empty")).toBe("North");
  expect(reconcileNativeCurrentLayerV2(view(12,[...twins,added]),view(13,twins),shell,"QA-Empty")).toBe("Default");
});
