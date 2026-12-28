import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";

export type PrincipalCurvatureV2 = readonly [number,number];
export type NativeSurfaceCurvatureV2 = ReadonlyArray<PrincipalCurvatureV2|null>|PrincipalCurvatureV2;
type Sender=(request:string,signal?:AbortSignal)=>Promise<KernelSessionV2TransportReceipt>;

const readers=new WeakMap<KernelReadProjectionV2,{send:Sender;current:()=>boolean;tolerance:number}>();

/** The immutable committed projection can make one passive query on its own
 * already-open kernel. This capability never authorizes a native edit. */
export function registerNativeCurvatureReadV2(
  view:KernelReadProjectionV2,send:Sender,current:()=>boolean,tolerance:number,
) {
  readers.set(view,{send,current,tolerance});
}
const validPair=(value:unknown):value is PrincipalCurvatureV2=>Array.isArray(value)&&value.length===2&&
  value.every(v=>typeof v==="number"&&Number.isFinite(v))&&value[0]<=value[1];
export async function readNativeSurfaceCurvatureV2(
  view:KernelReadProjectionV2,ids:readonly string[],signal:AbortSignal,
):Promise<ReadonlyMap<string,NativeSurfaceCurvatureV2>> {
  const reader=readers.get(view);
  const result=new Map<string,NativeSurfaceCurvatureV2>();
  if(!reader?.current()||signal.aborted)return result;
  const counts=new Map(view.caches.map(row=>[row.bodyId,row.positions.length]));
  const requested=[...new Set(ids.filter(id=>counts.has(id)))];
  // Reuse the wire's bounded per-read list, not a document selection limit.
  for(let i=0;i<requested.length;i+=256){
    const bodyIds=requested.slice(i,i+256);
    if(signal.aborted||!reader.current())return new Map();
    const reply=await reader.send(JSON.stringify({
      protocolVersion:2,op:"query_surface_curvature",documentId:view.documentId,
      expectedRevision:view.revision,bodyIds,chordTolerance:reader.tolerance,
    }),signal);
    if(signal.aborted||!reader.current()||reply.kind!=="reply")return new Map();
    try {
      const payload=JSON.parse(reply.output);
      if(payload.ok!==true||payload.documentId!==view.documentId||payload.revision!==view.revision||
        payload.result?.op!=="query_surface_curvature"||!Array.isArray(payload.result?.bodies))return new Map();
      for(const row of payload.result.bodies){
        if(!bodyIds.includes(row?.bodyId)||counts.get(row.bodyId)!==row.vertexCount)continue;
        const data=row.principal;
        if(validPair(data)||(Array.isArray(data)&&data.length===row.vertexCount&&data.every(v=>v===null||validPair(v))))
          result.set(row.bodyId,data);
      }
    } catch {return new Map();}
  }
  return result;
}
