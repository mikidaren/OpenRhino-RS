import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {LayerState} from "./types";

type Command=Readonly<Record<string,unknown>>;
type Graph=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
type Layer=Graph["layers"][number];
type ShellLayer=Readonly<LayerState>;
type State=Readonly<{session:object;workspaceRevision:number;layerName:string;layerVersion:number;selectionVersion:number;phase?:string;revision?:number;
  view?:KernelReadProjectionV2;owner?:object;lease?:ExactAuthoringLeaseV2;defaultWritable:boolean;shellLayer?:ShellLayer;grouped?:boolean}>;
const geometryKinds={point:"point",line:"curve",polyline:"curve",rectangle:"curve",circle:"curve",arc:"curve",nurbs_curve:"curve",
  box:"body",box_mm:"body",cylinder:"body",sphere:"body",cone:"body",
  torus:"body",tube:"body",truncated_cone:"body",pyramid:"body",ellipsoid:"body",paraboloid:"body",pipe_entity:"body",
  planar_srf:"body",extrude_profile:"body",loft_sections:"body",extrude_profile_options:"body",extrude_centered_curve:"body",sweep1:"body",sweep2:"body"} as const;
type GeometryKind=keyof typeof geometryKinds;
type Identity=Readonly<{layer:string;objectId:string;entityId:string;kind:GeometryKind|"blueprint_body";provision?:Layer}>;
const supported=(kind:unknown):kind is GeometryKind=>typeof kind==="string"&&Object.prototype.hasOwnProperty.call(geometryKinds,kind);
export const layerCreationDisplayKindV2=(kind:Identity["kind"])=>kind==="blueprint_body"?"body":geometryKinds[kind];
type Refused=Readonly<{kind:"rejected";reason:string}>;
const refuse=(reason:string):Refused=>({kind:"rejected",reason});
const row=(value:unknown):Record<string,unknown>|undefined=>value&&typeof value==="object"&&!Array.isArray(value)?value as Record<string,unknown>:undefined;
const uuid=(value:unknown):value is string=>typeof value==="string"&&/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(value)&&value!=="00000000-0000-0000-0000-000000000000";
const fold=(name:string)=>name.trim().toLowerCase();
const sameLease=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2|undefined)=>a?.documentId===b?.documentId&&a?.revision===b?.revision;

export function findNativeLayerV2(graph:Graph,name:string):Layer|undefined {
  const direct=graph.layers.filter(l=>l.id===name);
  if(direct.length)return direct.length===1?direct[0]:undefined;
  const exact=graph.layers.filter(l=>l.name===name);
  if(exact.length)return exact.length===1?exact[0]:undefined;
  const folded=graph.layers.filter(l=>fold(l.name)===fold(name));
  return folded.length===1?folded[0]:undefined;
}
function resolveLayer(graph:Graph,name:string):Layer|Refused {
  const found=findNativeLayerV2(graph,name);
  const matches=found?[found]:[];
  if(matches.length!==1)return refuse("Select one unambiguous existing native layer.");
  const layer=matches[0],byId=new Map(graph.layers.map(l=>[l.id,l])),seen=new Set<string>();
  if(byId.size!==graph.layers.length)return refuse("Native layer identities are ambiguous.");
  let cursor:Layer|undefined=layer;
  while(cursor){
    if(!uuid(cursor.id)||seen.has(cursor.id))return refuse("Native layer ancestry is invalid.");
    seen.add(cursor.id);
    if(!cursor.visible||cursor.locked)return refuse("The active layer is hidden or locked. Show or unlock it, or choose another layer.");
    if(cursor.parent===null)return layer;
    cursor=byId.get(cursor.parent);
  }
  return refuse("Native layer ancestry is incomplete.");
}
function writableShellLayer(name:string,shell:ShellLayer|undefined,graph:Graph|undefined):shell is ShellLayer {
  return shell?.name===name&&!shell.layerHidden&&!shell.layerLocked&&
    !graph?.layers.some(layer=>layer.id===name||fold(layer.name)===fold(name));
}
function provisionLayer(shell:ShellLayer,id:string):Layer {
  return {id,name:shell.name,parent:null,material:null,color:[...shell.color,0],plot_color:[0,0,0,0],
    plot_weight_mm:0,visible:true,locked:false,expanded:true};
}
export function resolveExactBlueprintLayerV2(view:KernelReadProjectionV2|undefined,name:string,shell:ShellLayer|undefined,
    mint:()=>string=()=>crypto.randomUUID()):{kind:"ready";layer?:{id:string;create?:Layer;mintObject:()=>string}}|Refused {
  const graph=view?.documentGraph;
  if(graph?.status==="unavailable")return refuse("Reopen the native layer graph before baking.");
  const existing=graph&&findNativeLayerV2(graph,name);
  if(existing)return {kind:"ready",layer:{id:existing.id,mintObject:mint}};
  if(writableShellLayer(name,shell,graph)){
    // Keep loose Default only until the workspace has an authored layer graph.
    if(name==="Default"&&!graph)return {kind:"ready"};
    const layer=provisionLayer(shell,mint());
    return {kind:"ready",layer:{id:layer.id,create:layer,mintObject:mint}};
  }
  return refuse("Choose a writable native layer.");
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
export type ExactLayerCreationV2=Readonly<{kind:"ready";authored:boolean;surfaceOutput?:Readonly<{layer:string;objectId:string}>;current():boolean;
  wrap(command:Command,lease:ExactAuthoringLeaseV2):{kind:"ready";command:Command}|Refused}>;

/** A name is a chooser label, never a native layer identifier. Existing graph
 * identity, active-layer intent and owner/revision are pinned. */
export function captureExactLayerCreationV2(read:()=>State,mint:()=>string=()=>crypto.randomUUID(),allowProvision=false):ExactLayerCreationV2|Refused {
  const start=read(), g=start.view?.documentGraph;
  if(start.grouped)return refuse("Exit group editing before creating a native root.");
  if(g?.status==="unavailable"||start.owner&&(!start.view||!start.lease||
      start.view.documentId!==start.lease.documentId||start.view.revision!==start.lease.revision))
    return refuse("The current native layer graph is unavailable. Reopen the project before drawing.");
  let layer:Layer|undefined,objectId:string|undefined;
  let bootstrapOwner:object|undefined;
  let provisioning=false;
  const pointObjects=new Map<string,string>();
  // When a native document graph already exists without "Default" (e.g., first draw happened on Layer 01),
  // allow provisioning the writable shell Default layer so users are never locked out of drawing on Default.
  const newShell=allowProvision&&(start.layerName!=="Default"||g?.status==="ready")&&writableShellLayer(start.layerName,start.shellLayer,g);
  if(g&&!newShell){
    if(!start.owner||!start.lease)return refuse("The native layer is not bound to a current document.");
    const target=resolveLayer(g,start.layerName);
    if("kind" in target)return target;
    layer=target;
  }else if(newShell){
    try{layer=provisionLayer(start.shellLayer!,mint());}catch{return refuse("Could not reserve a native layer identity.");}
    provisioning=true;
  }else if(start.layerName!=="Default"||!start.defaultWritable){
    return refuse("Create an editable native layer before drawing on this layer.");
  }
  if(layer){
    try{objectId=mint();}catch{return refuse("Could not reserve a new document object identity.");}
    const occupied=g?[...g.layers,...g.objects,...g.instances,...g.groups,...g.materials,...g.definitions]:[];
    if(!uuid(objectId)||objectId===layer.id||occupied.some(row=>row.id===objectId)||
       (provisioning&&(!uuid(layer.id)||occupied.some(row=>row.id===layer!.id))))
      return refuse("Could not reserve a new document object identity.");
  }
  const current=()=>{
    const now=read(),graph=now.view?.documentGraph;
    if(now.grouped||start.session!==now.session||start.workspaceRevision!==now.workspaceRevision||
       start.layerName!==now.layerName||start.layerVersion!==now.layerVersion)return false;
    if(layer&&!provisioning){
      if(start.owner!==now.owner||!sameLease(start.lease,now.lease)||
         !now.view||now.view.documentId!==now.lease?.documentId||now.view.revision!==now.lease?.revision||graph?.status!=="ready")return false;
      const target=resolveLayer(graph,now.layerName);
      return !("kind" in target)&&target.id===layer.id;
    }
    if(provisioning){
      if(graph?.status==="unavailable"||!writableShellLayer(now.layerName,now.shellLayer,graph)||
         !now.shellLayer.color.every((v,i)=>v===layer!.color[i])||
         (now.lease&&(now.view?.documentId!==now.lease.documentId||now.view.revision!==now.lease.revision)))return false;
    }else if(now.layerName!=="Default"||!now.defaultWritable||graph!==undefined)return false;
    if(start.owner)return start.owner===now.owner&&sameLease(start.lease,now.lease);
    // Only the existing isolated blank bootstrap may introduce an owner.
    if(!now.owner)return !bootstrapOwner&&!now.view&&!now.lease;
    if(bootstrapOwner&&bootstrapOwner!==now.owner)return false;
    bootstrapOwner=now.owner;
    return !now.view&&!now.lease?now.revision===0&&(now.phase==="new"||now.phase==="pending"):
      now.lease?.revision===0&&now.view?.documentId===now.lease.documentId&&now.view.revision===0;
  };
  const capture:ExactLayerCreationV2={kind:"ready",authored:!!layer,...(layer&&objectId&&!provisioning?{surfaceOutput:{layer:layer.id,objectId}}:{}),current,wrap(command:Command,lease:ExactAuthoringLeaseV2){
    if(!current()||!sameLease(read().lease,lease))return refuse("The active layer or document changed. No geometry changed.");
    if(!layer)return {kind:"ready",command};
    if(command.type==="point_batch"){
      const rows=command.points;
      if(!Array.isArray(rows)||!rows.length||rows.length>4096)return refuse("Pick at least one point before finishing.");
      const ids=new Set<string>(),objects=[];
      const graph=read().view?.documentGraph;
      if(!provisioning&&graph?.status!=="ready")return refuse("The current native layer graph is unavailable.");
      const reserved=new Set(graph?.status==="ready"?
        [...graph.layers,...graph.objects,...graph.instances,...graph.groups,...graph.materials,...graph.definitions].map(r=>r.id):[]);
      reserved.add(layer.id);
      for(const value of rows){
        const point=row(value),id=point?.id;
        if(typeof id!=="string"||!id||ids.has(id))return refuse("Point identities must be distinct.");
        ids.add(id);
        let object=pointObjects.get(id);
        if(!object){try{object=pointObjects.size===0?objectId:mint();}catch{return refuse("Could not reserve a point identity.");}
          if(!uuid(object)||reserved.has(object)||[...pointObjects.values()].includes(object))return refuse("Could not reserve a point identity.");
          pointObjects.set(id,object);
        }
        objects.push({object_id:object,geometry:{type:"point",id,point:point?.point}});
      }
      return {kind:"ready",command:{type:"document_edit",edit:provisioning?
        {kind:"create_on_new_layer_batch",edit:{layer,objects}}:
        {kind:"create_on_layer_batch",edit:{layer:layer.id,objects}}}};
    }
    if(provisioning){
      if(!supported(command.type))return refuse("Use a supported primitive to author this layer first.");
      return {kind:"ready",command:{type:"document_edit",edit:{kind:"create_on_new_layer",edit:{layer,object_id:objectId,geometry:command}}}};
    }
    if(command.type==="super_line"||command.type==="super_line_ring"||command.type==="super_line_trace"||command.type==="super_line_project"||command.type==="super_line_split"||command.type==="resize_super_line")return {kind:"ready",command:{...command,layer:layer.id,object_id:objectId}};
    if(!supported(command.type))return refuse("This geometry cannot be placed on a native layer yet. Choose a supported drawing tool.");
    return {kind:"ready",command:{type:"document_edit",edit:{kind:"create_on_layer",edit:{layer:layer.id,object_id:objectId,geometry:command}}}};
  }};
  return Object.freeze(capture);
}

/** Inspect only the native authored-layer command shape; the kernel remains
 * responsible for primitive validity and reservation. */
export function isLayerCreationCommandV2(value:unknown):boolean {
  const r=row(value),kind=row(r?.edit)?.kind;return r?.type==="document_edit"&&(kind==="create_on_layer"||kind==="create_on_layer_batch"||kind==="create_on_new_layer"||kind==="create_on_new_layer_batch");
}
export function layerCreationIdentitiesV2(value:unknown):readonly Identity[]|undefined {
  if(!isLayerCreationCommandV2(value))return;
  const edit=row(row(value)?.edit),payload=row(edit?.edit);
  const provision=edit?.kind==="create_on_new_layer"||edit?.kind==="create_on_new_layer_batch"?
    row(payload?.layer) as Layer|undefined:undefined;
  const layer=provision?.id??payload?.layer;
  if(!uuid(layer))return;
  const entries=edit?.kind==="create_on_layer_batch"||edit?.kind==="create_on_new_layer_batch"?payload?.objects:[payload];
  if(!Array.isArray(entries)||!entries.length||entries.length>16384)return;
  const result:Identity[]=[];
  for(const entry of entries){
    const r=row(entry),geometry=row(r?.geometry),kind=geometry?.type,objectId=r?.object_id,entityId=geometry?.id;
    if(!uuid(objectId)||typeof entityId!=="string"||!entityId||!supported(kind))return;
    result.push({layer,objectId,entityId,kind,...(provision&&{provision})});
  }
  if(new Set(result.map(i=>i.objectId)).size!==result.length||new Set(result.map(i=>i.entityId)).size!==result.length)return;
  return result;
}
export function isBlueprintLayerProvisionV2(value:unknown):boolean {
  return row(row(value)?.layer)?.create!==undefined;
}
export function blueprintProvisionIdentitiesV2(value:unknown):readonly Identity[]|undefined {
  const request=row(value),target=row(request?.layer),provision=row(target?.create) as Layer|undefined;
  const layer=target?.id,objects=target?.objects,outputs=request?.outputs;
  if(!provision||!uuid(layer)||layer!==provision.id||!Array.isArray(objects)||!Array.isArray(outputs)||
     outputs.length!==objects.length||!outputs.length)return;
  const ids:Identity[]=[];
  for(const [i,output] of outputs.entries()){
    const entityId=row(output)?.body,objectId=objects[i];
    if(typeof entityId!=="string"||!entityId||!uuid(objectId))return;
    ids.push({layer,objectId,entityId,kind:"blueprint_body",provision});
  }
  return ids;
}

export function layerCreationIdentityV2(value:unknown):Identity|undefined {
  const ids=layerCreationIdentitiesV2(value);return ids?.length===1?ids[0]:undefined;
}
export function matchesLayerCreationChangeV2(identity:Identity|readonly Identity[],output:unknown):boolean {
  const ids:readonly Identity[]=Array.isArray(identity)?identity:[identity as Identity];
  const r=row(output),change=row(r?.change);
  const all=(v:unknown,wanted:string[])=>{
    if(!Array.isArray(v)||v.length!==wanted.length)return false;
    const actual=new Set(v);return actual.size===wanted.length&&wanted.every(id=>actual.has(id));
  };
  const none=(v:unknown)=>Array.isArray(v)&&v.length===0;
  return r?.kind==="edited"&&change?.document_changed===true&&all(change.upserted,ids.map(i=>i.entityId))&&
    all(change.document_upserted,ids.map(i=>i.objectId))&&none(change.removed)&&
    (change.document_removed===undefined||none(change.document_removed));
}
export function matchesLayerCreationProjectionV2(identity:Identity|readonly Identity[],projection:unknown):boolean {
  const ids:readonly Identity[]=Array.isArray(identity)?identity:[identity as Identity];
  const p=projection as KernelReadProjectionV2|undefined,g=p?.documentGraph;
  if(!p||g?.status!=="ready")return false;
  const layers=new Map(g.layers?.map(l=>[l.id,l]));
  const objectsById=new Map<string,Graph["objects"][number]|null>(),objectsByEntity=new Map<string,Graph["objects"][number]|null>();
  for(const o of g.objects??[]){
    objectsById.set(o.id,objectsById.has(o.id)?null:o);
    objectsByEntity.set(o.entityId,objectsByEntity.has(o.entityId)?null:o);
  }
  const points=new Set(p.pointCaches?.map(c=>c.entityId)),curves=new Set(p.curveCaches?.map(c=>c.entityId)),bodies=new Set(p.caches?.map(c=>c.bodyId));
  return ids.every(i=>{
    const o=objectsById.get(i.objectId),kind=layerCreationDisplayKindV2(i.kind),layer=layers.get(i.layer);
    const target=i.provision;
    return !!layer&&(!target||(layer.name===target.name&&layer.parent===target.parent&&layer.material===target.material&&
      layer.visible===target.visible&&layer.locked===target.locked&&layer.expanded===target.expanded&&
      layer.plot_weight_mm===target.plot_weight_mm&&layer.color.every((v,j)=>v===target.color[j])&&
      layer.plot_color.every((v,j)=>v===target.plot_color[j])))&&!!o&&objectsByEntity.get(i.entityId)===o&&o.layer===i.layer&&
      o.owner.kind==="model"&&o.mode==="normal"&&o.material===null&&o.material_source==="layer"&&
      (kind==="point"?points:kind==="curve"?curves:bodies).has(i.entityId);
  });
}
