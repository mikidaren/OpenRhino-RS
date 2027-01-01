import {setNativeTomoAiInspectionLayer} from "./nativeTomoAiInspectionV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export type ExactDocumentGraphV2=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
export type ExactDocumentLayerV2=ExactDocumentGraphV2["layers"][number];
export type ExactDocumentEditV2=Readonly<{
  kind:"initialize"|"attach"|"layer"|"properties"|"bind_and_set_mode"|"bind_and_group"|"bind_and_block"|"bind_and_color_layer"|"group"|"block"|"remove"|"create_material"|"paint";
  edit:unknown;
}>;
export type ExactDocumentEditCommandV2=Readonly<{type:"document_edit";edit:ExactDocumentEditV2}>;
export type ExactDocumentEditResultV2=
  | {kind:"published"|"unchanged"|"closed";revision:number}
  | {kind:"rejected";code?:string;message?:string}
  | {kind:"quarantined";revision:number};
export type ExactDocumentEditHostV2={
  view:()=>KernelReadProjectionV2|undefined;
  owner:()=>{execute:(lease:ExactAuthoringLeaseV2,command:ExactDocumentEditCommandV2)=>Promise<ExactDocumentEditResultV2>}|undefined;
  session?:()=>object;
  mint?:()=>string;
};
const fold=(value:string)=>value.trim().toLowerCase();
const uuid=/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
const refuse=(message:string):ExactDocumentEditResultV2=>({kind:"rejected",message});
type Context=Readonly<{graph:ExactDocumentGraphV2;objectIds:readonly string[]}>;

// Plan the canonical metre graph and root bindings before submitting an edit.
const newLayer=(id:string,name:string):ExactDocumentLayerV2=>({
  id,name,parent:null,material:null,color:[187,199,218,0],plot_color:[0,0,0,0],
  plot_weight_mm:0,visible:true,locked:false,expanded:true,
});
export function planExactDocumentEditV2(view:KernelReadProjectionV2,selected:readonly string[],
    requestedNames:readonly string[]=[],mint:()=>string=()=>crypto.randomUUID()): (Context&{setup:readonly ExactDocumentEditV2[]})|undefined {
  const old=view.documentGraph;
  if(old?.status==="unavailable"||requestedNames.length>32||new Set(selected).size!==selected.length)return;
  const setup:ExactDocumentEditV2[]=[];
  const taken=new Set(old?.status==="ready"
    ?[...old.layers,...old.materials,...old.groups,...old.definitions,...old.instances,...old.objects].map(r=>r.id):[]);
  const nextId=()=>{
    const value=mint();
    if(!uuid.test(value)||value==="00000000-0000-0000-0000-000000000000"||taken.has(value))throw Error("Invalid document row identity.");
    taken.add(value);
    return value;
  };
  try{
    let graph:ExactDocumentGraphV2;
    if(old?.status==="ready")graph=old;
    else{
      const layer=newLayer(nextId(),"Default");
      graph={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[layer],
        materials:[],groups:[],definitions:[],objects:[],instances:[],definitionViews:[]};
      setup.push({kind:"initialize",edit:layer});
    }
    const defaultLayer=graph.layers.find(l=>fold(l.name)==="default")??graph.layers.find(l=>l.parent===null&&l.visible&&!l.locked);
    const wanted=new Map<string,string>();
    for(const raw of requestedNames){
      const name=raw.trim();
      if(!name||name.length>128||/[\u0000-\u001f\u007f]/.test(name))return;
      if(!graph.layers.some(l=>l.id===name||fold(l.name)===fold(name)))wanted.set(fold(name),name);
    }
    if(wanted.size){
      const additional=[...wanted.values()].map(name=>newLayer(nextId(),name));
      graph={...graph,layers:[...graph.layers,...additional]};
      setup.push({kind:"layer",edit:additional.map(layer=>({kind:"create",layer}))});
    }
    const available=new Set([...view.caches.map(c=>c.bodyId),...(view.curveCaches??[]).map(c=>c.entityId),...(view.pointCaches??[]).map(c=>c.entityId)]);
    const rowsByEntity=new Map(graph.objects.filter(x=>x.owner.kind==="model").map(x=>[x.entityId,x]));
    const roots=new Set(graph.instances.filter(x=>x.owner.kind==="model").map(x=>x.id));
    const added:ExactDocumentGraphV2["objects"][number][]=[];
    const objectIds:string[]=[];
    for(const entityId of selected){
      const existing=rowsByEntity.get(entityId);
      if(existing){objectIds.push(existing.id);continue;}
      if(roots.has(entityId)){objectIds.push(entityId);continue;}
      if(!available.has(entityId)||!defaultLayer||!defaultLayer.visible||defaultLayer.locked)return;
      const row={id:nextId(),name:"",owner:{kind:"model" as const},mode:"normal" as const,layer:defaultLayer.id,
        material:null,material_source:"layer" as const,entityId};
      added.push(row);
      objectIds.push(row.id);
    }
    if(added.length){
      graph={...graph,objects:[...graph.objects,...added]};
      setup.push({kind:"attach",edit:added.map(({entityId,...r})=>({...r,geometry:{kind:"session_entity",id:entityId}}))});
    }
    return {setup,graph,objectIds};
  }catch{return;}
}

function bindAndSetModeEdit(setup:readonly ExactDocumentEditV2[], requested:ExactDocumentEditV2):ExactDocumentEditV2|undefined {
  if(requested.kind!=="properties"||!Array.isArray(requested.edit)||
    setup.some(step=>step.kind!=="initialize"&&step.kind!=="attach"))return;
  const attachments=setup.find(step=>step.kind==="attach");
  if(!attachments)return;
  const edits=requested.edit,first=edits[0];
  const hide=first?.type==="set_visibility"&&first.visible===false;
  const lock=first?.type==="set_locked"&&first.locked===true;
  if((!hide&&!lock)||!edits.every(edit=>typeof edit?.target==="string"&&
    (hide?edit.type==="set_visibility"&&edit.visible===false:edit.type==="set_locked"&&edit.locked===true)))return;
  return {kind:"bind_and_set_mode",edit:{
    initialize:setup.find(step=>step.kind==="initialize")?.edit,
    attachments:attachments.edit,targets:edits.map(edit=>edit.target),mode:hide?"hidden":"locked",
  }};
}

function bindAndGroupEdit(setup:readonly ExactDocumentEditV2[], requested:ExactDocumentEditV2):ExactDocumentEditV2|undefined {
  if(requested.kind!=="group"||setup.some(step=>step.kind!=="initialize"&&step.kind!=="attach"))return;
  const attachments=setup.find(step=>step.kind==="attach");
  const edit=requested.edit as {op?:string;id?:string;name?:string;members?:readonly string[]}|undefined;
  if(!attachments||edit?.op!=="group")return;
  const {id,name,members}=edit;
  return {kind:"bind_and_group",edit:{
    initialize:setup.find(step=>step.kind==="initialize")?.edit,
    attachments:attachments.edit,group:{id,name,members},
  }};
}

/** Block creation on a loose selected root must bind and consume that root
 * in one native edit, not publish Initialize/Attach history before it. */
function bindAndBlockEdit(setup:readonly ExactDocumentEditV2[],requested:ExactDocumentEditV2):ExactDocumentEditV2|undefined {
  if(requested.kind!=="block"||setup.some(step=>step.kind!=="initialize"&&step.kind!=="attach"))return;
  const attachments=setup.find(step=>step.kind==="attach");
  const block=requested.edit as {operation?:string}|undefined;
  if(!attachments||!(block?.operation==="define_with_initial_instance"||block?.operation==="define_at_base_with_initial_instance"))return;
  return {kind:"bind_and_block",edit:{
    initialize:setup.find(step=>step.kind==="initialize")?.edit,
    attachments:attachments.edit,block:requested.edit,
  }};
}

export async function runExactDocumentEditV2(
  host:ExactDocumentEditHostV2,start:KernelReadProjectionV2,selected:readonly string[],requestedNames:readonly string[],
  prepare:(context:Context)=>{edit:ExactDocumentEditV2}|{error:string},
  setupPolicy:"allow"|"forbid"="allow",
):Promise<ExactDocumentEditResultV2> {
  const owner=host.owner(),session=host.session?.();
  const live=()=>host.owner()===owner&&host.session?.()===session;
  if(!owner||host.view()!==start)return refuse("The exact document or selection is no longer current.");
  const plan=planExactDocumentEditV2(start,selected,requestedNames,host.mint);
  if(!plan)return refuse("The exact document graph or selected objects are not writable.");
  const prepared=prepare(plan);
  if("error" in prepared)return refuse(prepared.error);
  const block=bindAndBlockEdit(plan.setup,prepared.edit);
  if(setupPolicy==="forbid"&&plan.setup.length&&!block)
    return refuse("An authored native document, layer and selected object rows are required. No state changed.");
  const atomic=block??bindAndGroupEdit(plan.setup,prepared.edit)??bindAndSetModeEdit(plan.setup,prepared.edit);
  if(atomic){
    if(!live()||host.view()!==start)return refuse("The exact document changed before the edit.");
    return owner.execute({documentId:start.documentId,revision:start.revision},{type:"document_edit",edit:atomic});
  }
  let view=start;
  for(const edit of plan.setup){
    if(!live()||host.view()!==view)return refuse("The exact document changed during setup.");
    const result=await owner.execute({documentId:view.documentId,revision:view.revision},{type:"document_edit",edit});
    if(result.kind!=="published")return result;
    const after=host.view();
    if(!live()||after?.documentId!==start.documentId||after.revision!==result.revision||after.documentGraph?.status!=="ready")
      return refuse("The exact document changed during setup. No requested edit was sent.");
    view=after;
  }
  if(!live()||host.view()!==view)return refuse("The exact document changed before the edit.");
  if(plan.setup.length){
    const actual=view.documentGraph;
    const actualLayers=new Map(actual?.status==="ready"?actual.layers.map(r=>[r.id,r]):[]);
    const actualRows=new Map(actual?.status==="ready"?actual.objects.map(r=>[r.id,r]):[]);
    if(actual?.status!=="ready"||actual.layers.length!==plan.graph.layers.length||
        plan.graph.layers.some(expected=>actualLayers.get(expected.id)?.name!==expected.name)||
        plan.graph.objects.some(expected=>{const row=actualRows.get(expected.id);return !row||row.entityId!==expected.entityId||row.layer!==expected.layer;}))
      return refuse("Rust did not publish the planned document attachments. No requested edit was sent.");
  }
  return owner.execute({documentId:view.documentId,revision:view.revision},{type:"document_edit",edit:prepared.edit});
}

export type ExactLayerPanelActionV2=
  | {kind:"add";name:string;color:readonly [number,number,number]}
  | {kind:"visibility"|"lock";name:string;value:boolean}
  | {kind:"color";name:string;color:readonly [number,number,number];shell?:Readonly<{visible:boolean;locked:boolean}>}
  | {kind:"delete";name:string;activeLayer:string;legacyLayer:boolean}
  | {kind:"show_all"|"unlock_all"};
/** A graphless native document's roots are displayed on implicit Default.
 * Author that actual layer and its unbound roots in the same color edit;
 * existing rows (including object overrides) are never rewritten. */
function prepareLayerColor(view:KernelReadProjectionV2,action:Extract<ExactLayerPanelActionV2,{kind:"color"}>,
  mint:()=>string):{edit:ExactDocumentEditV2}|{error:string}{
  if(action.color.length!==3||action.color.some(v=>!Number.isInteger(v)||v<0||v>255))return {error:"Invalid layer color."};
  const graph=view.documentGraph;
  if(graph?.status==="unavailable")return {error:"The native layer graph is unavailable."};
  const layers=graph?.layers??[],matches=layers.filter(l=>fold(l.name)===fold(action.name));
  const implicitDefault=fold(action.name)==="default";
  if(matches.length>1||(!matches.length&&!implicitDefault&&!action.shell))return {error:"The layer name is ambiguous or missing."};
  const name=action.name.trim();
  if(!name||name.length>128||/[\u0000-\u001f\u007f]/.test(name))return {error:"Invalid layer name."};
  const taken=new Set(graph?[...graph.layers,...graph.materials,...graph.groups,...graph.definitions,...graph.instances,...graph.objects].map(row=>row.id):[]);
  const nextId=()=>{
    const id=mint();
    if(!uuid.test(id)||id==="00000000-0000-0000-0000-000000000000"||taken.has(id))throw Error("Invalid document row identity.");
    taken.add(id);return id;
  };
  try{
    const assigned=new Set(graph?.objects.filter(row=>row.owner.kind==="model").map(row=>row.entityId));
    const needsBinding=implicitDefault||!matches.length;
    const loose=needsBinding?[...new Set([...view.caches.map(row=>row.bodyId),...(view.curveCaches??[]).map(row=>row.entityId),
      ...(view.pointCaches??[]).map(row=>row.entityId),...(view.unavailable??[]).map(row=>row.entityId)])].filter(id=>!assigned.has(id)):[];
    const defaultLayer=layers.find(l=>fold(l.name)==="default");
    const provision=!defaultLayer&&(!graph||implicitDefault||loose.length)?newLayer(nextId(),"Default"):undefined;
    const newLayerRow=!implicitDefault&&!matches.length?
      {...newLayer(nextId(),name),visible:action.shell!.visible,locked:action.shell!.locked}:undefined;
    const layer=matches[0]??(implicitDefault?provision:newLayerRow)!;
    if(provision||newLayerRow||loose.length){
      const attachments=loose.map(id=>({id:nextId(),name:"",owner:{kind:"model"},mode:"normal",layer:(defaultLayer??provision)!.id,
        material:null,material_source:"layer",geometry:{kind:"session_entity",id}}));
      return {edit:{kind:"bind_and_color_layer",edit:{provision:provision??null,new_layer:newLayerRow??null,attachments,id:layer.id,color:action.color}}};
    }
    if(action.color.every((v,i)=>v===layer.color[i]))return {error:"Layer color is already set."};
    return {edit:{kind:"layer",edit:[{kind:"set_appearance",id:layer.id,color:[...action.color,layer.color[3]],
      plot_color:layer.plot_color,plot_weight_mm:layer.plot_weight_mm,expanded:layer.expanded}]}};
  }catch{return {error:"Could not reserve the native layer or object identities."};}
}

export function applyExactLayerPanelActionV2(host:ExactDocumentEditHostV2,action:ExactLayerPanelActionV2,
    log:(kind:"info"|"result"|"error",message:string)=>void, selectCurrent?:(name:string)=>void):boolean {
  const view=host.view();
  if(!view)return false;
  if((action.kind==="visibility"||action.kind==="show_all")&&setNativeTomoAiInspectionLayer(view,"name" in action?action.name:undefined)){
    log("info","Layer visibility changed for this TOMOAI review view only.");return true;
  }
  const direct=action.kind==="color"||action.kind==="delete";
  if(action.kind==="color"){
    const owner=host.owner(),session=host.session?.();
    if(!owner){log("error","Layer: exact document is not writable.");return true;}
    const prepared=prepareLayerColor(view,action,host.mint??(()=>crypto.randomUUID()));
    if("error" in prepared){log("error","Layer: "+prepared.error);return true;}
    if(host.owner()!==owner||host.session?.()!==session||host.view()!==view){
      log("error","Layer: the exact document changed before the edit.");return true;
    }
    void owner.execute({documentId:view.documentId,revision:view.revision},{type:"document_edit",edit:prepared.edit}).then(result=>{
      if(result.kind==="published"||result.kind==="unchanged")log("result","Updated the exact document layer.");
      else log("error","Layer: "+(result.kind==="rejected"?(result.message??result.code):"native edit not confirmed."));
    }).catch(()=>log("error","Layer: native color edit could not be confirmed."));
    return true;
  }
  if(!host.owner()){
    if(direct){log("error","Layer: exact document is not writable.");return true;}
    return false;
  }
  if(direct&&view.documentGraph?.status!=="ready"){
    log("error","Layer: an authored native layer graph is required.");return true;
  }
  const available=!direct&&"name" in action&&action.kind!=="add"?[action.name]:[];
  void runExactDocumentEditV2(host,view,[],available,({graph})=>{
    if(action.kind==="add"){
      if(graph.layers.some(l=>fold(l.name)===fold(action.name)))return {error:"This layer already exists."};
      const name=action.name.trim();
      if(!name||name.length>128||/[\u0000-\u001f\u007f]/.test(name))return {error:"Invalid layer name."};
      const layer={...newLayer((host.mint??(()=>crypto.randomUUID()))(),name),color:[...action.color,0]};
      return {edit:{kind:"layer",edit:[{kind:"create",layer}]}};
    }
    const match="name" in action?graph.layers.filter(l=>fold(l.name)===fold(action.name)):graph.layers;
    if("name" in action&&match.length!==1)return {error:"The layer name is ambiguous or missing."};
    if(action.kind==="delete"){
      const layer=match[0]!;
      if(fold(layer.name)==="default"||fold(layer.name)===fold(action.activeLayer)||graph.layers.length<=1)
        return {error:"Default, current and last layers cannot be deleted."};
      if(graph.layers.some(l=>l.parent===layer.id)||graph.objects.some(o=>o.layer===layer.id)||graph.instances.some(i=>i.layer===layer.id))
        return {error:"Layer still has child layers or referenced objects/instances. No objects were moved or deleted."};
      if(action.legacyLayer)return {error:"This layer is also retained by project metadata. Deleting that layer is not supported yet."};
      return {edit:{kind:"layer",edit:[{kind:"delete",id:layer.id}]}};
    }
    const visible=action.kind==="visibility"||action.kind==="show_all";
    const value="value" in action?action.value:visible;
    const edits=match.filter(l=>visible?l.visible!==value:l.locked!==value).map(({id})=>
      visible?{kind:"set_visibility",id,visible:value}:{kind:"set_locked",id,locked:value});
    return edits.length?{edit:{kind:"layer",edit:edits}}:{error:"Layer state is already set."};
  }).then(result=>{
    if(result.kind==="published"||result.kind==="unchanged"){
      if(action.kind==="add"&&host.view()?.documentId===view.documentId)selectCurrent?.(action.name);
      log("result","Updated the exact document layer.");
    }else log("error","Layer: "+(result.kind==="rejected"?(result.message??result.code):"native edit not confirmed."));
  });
  return true;
}
