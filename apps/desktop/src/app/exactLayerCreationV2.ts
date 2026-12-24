import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

type Command=Readonly<Record<string,unknown>>;
type Graph=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
type Layer=Graph["layers"][number];
type State=Readonly<{session:object;workspaceRevision:number;layerName:string;layerVersion:number;selectionVersion:number;
  view?:KernelReadProjectionV2;owner?:object;lease?:ExactAuthoringLeaseV2;defaultWritable:boolean;grouped?:boolean}>;
type Identity=Readonly<{layer:string;objectId:string;entityId:string;kind:"point"|"line"|"polyline"|"box"|"box_mm"}>;
type Refused=Readonly<{kind:"rejected";reason:string}>;
const refuse=(reason:string):Refused=>({kind:"rejected",reason});
const row=(value:unknown):Record<string,unknown>|undefined=>value&&typeof value==="object"&&!Array.isArray(value)?value as Record<string,unknown>:undefined;
const uuid=(value:unknown):value is string=>typeof value==="string"&&/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(value)&&value!=="00000000-0000-0000-0000-000000000000";
const fold=(name:string)=>name.trim().toLowerCase();
const sameLease=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2|undefined)=>a?.documentId===b?.documentId&&a?.revision===b?.revision;

function resolveLayer(graph:Graph,name:string):Layer|Refused {
  const matches=graph.layers.filter(l=>fold(l.name)===fold(name));
  if(matches.length!==1)return refuse("Select one unambiguous existing native layer.");
  const layer=matches[0],byId=new Map(graph.layers.map(l=>[l.id,l])),seen=new Set<string>();
  if(byId.size!==graph.layers.length)return refuse("Native layer identities are ambiguous.");
  let cursor:Layer|undefined=layer;
  while(cursor){
    if(!uuid(cursor.id)||seen.has(cursor.id)||seen.size>64)return refuse("Native layer ancestry is invalid.");
    seen.add(cursor.id);
    if(!cursor.visible||cursor.locked)return refuse("The native layer or an ancestor is hidden or locked.");
    if(cursor.parent===null)return layer;
    cursor=byId.get(cursor.parent);
  }
  return refuse("Native layer ancestry is incomplete.");
}
/** Independent geometry creation without an authored transaction must not
 * manufacture an unattached root in a document with layer ownership. This
 * gate is deliberately NOT a general editing or measurement guard. */
export function independentLayerCreationRefusalV2(view:KernelReadProjectionV2|undefined,activeOwner:boolean,lease?:ExactAuthoringLeaseV2):string|undefined {
  if(view?.documentGraph?.status==="unavailable"||(activeOwner&&(!view||!lease||view.documentId!==lease.documentId||view.revision!==lease.revision)))
    return "the current native layer graph is unavailable. No geometry changed.";
  if(view?.documentGraph?.status==="ready")return "native layer creation is not supported for this command yet. Use Point, Line, interactive Polyline, Rectangle, Polygon, or World Top Box. No geometry changed.";
}
type IndependentRead=Readonly<{view?:KernelReadProjectionV2;owner?:object;lease?:ExactAuthoringLeaseV2;phase?:string;revision?:number}>;
/** Existing primitive gestures can begin while the known-empty session opens.
 * Permit only that gesture's newly introduced pending r0 owner before its
 * first ready read; an already-existing unreadable owner is never a blank. */
export function captureIndependentLayerCreationGuardV2(read:()=>IndependentRead):()=>boolean {
  const start=read(),blank=!start.owner&&!start.view&&!start.lease;
  if(independentLayerCreationRefusalV2(start.view,!!start.owner,start.lease))return ()=>false;
  let owner=start.owner;
  return ()=>{
    const now=read();
    if(owner&&owner!==now.owner)return false;
    if(blank&&now.owner){
      owner=now.owner;
      if(!now.view&&!now.lease&&now.revision===0&&(now.phase==="new"||now.phase==="pending"))return true;
    }
    return !independentLayerCreationRefusalV2(now.view,!!now.owner,now.lease);
  };
}
export type ExactLayerCreationV2=Readonly<{kind:"ready";authored:boolean;current():boolean;
  wrap(command:Command,lease:ExactAuthoringLeaseV2):{kind:"ready";command:Command}|Refused}>;

/** A name is a chooser label, never a native layer identifier. Existing graph
 * identity, active-layer intent, owner/revision and selection are pinned. */
export function captureExactLayerCreationV2(read:()=>State,mint:()=>string=()=>crypto.randomUUID()):ExactLayerCreationV2|Refused {
  const start=read(), g=start.view?.documentGraph;
  if(start.grouped)return refuse("Exit group editing before creating a native root.");
  if(g?.status==="unavailable"||start.owner&&(!start.view||!start.lease||
      start.view.documentId!==start.lease.documentId||start.view.revision!==start.lease.revision))
    return refuse("The current native document is not readable.");
  let layer:Layer|undefined,objectId:string|undefined;
  if(g?.status==="ready"){
    if(!start.owner||!start.lease)return refuse("The native layer is not bound to a current document.");
    const target=resolveLayer(g,start.layerName);
    if("kind" in target)return target;
    layer=target;
    try{objectId=mint();}catch{return refuse("Could not reserve a new document object identity.");}
    if(!uuid(objectId)||[...g.layers,...g.objects,...g.instances,...g.groups,...g.materials,...g.definitions].some(r=>r.id===objectId))
      return refuse("Could not reserve a new document object identity.");
  }else if(start.layerName!=="Default"||!start.defaultWritable){
    return refuse("Create an editable native layer before drawing on this layer.");
  }
  const current=()=>{
    const now=read(),graph=now.view?.documentGraph;
    if(now.grouped||start.session!==now.session||start.workspaceRevision!==now.workspaceRevision||
       start.layerName!==now.layerName||start.layerVersion!==now.layerVersion)return false;
    if(layer){
      if(start.owner!==now.owner||!sameLease(start.lease,now.lease)||start.selectionVersion!==now.selectionVersion||
         !now.view||now.view.documentId!==now.lease?.documentId||now.view.revision!==now.lease?.revision||graph?.status!=="ready")return false;
      const target=resolveLayer(graph,now.layerName);
      return !("kind" in target)&&target.id===layer.id;
    }
    if(now.layerName!=="Default"||!now.defaultWritable||graph!==undefined)return false;
    if(start.owner)return start.owner===now.owner&&sameLease(start.lease,now.lease);
    // Only the existing isolated blank bootstrap may introduce an owner.
    return !now.owner?!now.view&&!now.lease:now.lease?.revision===0&&now.view?.documentId===now.lease.documentId&&now.view.revision===0;
  };
  const capture:ExactLayerCreationV2={kind:"ready",authored:!!layer,current,wrap(command:Command,lease:ExactAuthoringLeaseV2){
    if(!current()||!sameLease(read().lease,lease))return refuse("The active layer or document changed. No geometry changed.");
    if(!layer)return {kind:"ready",command};
    if(command.type!=="point"&&command.type!=="line"&&command.type!=="polyline"&&command.type!=="box")return refuse("This geometry has no supported native layer creation path.");
    return {kind:"ready",command:{type:"document_edit",edit:{kind:"create_on_layer",edit:{layer:layer.id,object_id:objectId,geometry:command}}}};
  }};
  return Object.freeze(capture);
}

/** Inspect only the native authored-layer command shape; the kernel remains
 * responsible for primitive validity and reservation. */
export function isLayerCreationCommandV2(value:unknown):boolean {
  const r=row(value);return r?.type==="document_edit"&&row(r.edit)?.kind==="create_on_layer";
}
export function layerCreationIdentityV2(value:unknown):Identity|undefined {
  if(!isLayerCreationCommandV2(value))return;
  const payload=row(row(row(value)?.edit)?.edit),geometry=row(payload?.geometry);
  const kind=geometry?.type,layer=payload?.layer,objectId=payload?.object_id,entityId=geometry?.id;
  if(!uuid(layer)||!uuid(objectId)||typeof entityId!=="string"||!entityId||
    (kind!=="point"&&kind!=="line"&&kind!=="polyline"&&kind!=="box"&&kind!=="box_mm"))return;
  return {layer,objectId,entityId,kind};
}
export function matchesLayerCreationChangeV2(identity:Identity,output:unknown):boolean {
  const r=row(output),change=row(r?.change);
  const one=(v:unknown,id:string)=>Array.isArray(v)&&v.length===1&&v[0]===id;
  const none=(v:unknown)=>Array.isArray(v)&&v.length===0;
  return r?.kind==="edited"&&change?.document_changed===true&&one(change.upserted,identity.entityId)&&
    one(change.document_upserted,identity.objectId)&&none(change.removed)&&
    (change.document_removed===undefined||none(change.document_removed));
}
export function matchesLayerCreationProjectionV2(identity:Identity,projection:unknown):boolean {
  const p=projection as KernelReadProjectionV2|undefined,g=p?.documentGraph;
  if(!p||g?.status!=="ready"||!g.layers?.some(l=>l.id===identity.layer))return false;
  const objects=g.objects?.filter(o=>o.id===identity.objectId||o.entityId===identity.entityId);
  if(objects?.length!==1)return false;
  const o=objects[0];
  return o.id===identity.objectId&&o.entityId===identity.entityId&&o.layer===identity.layer&&
    o.owner.kind==="model"&&o.mode==="normal"&&o.material===null&&o.material_source==="layer"&&
    (identity.kind==="point"?p.pointCaches?.some(c=>c.entityId===identity.entityId):
     (identity.kind==="line"||identity.kind==="polyline")?p.curveCaches?.some(c=>c.entityId===identity.entityId):p.caches?.some(c=>c.bodyId===identity.entityId))===true;
}
