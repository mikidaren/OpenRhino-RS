// Validation only: object UUIDs, geometry IDs and assignments come exclusively from the Rust shadow graph.
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
type Graph=Extract<NonNullable<KernelReadProjectionV2["documentGraph"]>,{status:"ready"}>;
type Row=Graph["objects"][number];
type Wire={session:string;owner:string;generation:number;base_revision:number};
type Change={upserted?:unknown;removed?:unknown;document_changed?:unknown;document_upserted?:unknown;document_removed?:unknown};
type Output={id:string;kind:string};
export type BoundOffsetSourceV2={graph:Graph;source:Row;layer:string;material:string};
export type BoundOffsetBindingV2=Readonly<{base:BoundOffsetSourceV2;ids:readonly string[];objects:readonly string[]}>;
const record=(x:unknown):x is Record<string,unknown>=>!!x&&typeof x==="object"&&!Array.isArray(x);
const uuid=(x:unknown):x is string=>typeof x==="string"&&/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(x)&&x!=="00000000-0000-0000-0000-000000000000";
const empty=(x:unknown)=>x===undefined||Array.isArray(x)&&x.length===0;
const ready=(p:unknown):Graph|undefined=>{
  const g=(p as KernelReadProjectionV2|undefined)?.documentGraph;
  return g?.status==="ready"?g:undefined;
};
export function boundOffsetSourceV2(view:unknown,id:string):BoundOffsetSourceV2|undefined{
  const g=ready(view);if(!g)return;
  const rows=g.objects.filter(r=>r.entityId===id);
  if(rows.length!==1)return;
  const r=rows[0],l=g.layers.find(v=>v.id===r.layer);
  if(!l||r.owner.kind!=="model"||r.mode!=="normal"||!uuid(r.id))return;
  const seen=new Set<string>();let cur:typeof l|undefined=l;
  while(cur){if(seen.has(cur.id)||!cur.visible||cur.locked)return;seen.add(cur.id);
    if(cur.parent===null)break;cur=g.layers.find(v=>v.id===cur?.parent);if(!cur)return;}
  const mid=r.material_source==="object"?r.material:r.material_source==="layer"?l.material:null;
  const mat=mid===null?undefined:g.materials.find(v=>v.id===mid);if(mid!==null&&!mat)return;
  return Object.freeze({graph:g,source:r,layer:l.name||l.id,material:r.material_source==="parent"?"unresolved parent":mat?.name||mid||"layer color"});
}
export function boundOffsetObjectIdsV2(outputs:readonly Output[],c:Change|undefined,known?:readonly string[]):readonly string[]|undefined{
  const ids=c?.document_upserted,geometry=c?.upserted;
  if(c?.document_changed!==true||!Array.isArray(ids)||ids.length!==2||!ids.every(uuid)||ids[0]===ids[1]||
    !empty(c.document_removed)||!Array.isArray(c.removed)||c.removed.length||outputs.length!==2||
    !Array.isArray(geometry)||geometry.length!==2||new Set(geometry).size!==2||
    !outputs.every(v=>v.kind==="curve"&&geometry.includes(v.id))||(known&&!known.every(id=>ids.includes(id))))return;
  return Object.freeze([...ids]);
}
function matchRow(x:unknown,r:Row,id:string,entity:string){
  if(!record(x)||x.id!==id||x.name!==r.name||x.mode!==r.mode||x.layer!==r.layer||
     x.material!==r.material||x.material_source!==r.material_source||!record(x.owner)||x.owner.kind!=="model"||
     !record(x.geometry)||x.geometry.kind!=="session_entity"||x.geometry.id!==entity)return false;
  return Object.keys(x.owner).length===1&&Object.keys(x.geometry).length===2;
}
export function decodeBoundOffsetV2(base:BoundOffsetSourceV2,w:Wire,outputs:readonly Output[],objects:readonly string[],raw:unknown):BoundOffsetBindingV2|undefined{
  if(!record(raw)||!record(raw.previewLease)||!Array.isArray(raw.outputs)||raw.outputs.length!==2||
    raw.previewLease.owner!==w.owner||raw.previewLease.session!==w.session||raw.previewLease.generation!==w.generation||
    raw.previewLease.base_revision!==w.base_revision||!matchRow(raw.source,base.source,base.source.id,base.source.entityId))return;
  const g=base.graph,occ=new Set([...g.groups,...g.objects,...g.layers,...g.materials,...g.instances,...g.definitions].map(r=>r.id));
  const ids=outputs.map(r=>r.id),uuids:string[]=[];
  for(let i=0;i<2;i++){const row=raw.outputs[i];
    if(!record(row)||!uuid(row.id)||!objects.includes(row.id)||uuids.includes(row.id)||occ.has(row.id)||
        !matchRow(row,base.source,row.id,ids[i]))return;uuids.push(row.id);}
  return Object.freeze({base,ids:Object.freeze(ids),objects:Object.freeze(uuids)});
}
export const boundOffsetBaseMatchesV2=(view:unknown,b:BoundOffsetBindingV2)=>ready(view)===b.base.graph;
export function boundOffsetPublishedV2(view:unknown,b:BoundOffsetBindingV2){
  const post=ready(view),prev=b.base.graph,r=b.base.source;
  if(!post||post.objects.length!==prev.objects.length+2)return false;
  for(const key of ["unitSystem","metresPerUnit","sourceOmissions","layers","materials","groups","definitions","instances"] as const)
    if(JSON.stringify(post[key])!==JSON.stringify(prev[key]))return false;
  const byId=new Map(post.objects.map(v=>[v.id,v]));
  if(prev.objects.some(x=>JSON.stringify(byId.get(x.id))!==JSON.stringify(x)))return false;
  return b.objects.every((key,i)=>{const x=byId.get(key);return !!x&&x.entityId===b.ids[i]&&x.name===r.name&&x.mode===r.mode&&
    x.owner.kind==="model"&&x.layer===r.layer&&x.material===r.material&&x.material_source===r.material_source;});
}
