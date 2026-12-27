import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {isExactEdgeFeatureV2,readExactEdgeFeatureLengthV2,type ExactEdgeFeatureNameV2,type ExactEdgeFeatureBatchV2} from "./exactSolidFeatureV2";
import type {KernelDisplayPickV2} from "./kernelReadProjectionV2";
import type {MeasurementUnit} from "../core/measurement";

type PickMode="add"|"remove"|"replace";
type Phase="edge"|"adjust";
type Ports={
  current():ExactAuthoringLeaseV2|undefined;selected():readonly KernelDisplayPickV2[];
  owns(pick:KernelDisplayPickV2):boolean;publish(picks:readonly KernelDisplayPickV2[]):boolean;
  prepare(name:ExactEdgeFeatureNameV2,value:number,picks:readonly KernelDisplayPickV2[]):ExactEdgeFeatureBatchV2|undefined;
  stage(name:ExactEdgeFeatureNameV2,command:ExactEdgeFeatureBatchV2,picks:readonly KernelDisplayPickV2[],live:()=>boolean,done:()=>void):boolean;
  cancelPreview():void;mode(phase:Phase|undefined):void;
  report(level:"info"|"error",message:string):void;
};
type Draft={name:ExactEdgeFeatureNameV2;units:MeasurementUnit;lease:ExactAuthoringLeaseV2;allow:()=>boolean;edges:KernelDisplayPickV2[];
  phase:Phase;distance?:number;generation:number;staged:boolean};
const key=(p:KernelDisplayPickV2)=>JSON.stringify([p.bodyId,p.kind,p.id]);
/** Ordered component collection and dimensions. Geometry/rounding and the only
 * mutation are native; the replacement preview owns paint and confirmation. */
export function createExactEdgeFeatureToolV2(p:Ports){
  let draft:Draft|undefined;
  const alive=(d:Draft)=>draft===d&&d.allow()&&p.current()?.documentId===d.lease.documentId&&p.current()?.revision===d.lease.revision;
  const eligible=(pick:KernelDisplayPickV2)=>pick.kind==="edge"&&p.owns(pick);
  const dimension=(d:Draft)=>d.name==="FilletEdge"?"radius":"distance";
  const hint=(d:Draft)=>p.report("info",d.name+": "+(d.phase==="edge"?
    `Select edges (${d.edges.length}); enter ${dimension(d)} or press Enter to finish selecting.`:
    d.distance===undefined?`Enter a positive ${dimension(d)} (e.g. 200mm).`:
      `Review the ${dimension(d)} preview; enter a new value or press Enter to confirm.`));
  function close(announce=false){
    const d=draft;if(!d)return false;draft=undefined;p.mode(undefined);
    if(d.staged)p.cancelPreview();
    if(announce)p.report("info",d.name+": cancelled.");
    return true;
  }
  function currentOrCancel(d:Draft){
    if(alive(d))return true;
    close(false);p.report("info",d.name+": selection changed; start the command again.");return false;
  }
  function stage(d:Draft){
    if(!currentOrCancel(d)||!d.edges.length||d.distance===undefined)return;
    if(!d.edges.every(eligible)){close(false);p.report("info",d.name+": selected edges changed; choose them again.");return;}
    const command=p.prepare(d.name,d.distance,d.edges);
    if(!command){p.report("error",d.name+": cannot prepare these edges; check the selection and value.");return;}
    const serial=++d.generation;
    const stillCurrent=()=>alive(d)&&serial===d.generation;
    d.phase="adjust";d.staged=true;p.mode("adjust");
    if(!p.stage(d.name,command,d.edges,stillCurrent,()=>{
      if(draft===d&&serial===d.generation){draft=undefined;p.mode(undefined);}
    }))p.report("info",d.name+": preview unavailable; adjust the value or choose the edges again.");
  }
  function text(raw:string){
    const d=draft;if(!d)return false;
    const value=readExactEdgeFeatureLengthV2(d.name,raw,d.units);
    if(value===undefined)return false;
    if(!currentOrCancel(d))return true;
    if(value===null){p.report("info",d.name+": enter a positive "+dimension(d)+", e.g. 200mm.");return true;}
    d.distance=value;
    if(d.phase==="adjust"&&d.edges.length)stage(d);else hint(d);
    return true;
  }
  function pick(hits:readonly KernelDisplayPickV2[],mode:PickMode){
    const d=draft;if(!d)return false;
    if(!currentOrCancel(d))return true;
    if(d.phase!=="edge"){hint(d);return true;}
    if(!hits.every(eligible)){p.report("info",d.name+": pick editable native edges.");return true;}
    const old=d.edges,next=new Map((mode==="replace"?[]:old).map(pick=>[key(pick),pick]));
    for(const hit of hits){const k=key(hit);if(mode==="remove")next.delete(k);else if(!next.has(k))next.set(k,hit);}
    const edges=[...next.values()];
    if(edges.length===old.length&&edges.every((v,i)=>v===old[i]))return true;
    if(p.publish(edges)){d.edges=edges;hint(d);}
    return true;
  }
  function finish(){
    const d=draft;if(!d)return false;
    if(!currentOrCancel(d))return true;
    if(!d.edges.length){hint(d);return true;}
    d.phase="adjust";p.mode("adjust");
    if(d.distance!==undefined)stage(d);else hint(d);
    return true;
  }
  return {
    start(name:string,raw:string,units:MeasurementUnit,allow=()=>true){
      if(!isExactEdgeFeatureV2(name))return false;
      close(false);
      const lease=p.current();if(!lease||!allow()){p.report("info",name+": open a document and choose editable exact edges.");return true;}
      const edges=[...new Map(p.selected().filter(eligible).map(hit=>[key(hit),hit])).values()];
      if(!p.publish(edges)){p.report("info",name+": selection changed; choose the edges again.");return true;}
      const d:Draft=draft={name,units,lease,allow,edges,phase:edges.length?"adjust":"edge",generation:0,staged:false};
      p.mode(d.phase);
      if(!raw.trim()||!text(raw))hint(d);
      return true;
    },
    active:()=>!!draft,picking:()=>draft?.phase==="edge",pick,text,finish,cancel:close,
    invalidate(){if(draft&&!alive(draft))close(false);},
  };
}
