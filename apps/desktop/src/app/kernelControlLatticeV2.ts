import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";

type Point=readonly [number,number,number];
export interface NativeControlLatticePointV2 {
  index:number;uIndex:number;vIndex?:number;
  position:Point;weight:number;
  greville:{parameter:readonly number[];position:Point};
  aliases?:readonly number[];
}
export interface NativeControlLatticeV2 {
  entityId:string;faceId?:string;kind:"curve"|"surface";
  dimensions:readonly number[];degree:readonly number[];
  knots:readonly (readonly number[])[];closed?:boolean;
  controls:readonly NativeControlLatticePointV2[];
  source:"stored_nurbs"|"analytic_derived";editable:boolean;
}
type Sender=(request:string,signal?:AbortSignal)=>Promise<KernelSessionV2TransportReceipt>;
const readers=new WeakMap<KernelReadProjectionV2,{send:Sender;current:()=>boolean}>();
export function registerNativeControlLatticeReadV2(view:KernelReadProjectionV2,send:Sender,current:()=>boolean) {
  readers.set(view,{send,current});
}
const finite=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
const numbers=(v:unknown,n:number):v is number[]=>Array.isArray(v)&&v.length===n&&v.every(finite);
function latticeForView(value:unknown, ids:readonly string[],view:KernelReadProjectionV2):value is NativeControlLatticeV2 {
  if(!value||typeof value!=="object")return false;
  const row=value as NativeControlLatticeV2;
  if(!ids.includes(row.entityId)||!["stored_nurbs","analytic_derived"].includes(row.source)||
    typeof row.editable!=="boolean"||!["curve","surface"].includes(row.kind))return false;
  const rank=row.kind==="curve"?1:2;
  if(row.kind==="curve"?!(view.curveCaches??[]).some(c=>c.entityId===row.entityId):
    typeof row.faceId!=="string"||!view.caches.some(c=>c.bodyId===row.entityId&&c.triangleFaceIds.includes(row.faceId!)))return false;
  if(!numbers(row.dimensions,rank)||!numbers(row.degree,rank)||
    row.dimensions.some((d,i)=>!Number.isInteger(d)||d<=row.degree[i])||
    row.degree.some(p=>!Number.isInteger(p)||p<0)||
    !Array.isArray(row.knots)||row.knots.length!==rank||
    !row.knots.every((k,i)=>numbers(k,row.dimensions[i]+row.degree[i]+1))||
    !Array.isArray(row.controls)||row.controls.length!==row.dimensions.reduce((a,b)=>a*b,1))return false;
  return row.controls.every((c,i)=>c&&c.index===i&&
    c.uIndex===(rank===1?i:Math.floor(i/row.dimensions[1]))&&
    (rank===1?c.vIndex===undefined:c.vIndex===i%row.dimensions[1])&&
    numbers(c.position,3)&&finite(c.weight)&&c.weight>0&&
    numbers(c.greville?.parameter,rank)&&numbers(c.greville?.position,3)&&
    (c.aliases===undefined||(Array.isArray(c.aliases)&&c.aliases.every((j:number)=>Number.isInteger(j)&&j>=0&&j<row.controls.length))));
}
/** Only the registered current committed projection can request native grips.
 * A reply never grants mutation authority; edits must obtain that separately. */
export async function readNativeControlLatticeV2(
  view:KernelReadProjectionV2,ids:readonly string[],signal:AbortSignal,
):Promise<readonly NativeControlLatticeV2[]>{
  const reader=readers.get(view);
  if(!reader?.current()||signal.aborted)return [];
  const known=new Set([...view.caches.map(c=>c.bodyId),...(view.curveCaches??[]).map(c=>c.entityId)]);
  const requested=[...new Set(ids.filter(id=>known.has(id)))],result:NativeControlLatticeV2[]=[];
  for(let i=0;i<requested.length;i+=256){
    const entityIds=requested.slice(i,i+256);
    if(signal.aborted||!reader.current())return [];
    const reply=await reader.send(JSON.stringify({protocolVersion:2,op:"query_control_lattice",
      documentId:view.documentId,expectedRevision:view.revision,entityIds}),signal);
    if(signal.aborted||!reader.current()||reply.kind!=="reply")return [];
    try{
      const payload=JSON.parse(reply.output);
      if(payload.ok!==true||payload.documentId!==view.documentId||payload.revision!==view.revision||
        payload.result?.op!=="query_control_lattice"||!Array.isArray(payload.result?.lattices))return [];
      for(const row of payload.result.lattices)if(latticeForView(row,entityIds,view))result.push(row);
    }catch{return [];}
  }
  return result;
}
