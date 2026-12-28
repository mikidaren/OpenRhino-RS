import {useEffect,useState} from "react";
import type {CSSProperties} from "react";
import {formatCoordinateTriple,formatMeasurement,type MeasurementUnit} from "../core/measurement";
import {t,type AppLanguage} from "../i18n";
import {leasedInspectorPick,type InspectExactMass,type InspectorMassV2,type InspectorPickV2} from "../app/inspectorMassV2";

type Report={pick:InspectorPickV2;reader:InspectExactMass;value:InspectorMassV2|undefined};
type Frame=(run:FrameRequestCallback)=>number;
type Defer=(run:()=>void)=>()=>void;
const afterDwell:Defer=run=>{const timer=setTimeout(run,160);return ()=>clearTimeout(timer);};
/** Start after selection paint. Abandon stale UI, not a dispatched command. */
export function observeInspectorMass(pick:InspectorPickV2,read:InspectExactMass,
  publish:(r:Report)=>void,frame:Frame,cancel:(handle:number)=>void,defer:Defer=afterDwell){
  let disposed=false,stopDwell:(()=>void)|undefined;
  // A short stable-pick dwell suppresses subdivisions while the user is
  // selecting or starting a drag. A Rust call already executing is not preemptible.
  let handle=frame(()=>{handle=frame(()=>{stopDwell=defer(()=>{
    if(disposed)return;
    void read(pick,()=>disposed).then(value=>{
      if(!disposed)publish({pick,reader:read,value});
    },()=>{if(!disposed)publish({pick,reader:read,value:undefined});});
  });});});
  return ()=>{disposed=true;cancel(handle);stopDwell?.();};
}
const row:CSSProperties={display:"flex",justifyContent:"space-between",alignItems:"baseline",gap:8,
  paddingBlock:4,borderBottom:"1px solid var(--line)"};
type DisplayProps={language:AppLanguage;units:MeasurementUnit;value:InspectorMassV2};
export function CertifiedMassRows({value,units,language}:DisplayProps){
  const label=(key:string)=>t(language,key);
  // Preserve Rust interval endpoints as serialized in SI. Rounding or
  // converting a certified limit may unintentionally narrow the interval.
  const range=(low:number,high:number,suffix:string)=>`[${low}, ${high}] ${suffix}`;
  const coords=(lo:readonly number[],hi:readonly number[])=>["X","Y","Z"].map((axis,i)=>
    `${axis} ${range(lo[i],hi[i],"m")}`).join("; ");
  const field=(id:string,key:string,text:string,method?:string)=>
    <div style={row} data-testid={id} data-method={method}><span>{label(key)}</span><span>{text}</span></div>;
  const unavailable=label("arch.massUnavailable"),interval=label("arch.massInterval");
  const a=value.areaM2,b=value.boundsM;
  return <>
    {field("mass-volume","arch.volume",value.volumeM3===null?unavailable:(value.volumeMethod==="numeric_integral"?"≈ ":"")+formatMeasurement(value.volumeM3,3,units),
      value.volumeM3===null?"unavailable":value.volumeMethod??"analytic_numeric")}
    {field("mass-area","arch.surfaceArea",a.method==="analytic_numeric"||a.method==="numeric_integral"?(a.method==="numeric_integral"?"≈ ":"")+formatMeasurement(a.value,2,units):
      a.method==="certified_interval"?interval+": "+range(a.lower,a.upper,"m²"):unavailable,a.method)}
    {field("mass-bounds-min","arch.massBoundsMin",!b?unavailable:b.method!=="certified_interval"?
      (b.method==="numeric_integral"?"≈ ":"")+formatCoordinateTriple(b.minLo,units):interval+": "+coords(b.minLo,b.minHi),b?.method??"unavailable")}
    {field("mass-bounds-max","arch.massBoundsMax",!b?unavailable:b.method!=="certified_interval"?
      (b.method==="numeric_integral"?"≈ ":"")+formatCoordinateTriple(b.maxHi,units):interval+": "+coords(b.maxLo,b.maxHi),b?.method??"unavailable")}
  </>;
}
export function ExactInspectorMassV2({pick,read,units,language}:{pick:InspectorPickV2;read?:InspectExactMass;
  units:MeasurementUnit;language:AppLanguage}){
  const [report,setReport]=useState<Report>();
  const eligible=!!read && leasedInspectorPick(pick);
  useEffect(()=>{
    if(!read || !eligible)return;
    return observeInspectorMass(pick,read,setReport,requestAnimationFrame,cancelAnimationFrame);
  },[pick,read,eligible]);
  // Effects clean up after the first render: never show an obsolete body,
  // revision or document's numbers even on that first render.
  const current=report?.pick===pick && report.reader===read?report:undefined;
  return <div data-testid="exact-mass-v2" aria-live="polite">
    {current?.value ? <CertifiedMassRows units={units} language={language} value={current.value}/> :
      <p style={{color:"var(--text-2)"}}>{t(language,eligible && !current?"arch.massCalculating":
        eligible?"arch.massUnavailable":"arch.exactMassHint")}</p>}
  </div>;
}
