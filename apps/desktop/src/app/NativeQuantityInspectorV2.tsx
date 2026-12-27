import {useEffect,useState} from "react";
import type {ExactExchangeScope} from "./exactExchangeV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {formatCoordinateTriple,type MeasurementUnit} from "../core/measurement";
import {collectQuantityTargets,formatQuantity,readQuantities,type ExactQuantityReportV2,type QuantitySnapshot} from "./exactQuantitiesV2";
export function NativeQuantityInspector({session,view,snapshot,units}:{session:ExactExchangeScope;view:KernelReadProjectionV2;snapshot:QuantitySnapshot;units?:MeasurementUnit}){
  const targets=snapshot.view===view?collectQuantityTargets(snapshot):[];
  const key=JSON.stringify([view.documentId,view.revision,targets]);
  const [state,setState]=useState<{key:string;report:ExactQuantityReportV2}>();
  useEffect(()=>{
    if(!targets.length)return;
    let live=true;
    const timer=setTimeout(()=>void readQuantities(session,view,targets).then(report=>{if(live&&report)setState({key,report});}).catch(()=>{}),160);
    return()=>{live=false;clearTimeout(timer);};
  },[key]);
  if(!targets.length||state?.key!==key)return null;
  return <section aria-label="Native selection quantities"><strong>Native quantities</strong>{state.report.rows.map((row,i)=><div key={i}>
    <div>{row.name}</div><div>Area: {formatQuantity(row.metrics.areaM2,2,units??"m")}</div><div>Volume: {formatQuantity(row.metrics.volumeM3,3,units??"m")}</div><div>Length: {formatQuantity(row.metrics.lengthM,1,units??"m")}</div><div>Perimeter: {formatQuantity(row.metrics.perimeterM,1,units??"m")}</div>{Array.isArray(row.metrics.centroidM)&&<div>Centroid: {formatCoordinateTriple(row.metrics.centroidM,units??"m")}</div>}
  </div>)}{state.report.skipped.length>0&&<div>{state.report.skipped.length} skipped</div>}</section>;
}
