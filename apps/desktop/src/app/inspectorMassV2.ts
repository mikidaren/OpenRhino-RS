// Passive Rust receipt for one minted whole-body pick, pinned to its document
// incarnation and revision. No units, bounds or areas come from display meshes.
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelDisplayPickV2,KernelReadLeaseV2} from "./kernelReadProjectionV2";

export type InspectorPickV2 = Pick<KernelDisplayPickV2,"kind"|"bodyId"|"id"> & Partial<KernelReadLeaseV2>;
type Triple=readonly [number,number,number];
type Area={method:"analytic_numeric"|"numeric_integral";value:number}|{method:"certified_interval";lower:number;upper:number}|{method:"unavailable"};
type Bounds={method:"analytic_numeric"|"numeric_integral"|"certified_interval";minLo:Triple;minHi:Triple;maxLo:Triple;maxHi:Triple};
export type InspectorMassV2=Readonly<{volumeM3:number|null;volumeMethod?:"numeric_integral";areaM2:Area;boundsM:Bounds|null}>;
export type InspectExactMass=(pick:InspectorPickV2, cancelled:()=>boolean)=>Promise<InspectorMassV2|undefined>;
const record=(v:unknown):v is Record<string,unknown>=>!!v && typeof v==="object" && !Array.isArray(v);
const finite=(v:unknown):v is number=>typeof v==="number" && Number.isFinite(v);
const triple=(v:unknown):v is Triple=>Array.isArray(v) && v.length===3 && v.every(finite);
export const leasedInspectorPick=(p:InspectorPickV2):p is KernelDisplayPickV2=>
  !!p.bodyId.trim() && !!p.documentId?.trim() && Number.isSafeInteger(p.revision) && p.revision!>=0;

function area(v:unknown):Area|undefined {
  if(!record(v))return;
  if(v.method==="unavailable")return {method:"unavailable"};
  if((v.method==="analytic_numeric"||v.method==="numeric_integral") && finite(v.value) && v.value>=0)return {method:v.method,value:v.value};
  if(v.method==="certified_interval" && finite(v.lower) && finite(v.upper) && v.lower>=0 && v.lower<=v.upper)
    return {method:v.method,lower:v.lower,upper:v.upper};
}
function bounds(v:unknown):Bounds|null|undefined {
  if(v===null)return null;
  if(!record(v) || (v.method!=="analytic_numeric" && v.method!=="numeric_integral" && v.method!=="certified_interval"))return;
  const {minLo,minHi,maxLo,maxHi,method}=v;
  if(!triple(minLo)||!triple(minHi)||!triple(maxLo)||!triple(maxHi))return;
  for(const i of [0,1,2] as const){
    if(minLo[i]>minHi[i] || maxLo[i]>maxHi[i] || minLo[i]>maxLo[i] || minHi[i]>maxHi[i])return;
    if(method!=="certified_interval" && (minLo[i]!==minHi[i] || maxLo[i]!==maxHi[i]))return;
  }
  return {method,minLo,minHi,maxLo,maxHi};
}
export function decodeInspectorMassV2(raw:string,pick:KernelDisplayPickV2):InspectorMassV2|undefined{
  let w:unknown;try{w=JSON.parse(raw)}catch{return;}
  if(!record(w) || w.protocolVersion!==2 || w.ok!==true || w.documentId!==pick.documentId ||
      w.revision!==pick.revision || !record(w.result))return;
  const r=w.result;
  if(r.op!=="inspect_mass_properties" || r.entityId!==pick.bodyId ||
      (r.volumeM3!==null && (!finite(r.volumeM3)||r.volumeM3<=0)))return;
  const a=area(r.areaM2), b=bounds(r.boundsM);
  return a && b!==undefined ? {areaM2:a,boundsM:b,volumeM3:r.volumeM3,...(r.volumeMethod==="numeric_integral"?{volumeMethod:"numeric_integral" as const}:{})}:undefined;
}
type Session={active():{client:{send(input:string):Promise<KernelSessionV2TransportReceipt>}}|undefined;
  current():KernelReadLeaseV2|undefined};
type Binding=Pick<ReturnType<typeof bindKernelViewportV2>,"view"|"bodyEditSelection">;
export function createInspectorMassReaderV2(operation:Session,binding:Binding|undefined):InspectExactMass{
  // Coalesce obsolete selections before dispatch: at most one expensive query
  // is in flight on this view, without reserving the authoring/edit slot.
  let pending:Promise<void>=Promise.resolve();
  return (pick,cancelled)=>{
    const query=async()=>{
      if(cancelled() || !leasedInspectorPick(pick) || !binding || binding.view.documentGraph?.status==="unavailable" ||
        !binding.bodyEditSelection(pick)?.targets.some(t=>t.kind==="body"&&t.bodyId===pick.bodyId))return;
      const owner=operation.active();
      const current=()=>{const lease=operation.current();return !cancelled() && owner===operation.active() &&
        lease?.documentId===pick.documentId && lease.revision===pick.revision;};
      if(!owner || !current())return;
      const input=JSON.stringify({protocolVersion:2,op:"inspect_mass_properties",documentId:pick.documentId,
        expectedRevision:pick.revision,entityId:pick.bodyId});
      const receipt=await owner.client.send(input);
      if(receipt.kind==="reply" && current())return decodeInspectorMassV2(receipt.output,pick);
    };
    const answer=pending.then(query).catch(()=>undefined);
    pending=answer.then(()=>{});
    return answer;
  };
}
