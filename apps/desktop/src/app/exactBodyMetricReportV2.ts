import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
import {createInspectorMassReaderV2,type InspectorMassV2} from "./inspectorMassV2";
import type {createExactAppSessionV2,ExactV2PickSelection} from "./exactAppSessionV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";

type Name="Area"|"Volume"|"MassProperties";
type Ports=Readonly<{
  name:Name;raw:string;units:MeasurementUnit;
  operation:Pick<ReturnType<typeof createExactAppSessionV2>,"active"|"current">;
  view:Pick<ReturnType<typeof bindKernelViewportV2>,"view"|"bodyEditSelection">|undefined;
  selection:ExactV2PickSelection|undefined;
  readSelection?:()=>ExactV2PickSelection|undefined;
  authorized?:()=>boolean;
  report:(level:"info"|"error"|"result",text:string)=>void;
}>;
const unavailable="unavailable";
// No units conversion or rounding of certified endpoints. Keep the
// engine's SI binary64 values (round-trip decimal) rather than a midpoint.
const range=(lo:number,hi:number,suffix:string)=>"["+String(lo)+", "+String(hi)+"] "+suffix;
function nativeNumber(value:number,power:1|2|3,units:MeasurementUnit){
  const formatted=formatMeasurement(value,power,units);
  // Even a valid finite SI value may overflow or round to zero after a
  // unit scale. In that case the original SI scalar is still available.
  const invalid=/^(?:NaN|[-+]?Infinity|—)\s/.test(formatted)||(value!==0&&/^-?0\s/.test(formatted));
  return invalid?String(value)+" "+(power===1?"m":power===2?"m²":"m³"):formatted;
}
function nativePoint(v:readonly [number,number,number],units:MeasurementUnit){
  return "("+v.map(n=>nativeNumber(n,1,units)).join(", ")+")";
}
function areaText(a:InspectorMassV2["areaM2"],units:MeasurementUnit){
  return a.method==="certified_interval"?"certified interval "+range(a.lower,a.upper,"m²"):
    a.method==="analytic_numeric"?nativeNumber(a.value,2,units):unavailable;
}
function boundsText(b:InspectorMassV2["boundsM"],units:MeasurementUnit){
  if(!b)return unavailable;
  if(b.method==="analytic_numeric")return nativePoint(b.minLo,units)+" to "+nativePoint(b.maxHi,units);
  const point=(lo:typeof b.minLo,hi:typeof b.minHi)=>"("+lo.map((n,i)=>range(n,hi[i],"m")).join(", ")+")";
  return "certified intervals "+point(b.minLo,b.minHi)+" to "+point(b.maxLo,b.maxHi);
}

/** Inspect one selected whole native body through its current minted proof.
 * Certified area/bounds may exist for an open shell with no volume. A closed
 * body's legacy read-only mass receipt may additionally certify its centroid. */
export async function reportExactBodyMetricV2({name,raw,units,operation,view,selection,readSelection,authorized,report}:Ports){
  const owner=operation.active(),lease=operation.current(),pick=selection?.pick;
  if(raw.trim()||selection?.intent!=="body"||selection.previous||!view||!pick||
     view.view.documentGraph?.status==="unavailable"||!view.bodyEditSelection(pick)?.targets.some(t=>t.kind==="body"&&t.bodyId===pick.bodyId)){
    report("error",name+": select one whole exact body, not a face or edge.");return;
  }
  const current=()=>{
    const now=operation.current();
    return !!owner&&!!lease&&owner===operation.active()&&owner.controller.canSave()&&
      now?.documentId===lease.documentId&&now.revision===lease.revision&&
      view.view.documentId===lease.documentId&&view.view.revision===lease.revision&&
      pick.documentId===lease.documentId&&pick.revision===lease.revision&&
      authorized?.()!==false&&(!readSelection||readSelection()===selection)&&
      !!view.bodyEditSelection(pick)?.targets.some(t=>t.kind==="body"&&t.bodyId===pick.bodyId);
  };
  const changed=()=>report("info",name+": selection or document changed; measure again.");
  if(!owner||!lease||!current()){changed();return;}
  const inspection=await createInspectorMassReaderV2(operation,view)(pick,()=>!current());
  if(!current()){changed();return;}
  if(!inspection){report("error",name+": Rust could not certify the selected body. No display approximation was used.");return;}
  const area=areaText(inspection.areaM2,units),volume=inspection.volumeM3===null?unavailable:nativeNumber(inspection.volumeM3,3,units);
  if(name==="Area"||name==="Volume"){
    const metric=name==="Area"?area:volume;
    report(metric===unavailable?"info":"result","Exact "+name+": "+metric+".");return;
  }
  let centroid=unavailable;
  if(inspection.volumeM3!==null){
    // Do not ask the closed-solid measurement API for an open shell.
    // This is a read-only execute reply: the controller requires unchanged
    // base/current revision and validates the native centroid and extrema.
    const result=await owner.controller.queryMeasurement(lease,{kind:"body",metric:"mass_properties",entityId:pick.bodyId});
    if(!current()){changed();return;}
    if(result.kind==="measurement"&&result.measurement.kind==="body"&&result.measurement.metric==="mass_properties"){
      const c=result.measurement.value.centroidM;
      centroid=nativePoint([c.x,c.y,c.z],units);
    }
  }
  report("result","Exact MassProperties: area "+area+"; volume "+volume+"; centroid "+centroid+
    "; bounds "+boundsText(inspection.boundsM,units)+".");
}
