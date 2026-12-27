import type {ExactExchangeScope} from "./exactExchangeV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadLeaseV2} from "./kernelReadProjectionV2";
import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
export type QuantityMetric={method:"analytic_numeric"|"numeric_integral"|"certified_interval"|"numeric_interval"|"not_applicable"|"unavailable";value?:number;lower?:number;upper?:number};
export type QuantityMetrics={areaM2:QuantityMetric;volumeM3:QuantityMetric;lengthM:QuantityMetric;perimeterM:QuantityMetric;centroidM?:unknown};
type Name={id:string;name:string};
export type QuantityRow={id:string;rootId:string;rootName?:string;kind:string;name:string;objectId:string|null;entityId?:string;partId?:string|null;groups?:Name[];locked?:boolean;instancePath:string[];layer:(Name&{path:string[]})|null;material:(Name&{owner:string;kind:string})|null;definition:Name|null;metrics:QuantityMetrics};
export type QuantityCoverage=Record<"areaM2"|"volumeM3"|"lengthM"|"perimeterM",{available:number;unavailable:number;notApplicable:number}>;
export type QuantityGroup={kind:"layer"|"material"|"definition"|"group";id:string;name:string;rootCount:number;leafCount:number;metrics:QuantityMetrics;coverage?:QuantityCoverage};
export type ExactQuantityReportV2={schema:"tomo.quantities/1";documentId:string;revision:number;rootCount:number;leafCount:number;rows:QuantityRow[];groups:QuantityGroup[];skipped:{kind:string;id:string;reason:string;bodyId?:string|null}[];perimeterMeaning?:string;totals?:QuantityMetrics;coverage?:QuantityCoverage};
export type QuantityTarget={kind:"body"|"curve"|"point"|"instance"|"group";id:string}|{kind:"face"|"edge";bodyId:string;id:string};
export type QuantitySnapshot=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
type Point={x:number;y:number;z:number};
export type PointMeasurement={kind:"distance";start:Point;end:Point}|{kind:"angle";from1:Point;to1:Point;from2:Point;to2:Point};
export function collectQuantityTargets(s:QuantitySnapshot):QuantityTarget[]{
  const targets:QuantityTarget[]=[];
  const parts=s.subObjects??(s.body?.intent==="subObject"?[s.body.pick,...(s.body.previous?[s.body.previous]:[])]:[]);
  for(const p of parts)if(p.kind==="face"||p.kind==="edge")targets.push({kind:p.kind,bodyId:p.bodyId,id:p.id});
  if(s.body?.intent==="body")targets.push({kind:"body",id:s.body.pick.bodyId});
  for(const p of s.group?.bodies??[])targets.push({kind:"body",id:p.bodyId});
  for(const p of [...(s.curve?[s.curve]:[]),...(s.group?.curves??[])])targets.push({kind:"curve",id:p.entityId});
  for(const p of s.group?.points??[])targets.push({kind:"point",id:p.entityId});
  for(const id of s.drawingOccurrences??[])targets.push({kind:"instance",id});
  return [...new Map(targets.map(t=>[JSON.stringify(t),t])).values()];
}
export function formatQuantity(metric:QuantityMetric|undefined,power:1|2|3,units:MeasurementUnit):string{
  if((metric?.method==="certified_interval"||metric?.method==="numeric_interval")&&metric.lower!==undefined&&metric.upper!==undefined){
    const scale={m:1,mm:1000,cm:100,ft:1/0.3048,in:1/0.0254}[units]**power;
    return `[${metric.lower*scale}, ${metric.upper*scale}] ${units}${power===2?"²":power===3?"³":""}`;
  }
  return typeof metric?.value==="number"?formatMeasurement(metric.value,power,units):"—";
}
export async function queryQuantity(session:ExactExchangeScope,lease:KernelReadLeaseV2,input:object){
  const owner=session.active(),current=()=>{const now=session.current();return session.active()===owner&&now?.documentId===lease.documentId&&now.revision===lease.revision;};
  if(!owner||!current())return;
  const wire=await owner.client.send(JSON.stringify({protocolVersion:2,op:"inspect_mass_properties",documentId:lease.documentId,expectedRevision:lease.revision,...input}));
  if(wire.kind!=="reply"||!current())return;
  const r=JSON.parse(wire.output);
  if(!r.ok||r.protocolVersion!==2||r.documentId!==lease.documentId||r.revision!==lease.revision||r.result?.op!=="inspect_mass_properties")return;
  return r.result;
}
export async function readQuantities(session:ExactExchangeScope,lease:KernelReadLeaseV2,targets?:QuantityTarget[]):Promise<ExactQuantityReportV2|undefined>{
  const r=await queryQuantity(session,lease,targets===undefined?{}:{scope:{targets}});
  if(r?.report?.schema==="tomo.quantities/1")return {...r.report,documentId:lease.documentId,revision:lease.revision};
}
