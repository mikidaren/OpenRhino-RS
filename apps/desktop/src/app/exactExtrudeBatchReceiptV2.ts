import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
type Row=Record<string,unknown>;
const row=(v:unknown):Row|undefined=>v&&typeof v==="object"&&!Array.isArray(v)?v as Row:undefined;
export type ExactExtrudeBatchExpectedV2=Readonly<{layer:string|null;outputs:readonly Readonly<{id:string;objectId:string|null}>[]}>;
export function isExactExtrudeBatchV2(command:unknown){return row(command)?.type==="extrude_sources_batch";}
export function exactExtrudeBatchExpectedV2(command:unknown):ExactExtrudeBatchExpectedV2|undefined{
  const c=row(command),layer=c?.layer;
  if(!isExactExtrudeBatchV2(command)||!(layer===null||typeof layer==="string")||!Array.isArray(c?.sources)||!c.sources.length)return;
  const outputs: {id:string;objectId:string|null}[]=[];
  for(const entry of c.sources){
    const s=row(entry),id=s?.entity_id,objectId=s?.object_id;
    if(typeof id!=="string"||!id.trim()||!(layer===null?objectId===null:typeof objectId==="string"&&objectId.trim()))return;
    outputs.push({id,objectId:objectId as string|null});
  }
  if(new Set(outputs.map(o=>o.id)).size!==outputs.length||layer!==null&&new Set(outputs.map(o=>o.objectId)).size!==outputs.length)return;
  return {layer,outputs};
}
const exactly=(v:unknown,expected:readonly string[])=>Array.isArray(v)&&v.length===expected.length&&new Set(v).size===expected.length&&expected.every(id=>v.includes(id));
const empty=(v:unknown)=>v===undefined||Array.isArray(v)&&v.length===0;
export function matchesExactExtrudeBatchChangeV2(expected:ExactExtrudeBatchExpectedV2,change:unknown):boolean{
  const c=row(change);
  if(!c||!exactly(c.upserted,expected.outputs.map(o=>o.id))||!exactly(c.removed,[])||!empty(c.document_removed))return false;
  return expected.layer===null?(c.document_changed===undefined||c.document_changed===false)&&empty(c.document_upserted):
    c.document_changed===true&&exactly(c.document_upserted,expected.outputs.map(o=>o.objectId!));
}
export function matchesExactExtrudeBatchProjectionV2(expected:ExactExtrudeBatchExpectedV2,projection:unknown):boolean{
  const p=projection as KernelReadProjectionV2|undefined,g=p?.documentGraph;
  if(!p||!expected.outputs.every(o=>p.caches?.some(c=>c.bodyId===o.id)))return false;
  if(expected.layer===null)return g===undefined;
  return g?.status==="ready"&&expected.outputs.every(o=>{
    const entries=g.objects.filter(r=>r.entityId===o.id||r.id===o.objectId);
    return entries.length===1&&entries[0].entityId===o.id&&entries[0].id===o.objectId&&entries[0].layer===expected.layer&&entries[0].owner.kind==="model"&&entries[0].mode==="normal";
  });
}
