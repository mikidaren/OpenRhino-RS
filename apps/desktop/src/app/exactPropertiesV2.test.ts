import {describe,expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {
  exactPropertyLayerNameV2,prepareExactLayerStateV2,prepareExactPropertiesV2,startExactPropertyPostSelectV2,startExactProtectedPropertyPickV2,
} from "./exactPropertiesV2";

const color=[80,90,100,255] as const;
const layer=(id:string,name:string,parent:string|null=null,visible=true,locked=false)=>
  ({id,name,parent,visible,locked,material:null,color,plot_color:color,plot_weight_mm:0,expanded:true});
const row=(id:string,entityId:string,mode:"normal"|"hidden"|"locked"="normal",layerId="default")=>
  ({id,entityId,name:id,owner:{kind:"model" as const},mode,layer:layerId,material:null,material_source:"layer" as const});
const graph={
  status:"ready" as const,unitSystem:4,metresPerUnit:1,sourceOmissions:[],materials:[],groups:[],definitions:[],definitionViews:[],
  layers:[layer("default","Default"),layer("target","East Wing"),layer("hidden","Off",null,false),layer("child-off","Child Off","hidden"),
    layer("locked","Locked",null,true,true),layer("child-locked","Child Locked","locked")],
  objects:[row("doc-line","line"),row("doc-sheet","sheet"),row("doc-box","box"),row("doc-child-off","child-off-object","hidden","child-off"),
    row("doc-child-locked","child-locked-object","locked","child-locked"),row("doc-hidden","hidden-object","hidden"),row("doc-locked","locked-object","locked")],
  instances:[],
};
const xyz={x:2,y:3,z:4};
const placement={origin:xyz,x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}};
const body={bodyId:"hidden-object",placement,indices:[0,1,2],positions:[[0,0,0],[2,0,0],[0,2,0]] as const,
  normals:[[0,0,1],[0,0,1],[0,0,1]] as const,edges:[[0,0,0],[2,0,0]] as const,triangleFaceIds:["face"],edgeSegmentIds:["edge"]};
const view:KernelReadProjectionV2={documentId:"document",revision:9,undoDepth:1,redoDepth:0,unavailable:[],documentGraph:graph,
  caches:[body],curveCaches:[{entityId:"locked-object",representation:"line",placement,positions:[[0,0,0],[2,0,0]]}]};
const change=(edit:unknown)=>({edit:{kind:"properties",edit}});
const selection={graph,selectedIds:["doc-line","doc-sheet","doc-box"]};

describe("native W2 document property plans",()=>{
  it("locks or hides a mixed whole selection in one edit using authored document IDs",()=>{
    expect(prepareExactPropertiesV2("Lock","",selection)).toEqual(change(selection.selectedIds.map(target=>({type:"set_locked",target,locked:true}))));
    expect(prepareExactPropertiesV2("Hide","",selection)).toEqual(change(selection.selectedIds.map(target=>({type:"set_visibility",target,visible:false}))));
    expect(prepareExactPropertiesV2("Lock","",{graph,selectedIds:["line","doc-sheet"]})).toHaveProperty("error");
    expect(prepareExactPropertiesV2("Hide","",{graph,selectedIds:["doc-child-locked","doc-sheet"]})).toHaveProperty("error");
  });
  it("restores object-owned flags without writing layer flags or widening selected restores",()=>{
    for(const name of ["Unlock","UnlockAll"] as const)
      expect(prepareExactPropertiesV2(name,"",{graph})).toEqual(change(["doc-child-locked","doc-locked"].map(target=>({type:"set_locked",target,locked:false}))));
    expect(prepareExactPropertiesV2("Show","",{graph})).toEqual(change(["doc-child-off","doc-hidden"].map(target=>({type:"set_visibility",target,visible:true}))));
    expect(prepareExactPropertiesV2("ShowSelected","",{graph,protectedIds:["doc-hidden"]})).toEqual(change([{type:"set_visibility",target:"doc-hidden",visible:true}]));
    expect(prepareExactPropertiesV2("UnlockSelected","",{graph,protectedIds:["doc-locked"]})).toEqual(change([{type:"set_locked",target:"doc-locked",locked:false}]));
    expect(prepareExactPropertiesV2("UnlockSelected","",{graph,protectedIds:["doc-locked","doc-child-locked"]})).toHaveProperty("error");
    expect(prepareExactPropertiesV2("ShowSelected","",{graph,selectedIds:["doc-hidden"]})).toHaveProperty("error");
  });
  it("moves to the exact named/current layer and refuses missing, hidden, locked, and no-op destinations",()=>{
    expect(exactPropertyLayerNameV2('Layer="east wing"')).toBe("east wing");
    const expected=change(selection.selectedIds.map(target=>({type:"change_layer",target,layer:"target"})));
    expect(prepareExactPropertiesV2("ChangeLayer",'Layer="east wing"',selection)).toEqual(expected);
    expect(prepareExactPropertiesV2("ChangeToCurrentLayer","",{...selection,activeLayer:"target"})).toEqual(expected);
    for(const raw of ['Layer=Typo','Layer="Child Off"','Layer="Child Locked"',"Layer=Default","Layer=East Wing"])
      expect(prepareExactPropertiesV2("ChangeLayer",raw,selection)).toHaveProperty("error");
    expect(prepareExactLayerStateV2(graph,"East Wing","visibility",false)).toEqual({edit:{kind:"layer",edit:[{kind:"set_visibility",id:"target",visible:false}]}});
    expect(prepareExactLayerStateV2(graph,"target","locked",true)).toEqual({edit:{kind:"layer",edit:[{kind:"set_locked",id:"target",locked:true}]}});
  });
});

describe("native protected selection using the real viewport receipt protocol",()=>{
  function setup(){
    let session:InteractiveSessionState|null=null,live=true;
    const report=vi.fn(),apply=vi.fn();
    const ports={current:()=>live,session:()=>session,present:(s:InteractiveSessionState|null)=>{session=s;},apply,report};
    return {ports,apply,report,expire:()=>{live=false;},read:()=>session?.protectedObjectPick};
  }
  it("presents only independently hidden native objects; selection cannot be forged or written before Enter",()=>{
    const t=setup();
    startExactProtectedPropertyPickV2("ShowSelected",view,t.ports);
    const picker=t.read()!,list=picker.preview()!.protectedObjects!;
    expect(list.curves).toHaveLength(0);
    expect(list.meshes.map(p=>p.id)).toEqual(["doc-hidden"]);
    expect(picker.preview()?.meshes?.[0].positions).toEqual([[2,3,4],[2,5,4],[0,3,4]]);
    picker.accept({...list.meshes[0]},"add");picker.finish();
    expect(t.apply).not.toHaveBeenCalled();
    picker.accept(list.meshes[0],"add");expect(t.apply).not.toHaveBeenCalled();
    t.read()!.finish();expect(t.apply).toHaveBeenCalledWith(["doc-hidden"]);
    expect(t.apply).toHaveBeenCalledOnce();expect(t.read()).toBeUndefined();
  });
  it("presents the authored locked curve and rejects a stale selection despite the same ID",()=>{
    const t=setup();
    startExactProtectedPropertyPickV2("UnlockSelected",view,t.ports);
    const p=t.read()!,list=p.preview()!.protectedObjects!;
    expect(list.meshes).toHaveLength(0);expect(list.curves.map(c=>c.id)).toEqual(["doc-locked"]);
    expect(p.preview()?.curves?.[0].points).toEqual([{x:2,y:3,z:4},{x:2,y:5,z:4}]);
    p.accept(list.curves[0],"replace");const pending=t.read()!;t.expire();pending.finish();
    expect(t.apply).not.toHaveBeenCalled();expect(pending.preview()).toBeNull();
  });
});

it("lets ordinary native picks fill a postselection lease and only sends the property command on live Enter",()=>{
  let session:InteractiveSessionState|null=null,selected=false,live=true;
  const report=vi.fn(),apply=vi.fn();
  const ports={current:()=>live,session:():InteractiveSessionState|null=>session,present:(s:InteractiveSessionState|null)=>{session=s;},
    hasSelection:()=>selected,apply,report};
  expect(startExactPropertyPostSelectV2("Hide",ports)).toBe(true);
  const waiting=ports.session()!;
  expect(waiting.exactTransformPostSelect?.()).toBe(true);
  waiting.exactDocumentFinish?.();
  expect(ports.session()).toBe(waiting);expect(apply).not.toHaveBeenCalled();
  selected=true;waiting.exactDocumentFinish?.();waiting.exactDocumentFinish?.();
  expect(ports.session()).toBeNull();expect(apply).toHaveBeenCalledOnce();
  expect(startExactPropertyPostSelectV2("Lock",ports)).toBe(true);
  live=false;ports.session()?.exactDocumentFinish?.();
  expect(apply).toHaveBeenCalledOnce();
});


it.each([257,1024])("prepares every property edit for %i authored whole objects, atomically rejecting a late invalid ID",count=>{
  const objects=Array.from({length:count},(_,i)=>row("doc-"+i,"box-"+i));
  const all={...graph,objects};const selectedIds=objects.map(o=>o.id);
  for(const name of ["Hide","Lock","ChangeLayer","ChangeToCurrentLayer"] as const){
    const result=prepareExactPropertiesV2(name,name==="ChangeLayer"?'Layer="East Wing"':"",{graph:all,selectedIds,activeLayer:"target"});
    expect(result).toMatchObject({edit:{kind:"properties",edit:expect.any(Array)}});
    if(!("edit" in result))throw Error(result.error);
    expect(result.edit.edit.map(e=>e.target)).toEqual(selectedIds);
  }
  for(const [mode,cmd,pick] of [["hidden","Show","ShowSelected"],["locked","UnlockAll","UnlockSelected"]] as const){
    const protectedGraph={...all,objects:objects.map(o=>({...o,mode}))};
    for(const command of [cmd,pick]){
      const result=prepareExactPropertiesV2(command,"",{graph:protectedGraph,protectedIds:selectedIds});
      expect(result).toMatchObject({edit:{kind:"properties",edit:expect.any(Array)}});
      if(!("edit" in result))throw Error(result.error);
      expect(result.edit.edit.map(e=>e.target)).toEqual(selectedIds);
    }
  }
  expect(prepareExactPropertiesV2("Hide","",{graph:all,selectedIds:[...selectedIds.slice(0,-1),"missing"]})).toHaveProperty("error");
  expect(prepareExactPropertiesV2("Hide","",{graph:{...all,objects:[...objects.slice(0,-1),{...objects[count-1],mode:"locked"}]},selectedIds})).toHaveProperty("error");
});

it("confirms a 1024-member protected native receipt selection without truncation",()=>{
  const count=1024,objects=Array.from({length:count},(_,i)=>row("protected-"+i,"body-"+i,"hidden"));
  const nativeFrame={...view,documentGraph:{...graph,objects},caches:objects.map(o=>({...body,bodyId:o.entityId})),curveCaches:[]};
  let session:InteractiveSessionState|null=null;const apply=vi.fn();
  const ports={current:()=>true,session:()=>session,present:(s:InteractiveSessionState|null)=>{session=s;},apply,report:vi.fn()};
  startExactProtectedPropertyPickV2("ShowSelected",nativeFrame,ports);
  const current=()=>ports.session()!.protectedObjectPick!;
  const receipts=current().preview()!.protectedObjects!.meshes;
  expect(receipts).toHaveLength(count);
  for(const receipt of receipts)current().accept(receipt,"add");
  current().finish();expect(apply).toHaveBeenCalledTimes(1);expect(apply).toHaveBeenCalledWith(objects.map(o=>o.id));
});
