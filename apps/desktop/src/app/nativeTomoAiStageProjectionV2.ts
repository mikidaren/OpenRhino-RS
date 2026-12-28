import {projectKernelReadReplyV2,type KernelReadLeaseV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {NativeBatchGhostV2} from "../viewport/nativeBatchGhostV2";
import type {DisplayGraphV2} from "../viewport/nativeDocumentDisplayV2";

export type StageTint="added"|"modified"|"pending"|"before";
export const stageTint={
  added:[53,181,145],modified:[141,108,245],pending:[244,166,46],before:[122,140,160],
} as const satisfies Record<StageTint,readonly [number,number,number]>;
export type StageFragment=Pick<NativeBatchGhostV2,"bodies"|"curves"|"points"> & {key:string;tint:StageTint;graph?:DisplayGraphV2};
export type StageKey={runId:string;sequence:number;previewSha256:string;source:KernelReadLeaseV2};
export type StageDelta=StageKey&{baseSequence:number|null;upsert:readonly StageFragment[];removed:readonly string[]};
export type StageGhost=NativeBatchGhostV2&{nativeStage:StageKey&{fragments:ReadonlyMap<string,StageFragment>}};
export function stageGhost(ghost:NativeBatchGhostV2|undefined):StageGhost|undefined{
  return ghost&&"nativeStage" in ghost?ghost as StageGhost:undefined;
}
type Graph=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
type Read=KernelReadProjectionV2&{documentGraph:Graph};
type Root=Graph["objects"][number]|Graph["instances"][number];

const str=(v:unknown):v is string=>typeof v==="string"&&v.length>0;
const hash=(v:unknown):v is string=>str(v)&&/^[0-9a-f]{64}$/.test(v);
const counter=(v:unknown):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=0;
const sameLease=(a:KernelReadLeaseV2|undefined,b:KernelReadLeaseV2)=>a?.documentId===b.documentId&&a.revision===b.revision;
const rows=(graph:Graph)=>[...graph.objects,...graph.instances].filter(r=>r.owner.kind==="model");
const equals=(a:unknown,b:unknown)=>a===b||JSON.stringify(a)===JSON.stringify(b);
const index=<T extends {id:string}>(items:readonly T[])=>new Map(items.map(o=>[o.id,o]));
type EntityDisplay=StageFragment["bodies"][number]|StageFragment["curves"][number]|StageFragment["points"][number];
const caches=(read:Read)=>new Map<string,EntityDisplay>([
  ...read.caches.map(b=>[b.bodyId,b] as const),...(read.curveCaches??[]).map(c=>[c.entityId,c] as const),
  ...(read.pointCaches??[]).map(p=>[p.entityId,p] as const),
]);
function pendingRoots(graph:Graph,groupId:string|null){
  const roots=new Set(rows(graph).map(r=>r.id));
  const found=new Set<string>(),seen=new Set<string>();
  const groups=index(graph.groups);
  function visit(id:string){
    if(seen.has(id))return;
    seen.add(id);
    if(roots.has(id)){found.add(id);return;}
    for(const member of groups.get(id)?.members??[])visit(member);
  }
  if(groupId)visit(groupId);
  return found;
}

/** Compare authored stable IDs and actual native display arrays in the Worker.
 * Memoized definition changes propagate through nested shared instances without
 * flattening the occurrence graph or inventing triangle-derived identity. */
function changedRoots(previous:Read|undefined,current:Read){
  if(!previous)return new Set<string>();
  const old=previous.documentGraph,next=current.documentGraph,oldRoot=index(rows(old));
  const oldDefs=index(old.definitions),oldObjects=index(old.objects),oldGroups=index(old.instances);
  const newDefs=index(next.definitions),newObjects=index(next.objects),newGroups=index(next.instances);
  const oldViews=new Map(old.definitionViews.map(o=>[o.objectId,o.cache])),newViews=new Map(next.definitionViews.map(o=>[o.objectId,o.cache]));
  const oldCache=caches(previous),newCache=caches(current);
  const oldLayers=index(old.layers),newLayers=index(next.layers),oldMaterials=index(old.materials),newMaterials=index(next.materials);
  const layerChanges=new Map<string,boolean>(),changed=new Map<string,boolean>();
  function layerDifferent(id:string):boolean{
    const memo=layerChanges.get(id);if(memo!==undefined)return memo;
    const row=newLayers.get(id),material=row?.material;
    const result=!equals(oldLayers.get(id),row)||!!material&&!equals(oldMaterials.get(material),newMaterials.get(material))||
      !!row?.parent&&layerDifferent(row.parent);
    layerChanges.set(id,result);return result;
  }
  function styleDifferent(row:Root){
    return layerDifferent(row.layer)||!!row.material&&!equals(oldMaterials.get(row.material),newMaterials.get(row.material));
  }
  function definitionDifferent(id:string):boolean{
    const memo=changed.get(id);if(memo!==undefined)return memo;
    const def=newDefs.get(id);
    const result=!equals(oldDefs.get(id),def)||!!def&&def.members.some(member=>{
      const nested=newGroups.get(member);if(nested)return !equals(oldGroups.get(member),nested)||styleDifferent(nested)||definitionDifferent(nested.definition);
      const object=newObjects.get(member);
      return !equals(oldObjects.get(member),object)||!!object&&styleDifferent(object)||!equals(oldViews.get(member),newViews.get(member));
    });
    changed.set(id,result);return result;
  }
  return new Set(rows(next).filter(row=>oldRoot.has(row.id)&&(!equals(oldRoot.get(row.id),row)||styleDifferent(row)||
    ("definition" in row?definitionDifferent(row.definition):!equals(oldCache.get(row.entityId),newCache.get(row.entityId))))).map(row=>row.id));
}

const SHARD_ROOTS=128;
function fragments(read:Read,roots:readonly Root[],tint:StageTint){
  const source=read.documentGraph, allViews=new Map(source.definitionViews.map(x=>[x.objectId,x]));
  const defs=index(source.definitions),instances=index(source.instances),objects=index(source.objects),body=caches(read);
  const result:StageFragment[]=[];
  // Stable root order preserves earlier slices as later floors arrive. Every
  // slice retains its own referenced native definitions and both layer axes.
  for(let i=0;i<roots.length;i+=SHARD_ROOTS){
    const selected=roots.slice(i,i+SHARD_ROOTS);
    const defsNeeded=new Map<string,Graph["definitions"][number]>(),objectRows=new Map<string,Graph["objects"][number]>();
    const instanceRows=new Map<string,Graph["instances"][number]>(),views=new Map<string,Graph["definitionViews"][number]>();
    const bodies:StageFragment["bodies"][number][]=[],curves:StageFragment["curves"][number][]=[],points:StageFragment["points"][number][]=[];
    let unavailable=false;
    function definition(id:string){
      if(defsNeeded.has(id))return;
      const def=defs.get(id);if(!def){unavailable=true;return;}
      defsNeeded.set(id,def);
      for(const member of def.members){
        const nested=instances.get(member);
        if(nested){instance(nested);continue;}
        const object=objects.get(member),view=allViews.get(member);
        if(!object||!view){unavailable=true;return;}
        objectRows.set(member,object);views.set(member,view);
      }
    }
    function instance(row:Graph["instances"][number]){
      instanceRows.set(row.id,row);definition(row.definition);
    }
    for(const row of selected){
      if("definition" in row){instance(row);continue;}
      // Hidden loose roots/layers in the isolated graph remain hidden.
      if(row.mode==="hidden")continue;
      const layerById=layerIndex(source);
      let l=layerById.get(row.layer),hidden=false;
      for(let n=0;l&&n<64;n++,l=l.parent===null?undefined:layerById.get(l.parent))if(!l.visible){hidden=true;break;}
      if(hidden)continue;
      const cache=body.get(row.entityId);
      if(!cache){unavailable=true;continue;}
      if("bodyId" in cache)bodies.push(cache);else if("point" in cache)points.push(cache);else curves.push(cache);
    }
    if(unavailable)return;
    const override=<T extends Root>(r:T)=>({...r,material:null,material_source:"layer"});
    const neededLayers=new Map<string,Graph["layers"][number]>();
    const layers=layerIndex(source);
    for(const row of [...objectRows.values(),...instanceRows.values()]){
      for(let l=layers.get(row.layer);l&&!neededLayers.has(l.id);l=l.parent===null?undefined:layers.get(l.parent)){
        neededLayers.set(l.id,l);
      }
    }
    const graph:DisplayGraphV2|undefined=instanceRows.size?{
      layers:[...neededLayers.values()].map(l=>({...l,material:null,color:[...stageTint[tint],0] as const})),materials:[],
      definitions:[...defsNeeded.values()],objects:[...objectRows.values()].map(override),
      instances:[...instanceRows.values()].map(override),definitionViews:[...views.values()],
    }:undefined;
    result.push({key:tint+":"+i/SHARD_ROOTS,tint,bodies,curves,points,graph});
  }
  return result;
}
const layerIndices=new WeakMap<Graph,ReturnType<typeof index<Graph["layers"][number]>>>();
function layerIndex(graph:Graph){
  let byId=layerIndices.get(graph);
  if(!byId){byId=index(graph.layers);layerIndices.set(graph,byId);}
  return byId;
}
function retainGeometry(next:Read,prior:Read|undefined):Read {
  if(!prior)return next;
  const byId=caches(prior),members=new Map(prior.documentGraph.definitionViews.map(v=>[v.objectId,v]));
  return {...next,
    caches:next.caches.map(row=>{const old=byId.get(row.bodyId);return old&&"bodyId" in old&&equals(old,row)?old:row;}),
    curveCaches:next.curveCaches?.map(row=>{const old=byId.get(row.entityId);return old&&"representation" in old&&equals(old,row)?old:row;}),
    pointCaches:next.pointCaches?.map(row=>{const old=byId.get(row.entityId);return old&&"point" in old&&equals(old,row)?old:row;}),
    documentGraph:{...next.documentGraph,definitionViews:next.documentGraph.definitionViews.map(v=>{
      const old=members.get(v.objectId);return old&&equals(old,v)?old:v;
    })},
  };
}
const sameItems=<T>(a:readonly T[],b:readonly T[])=>a.length===b.length&&a.every((v,i)=>v===b[i]);
function sameFragment(a:StageFragment|undefined,b:StageFragment){
  if(!a||a.tint!==b.tint||!sameItems(a.bodies,b.bodies)||!sameItems(a.curves,b.curves)||!sameItems(a.points,b.points))return false;
  if(!a.graph||!b.graph)return a.graph===b.graph;
  const {definitionViews:x,...ar}=a.graph,{definitionViews:y,...br}=b.graph;
  return sameItems(x,y)&&equals(ar,br);
}
type WireRow=Record<string,unknown>;
type WireRead=WireRow&{result?:WireRow};
type RowPatch={upsert?:unknown;removed?:unknown;order?:unknown};
type GraphDelta={baseSequence?:unknown;tables?:Record<string,RowPatch>};
const TABLES={views:"entityId",layers:"id",materials:"id",groups:"id",definitions:"id",objects:"id",instances:"id",definitionViews:"objectId"} as const;
function patchTable(base:unknown,edit:RowPatch|undefined,key:string):unknown[]|undefined{
  if(!Array.isArray(base))return;
  if(!edit)return base;
  if(!Array.isArray(edit.upsert)||!Array.isArray(edit.removed))return;
  const rows=new Map<string,WireRow>();
  for(const row of base){if(!str(row?.[key])||rows.has(row[key]))return;rows.set(row[key],row);}
  const removed=new Set<string>();
  for(const id of edit.removed){
    if(!str(id)||!rows.delete(id))return;
    removed.add(id);
  }
  const seen=new Set<string>();
  for(const row of edit.upsert){
    const id=row?.[key];if(!str(id)||seen.has(id)||removed.has(id))return;
    seen.add(id);rows.set(id,row);
  }
  if(edit.order===undefined)return [...rows.values()];
  if(!Array.isArray(edit.order)||edit.order.length!==rows.size)return;
  const ordered:WireRow[]=[];
  for(const id of edit.order){
    const row=rows.get(id);if(!row)return;
    ordered.push(row);rows.delete(id);
  }
  return ordered;
}
function readWithStageDelta(wire:WireRead|undefined,delta:GraphDelta|undefined,prior:State|undefined,baseSequence:number|null){
  if(!delta)return wire;
  if(!prior||prior.key.sequence!==baseSequence||delta.baseSequence!==prior.key.sequence||!wire?.result||
      !delta.tables||Object.keys(delta.tables).some(id=>!Object.prototype.hasOwnProperty.call(TABLES,id)))return;
  const result={...wire.result},base=prior.wire.result;
  const graph={...result.documentGraph as WireRow},oldGraph=base?.documentGraph as WireRow|undefined;
  for(const [name,id] of Object.entries(TABLES)){
    const next=patchTable(name==="views"?base?.views:oldGraph?.[name],delta.tables[name],id);
    if(!next)return;
    if(name==="views")result.views=next;
    else graph[name]=next;
  }
  return {...wire,result:{...result,documentGraph:graph}};
}
type State={key:StageKey;pin:string;wire:WireRead;read:Read;modified:Set<string>;before?:Read;fragments:Map<string,StageFragment>};
export function createNativeTomoAiStageProjector(){
  let state:State|undefined;
  return (key:StageKey,baseSequence:number|null,raw:unknown):StageDelta|undefined=>{
    const packet=raw as StageKey&{schema?:unknown;checkpointSha256?:unknown;projectWriteAuthorized?:unknown;revision?:unknown;
      viewport?:{read?:WireRead;pendingGroupId?:unknown;graphDelta?:GraphDelta}};
    if(packet?.schema!=="tomoai.staged-native-viewport/1"||packet.projectWriteAuthorized!==false||
      packet.runId!==key.runId||packet.sequence!==key.sequence||packet.previewSha256!==key.previewSha256||
      !sameLease(packet.source,key.source)||!hash(packet.checkpointSha256)||!counter(packet.revision))return;
    const prior=state&&state.key.runId===key.runId&&sameLease(state.key.source,key.source)&&state.key.sequence<key.sequence?state:undefined;
    const pin=packet.checkpointSha256,reuse=prior?.pin===pin;
    const wire=readWithStageDelta(packet.viewport?.read,packet.viewport?.graphDelta,prior,baseSequence);
    if(!wire)return;
    const projected=reuse?prior.read:projectKernelReadReplyV2(wire,{documentId:"tomoai-isolated-progress",revision:packet.revision});
    if(!projected||projected.revision!==packet.revision||projected.documentGraph?.status!=="ready"||projected.unavailable.length)return;
    const read=reuse?prior.read:retainGeometry(projected as Read,prior?.read),before=reuse?prior.before:prior?.read,modified=reuse?prior.modified:changedRoots(before,read);
    const pending=packet.viewport?.pendingGroupId;
    if(pending!==null&&!str(pending))return;
    const pendingIds=pendingRoots(read.documentGraph,pending);
    if(pending&&!pendingIds.size)return;
    const all=rows(read.documentGraph);
    const added=fragments(read,all.filter(o=>!modified.has(o.id)&&!pendingIds.has(o.id)),"added");
    const changed=fragments(read,all.filter(o=>modified.has(o.id)),"modified");
    const reviewing=fragments(read,all.filter(o=>pendingIds.has(o.id)&&!modified.has(o.id)),"pending");
    const originals=before?fragments(before,rows(before.documentGraph).filter(o=>modified.has(o.id)),"before"):[];
    if(!added||!changed||!reviewing||!originals||!all.length)return;
    const slices=new Map([...added,...changed,...reviewing,...originals].map(fragment=>[fragment.key,fragment]));
    const base=prior&&prior.key.sequence===baseSequence?prior:undefined;
    const upsert=[...slices.values()].filter(row=>!sameFragment(base?.fragments.get(row.key),row));
    const removed=base?[...base.fragments.keys()].filter(k=>!slices.has(k)):[];
    state={key,pin,wire,read,modified,before,fragments:slices};
    return {...key,baseSequence:base?.key.sequence??null,upsert,removed};
  };
}
export function applyStageDelta(prior:StageGhost|undefined,delta:StageDelta):StageGhost|undefined {
  if(delta.baseSequence!==null&&(prior?.nativeStage.sequence!==delta.baseSequence||
      prior.nativeStage.runId!==delta.runId||!sameLease(prior.lease,delta.source)))return;
  const fragments=new Map(delta.baseSequence===null?undefined:prior?.nativeStage.fragments);
  for(const key of delta.removed)fragments.delete(key);
  for(const fragment of delta.upsert)fragments.set(fragment.key,fragment);
  return {lease:delta.source,bodies:[],curves:[],points:[],nativeStage:{runId:delta.runId,
    sequence:delta.sequence,source:delta.source,previewSha256:delta.previewSha256,fragments}};
}
