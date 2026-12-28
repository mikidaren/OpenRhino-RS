import {canonicalMillimetrePoint} from "../core/architecturalMillimetres";
import type {MeasurementUnit} from "../core/measurement";
import type {CPlanePt} from "../viewport/cplane";
import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {alongRay,binaryMetres,exactBinaryMetres,metricLiteral,subtract,wholeMm,type Length,type Vector} from "./exactMoveLengthV2";

export type ExactMoveMm = {type:"move_mm";body:string;world_displacement_mm:CPlanePt};
export const hasMmSuffix = (text:string)=>/mm\b/i.test(text);
const tupleHint="enter three valid lengths, e.g. r600mm,0,0";
const rangeHint="enter an exactly representable metre displacement or bounded whole millimetres";
function tuple(s:string,unit:MeasurementUnit):Vector|null{
  const parts=s.split(",").map(t=>metricLiteral(t,unit));
  return parts.length===3&&parts.every(v=>v!==null)?parts as Vector:null;
}
export function exactMmMoveCommand(delta:Vector,selection:ExactBatchSelectionV2,view:KernelReadProjectionV2){
  if(!delta.some(([v])=>v!==0n))return "choose a nonzero displacement";
  if(!selection.targets.length||view.documentGraph?.status==="unavailable")return "no current exact targets";
  // Prefer the general rigid-placement operation whenever it carries every
  // component losslessly: a cylinder or off-mm-grid box need not be rebaked.
  const metres=delta.map(exactBinaryMetres);
  if(metres.every(v=>v!==null)){
    const [x,y,z]=metres as CPlanePt;
    return {type:"transform_batch",targets:selection.targets,transform:{kind:"move",world_displacement:{x,y,z}}} as const;
  }
  const mm=delta.map(wholeMm);
  if(!mm.every(v=>v!==null))return rangeHint;
  const body=selection.bodies[0]?.bodyId;
  if(!body||selection.targets.length!==1||selection.targets[0]?.id!==body||
    view.documentGraph?.objects.some(o=>o.entityId===body)) {
    // Authored and heterogeneous selections use the same engineering-
    // tolerance placement path as interactive Move. Preserve the strict
    // integer-millimetre contract for the original loose single-body route.
    const [x,y,z]=(mm as CPlanePt).map(v=>v/1000);
    return {type:"transform_batch",targets:selection.targets,transform:{kind:"move",world_displacement:{x:x!,y:y!,z:z!}}} as const;
  }
  return {type:"move_mm",body,world_displacement_mm:mm as CPlanePt} satisfies ExactMoveMm;
}
// Delta components follow the project unit unless suffixed; unlike bare interactive coordinates.
export function explicitMoveDelta(raw:string,selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,unit:MeasurementUnit){
  const delta=tuple(raw,unit);
  return delta?exactMmMoveCommand(delta,selection,view):tupleHint;
}
function anchorLength(value:number):Length{
  const mm=canonicalMillimetrePoint([value,0,0]);
  return mm?[BigInt(mm[0]),1000n]:binaryMetres(value);
}
export function moveMmGesture(raw:string,base:CPlanePt|undefined,cursor:CPlanePt,unit:MeasurementUnit,engineeringDirection=false):
  string|{base:CPlanePt}|{delta:Vector}{
  const text=raw.trim();
  if(text.includes(",")){
    const relative=/^[r@]/i.test(text),point=tuple(text.replace(/^[rw@]/i,""),unit);
    if(!point)return tupleHint;
    if(base)return {delta:relative?point:point.map((v,i)=>subtract(v,anchorLength(base[i]!))) as Vector};
    if(relative)return "pick a base point before a relative move";
    const values=point.map(v=>{const x=exactBinaryMetres(v),mm=wholeMm(v);return x??(mm===null?null:mm/1000);});
    return values.every(x=>x!==null)?{base:values as CPlanePt}:rangeHint;
  }
  if(!base)return "pick or enter the base point first";
  const distance=metricLiteral(text,unit);
  if(!distance)return tupleHint;
  const ray=cursor.map((x,i)=>subtract(binaryMetres(x),binaryMetres(base[i]!))) as Vector;
  const delta=alongRay(ray,distance);
  if(delta)return {delta};
  // A physical direction is usually not rational (mouse projection or a
  // rotated CPlane). Native batch placements accept finite unit directions.
  if(engineeringDirection){
    const d=cursor.map((v,i)=>v-base[i]!);const norm=Math.hypot(...d);
    const metres=Number(distance[0])/Number(distance[1]);
    if(norm>0&&Number.isFinite(norm)&&Number.isFinite(metres))
      return {delta:d.map(v=>binaryMetres(v/norm*metres)) as Vector};
  }
  return "this direction cannot certify the requested distance; enter a relative vector instead";
}
