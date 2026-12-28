import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";
import type {M2Command} from "./m2ToolPortsV2";
type Send=(request:string,signal?:AbortSignal)=>Promise<KernelSessionV2TransportReceipt>;
const readers=new WeakMap<KernelReadProjectionV2,{send:Send;current:()=>boolean}>();
export function registerNativeSubdQualityV2(view:KernelReadProjectionV2,send:Send,current:()=>boolean){
  readers.set(view,{send,current});
}
export type NativeSubdQualityV2=Readonly<{sourceBody:string;quality:Readonly<{
  source_faces:number;exact_regular_faces:number;exact_sharp_planar_faces:number;exact_sharp_bilinear_faces:number;exact_affine_grid_faces:number;approximated_source_faces:number;
  approximation_upper_m:number|null;roundoff_upper_m:number;tolerance_m:number;tolerance_reached:boolean;
  coverage:readonly unknown[];
}>}>;
export async function readNativeSubdQualityV2(view:KernelReadProjectionV2,command:M2Command,signal?:AbortSignal):Promise<readonly NativeSubdQualityV2[]|undefined>{
  const reader=readers.get(view);if(!reader?.current()||signal?.aborted)return;
  const reply=await reader.send(JSON.stringify({protocolVersion:2,documentId:view.documentId,expectedRevision:view.revision,
    op:"query_subd_conversion_quality",conversion:command.op,outputPrefix:command.output_prefix}),signal);
  if(!reader.current()||signal?.aborted||reply.kind!=="reply")return;
  let r:{op?:string;rows?:NativeSubdQualityV2[]};
  try{const payload=JSON.parse(reply.output);
    if(payload.ok!==true||payload.documentId!==view.documentId||payload.revision!==view.revision)return;
    r=payload.result;
  }catch{return;}
  if(!r)return;
  if(r.op!=="query_subd_conversion_quality"||!Array.isArray(r.rows)||!r.rows.every(row=>typeof row.sourceBody==="string"&&
    Number.isInteger(row.quality?.source_faces)&&Number.isInteger(row.quality?.exact_regular_faces)&&
    Number.isInteger(row.quality?.exact_sharp_planar_faces)&&Number.isInteger(row.quality?.exact_sharp_bilinear_faces)&&
    Number.isInteger(row.quality?.exact_affine_grid_faces)&&Number.isInteger(row.quality?.approximated_source_faces)&&
    typeof row.quality?.tolerance_reached==="boolean"&&
    Number.isFinite(row.quality?.roundoff_upper_m)&&Number.isFinite(row.quality?.tolerance_m)&&
    (row.quality.approximation_upper_m===null||Number.isFinite(row.quality.approximation_upper_m))))return;
  return r.rows;
}
