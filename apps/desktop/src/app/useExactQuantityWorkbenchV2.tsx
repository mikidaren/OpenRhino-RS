import {useCallback,useEffect,useRef,useState,useSyncExternalStore} from "react";
import type {AppLanguage} from "../i18n";
import {formatCoordinateTriple,formatMeasurement,type MeasurementUnit} from "../core/measurement";
import type {ExactExchangeScope} from "./exactExchangeV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {DocumentStore} from "./documentStore";
import type {CommandLog} from "./commands/dispatch/commandContracts";
import {collectQuantityTargets,formatQuantity,readQuantities,type ExactQuantityReportV2,type QuantityTarget} from "./exactQuantitiesV2";
import type {useExactAngleAppToolV2} from "./exactAngleAppToolV2";
import {exactAngleInputV2} from "./exactMeasurementV2";
import {exactDistanceInputV2} from "../rhino/distanceExplicit";
import {queryQuantity} from "./exactQuantitiesV2";
import {saveNativeTakeoffReport} from "./exactTakeoffExportV2";

type Ports={exactV2:ExactExchangeScope;exactPicks:ReturnType<typeof createExactInteractionSelectionV2>;documentStore:Pick<DocumentStore<unknown>,"subscribe"|"revision">;units:MeasurementUnit;selectedMeshIdsRef:{readonly current:readonly string[]};selectedCurveIdsRef:{readonly current:readonly string[]};lang:AppLanguage;log:CommandLog;exactAngle:ReturnType<typeof useExactAngleAppToolV2>};
function selectionTargets(props:Ports,snapshot=props.exactPicks.get()):QuantityTarget[]{
  const lease=props.exactV2.current(),view=snapshot.view;
  const native=view&&lease&&(view.documentId!==lease.documentId||view.revision!==lease.revision)?[]:collectQuantityTargets(snapshot);
  return [...new Map([...native,...props.selectedMeshIdsRef.current.map(id=>({kind:"body" as const,id})),...props.selectedCurveIdsRef.current.map(id=>({kind:"curve" as const,id}))].map(t=>[JSON.stringify(t),t])).values()];
}
const names=new Set(["Area","Volume","Length","MassProperties","MassProps","Takeoff","BOQ"]);
type Scope={name:string;all:boolean;documentId:string;targets:QuantityTarget[]};
export function useExactQuantityWorkbenchV2(props:Ports){
  const live=useRef(props);live.current=props;
  const [scope,setScope]=useState<Scope>();
  const open=useCallback((name="Takeoff")=>{
    const p=live.current,lease=p.exactV2.current();if(!p.exactV2.active())return false; if(!lease){p.log("info","Model is loading; retry Takeoff.");return true;}
    const targets=selectionTargets(p);
    setScope({name,documentId:lease.documentId,all:!targets.length,targets});
    return true;
  },[]);
  const route=useCallback((parsed:{spec:{name:string};rawArgs:string},authorized?:()=>boolean)=>{
    const p=live.current,name=parsed.spec.name;
    if(!p.exactV2.active()||authorized?.()===false)return;
    if(name==="Distance"||name==="Angle"){
      if(!parsed.rawArgs.trim()){p.exactAngle.start(name);return Promise.resolve();}
      const measurement=name==="Distance"?exactDistanceInputV2(parsed.rawArgs,p.units):exactAngleInputV2(parsed.rawArgs,p.units),lease=p.exactV2.current();
      if(!measurement||!lease)return;
      return queryQuantity(p.exactV2,lease,{measurement}).then(r=>{
        if(!r?.measurement)return;
        p.log("result",name==="Distance"?"Exact Distance: "+formatMeasurement(r.measurement.metres,1,p.units):"Exact Angle: "+r.measurement.degrees+"°.");
      });
    }
    if(names.has(name)&&open(name))return Promise.resolve();
  },[open]);
  return {open,route,panel:scope?<QuantityPanel props={props} scope={scope} close={()=>setScope(undefined)}/>:null,inspect:props.exactV2};
}
const quantityButtonStyle={background:"var(--bg-3)",color:"var(--text-0)",border:"1px solid var(--line-strong)"};
function QuantityPanel({props,scope,close}:{props:Ports;scope:Scope;close:()=>void}){
  const live=useRef(props);live.current=props;
  const [answer,setAnswer]=useState<{key:string;report:ExactQuantityReportV2}>();
  const [failure,setFailure]=useState<{key:string;message:string}>();
  const snapshot=useSyncExternalStore(props.exactPicks.subscribe,props.exactPicks.get);
  useSyncExternalStore(props.documentStore.subscribe,()=>props.documentStore.revision);
  const retained=useRef({scope,targets:scope.targets});
  if(retained.current.scope!==scope)retained.current={scope,targets:scope.targets};
  const selected=selectionTargets(props,snapshot);
  if(selected.length)retained.current.targets=selected;
  const targets=scope.all?undefined:retained.current.targets;
  const lease=props.exactV2.current(),key=JSON.stringify([lease?.documentId,lease?.revision,scope,targets]);
  useEffect(()=>{
    if(!scope||!lease||scope.documentId!==lease.documentId)return;
    let alive=true;
    void readQuantities(live.current.exactV2,lease,targets).then(report=>{
      if(!alive)return; if(!report){setFailure({key,message:"Native quantity read unavailable."});return;}
      setAnswer({key,report});
      const metric=scope.name==="Area"?"areaM2":scope.name==="Volume"?"volumeM3":scope.name==="Length"?"lengthM":undefined;
      const value=metric&&report.totals?.[metric];
      live.current.log("result",scope.name+": "+(value?formatQuantity(value,metric==="areaM2"?2:metric==="volumeM3"?3:1,live.current.units):`${report.rows.length} native measurements, ${report.skipped.length} skipped.`));
    }).catch(e=>{if(alive){setFailure({key,message:String(e)});live.current.log("error",scope.name+": "+String(e));}});
    return()=>{alive=false;};
  },[key]);
  const report=answer?.key===key?answer.report:undefined;
  const save=(format:"csv"|"json")=>{if(report)void saveNativeTakeoffReport(report,props.units,format,props.lang).then(r=>props.log(r.ok?"result":r.code==="saveCancelled"?"info":"error",r.ok?"Takeoff: "+(r.delivery==="savedVerified"?"Saved and verified ":"Download requested ")+r.filename:r.message));};
  return lease?.documentId===scope.documentId?<aside aria-label="Native quantity report" style={{position:"absolute",right:8,top:48,zIndex:15,maxHeight:"65%",maxWidth:"75%",overflow:"auto",background:"var(--bg-2)",color:"var(--text-0)",padding:12,border:"1px solid var(--line)"}}>
    <header><strong>{scope.name}</strong> <button style={quantityButtonStyle} aria-label="Close quantity report" onClick={close}>×</button></header>
    {report?<><p>{report.rootCount} roots · {report.leafCount} components · {report.skipped.length} skipped</p>
      <button style={quantityButtonStyle} onClick={()=>save("csv")}>Export CSV</button>{" "}
      <button style={quantityButtonStyle} onClick={()=>save("json")}>Export JSON</button>
      <QuantityTable report={report} units={props.units}/>{report.skipped.length>0&&<details><summary>Skipped objects</summary>{report.skipped.map((s,i)=><div key={i}>{s.id}: {s.reason}</div>)}</details>}{report.coverage&&Object.entries(report.coverage).some(([,c])=>c.unavailable>0)&&<p>Partial quantities: {Object.entries(report.coverage).filter(([,c])=>c.unavailable>0).map(([name,c])=>name+": "+c.unavailable+" unavailable").join("; ")}</p>}
    </>:<p>{failure?.key===key?failure.message:"Measuring native geometry…"}</p>}
  </aside>:null;
}
export function QuantityTable({report,units}:{report:ExactQuantityReportV2;units:MeasurementUnit}){
  const entries=[...report.rows,...report.groups,...(report.totals?[{name:"Grand Total",metrics:report.totals}]:[])];
  return <table><thead><tr><th>Object / group</th><th>Area</th><th>Volume</th><th>Length</th><th>Perimeter</th><th>Centroid</th></tr></thead><tbody>
    {entries.map((o,i)=><tr key={i}><td>{o.name}{"kind" in o?" ("+o.kind+")":""}</td><td>{formatQuantity(o.metrics.areaM2,2,units)}</td><td>{formatQuantity(o.metrics.volumeM3,3,units)}</td><td>{formatQuantity(o.metrics.lengthM,1,units)}</td><td>{formatQuantity(o.metrics.perimeterM,1,units)}</td><td>{Array.isArray(o.metrics.centroidM)?formatCoordinateTriple(o.metrics.centroidM,units):"—"}</td></tr>)}
  </tbody></table>;
}
