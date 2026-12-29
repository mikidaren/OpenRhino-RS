import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPickV2} from "./kernelReadProjectionV2";
import type {MeasurementUnit} from "../core/measurement";
import {isExactSolidBatchFeatureV2,readExactSolidBatchInputV2,type ExactSolidBatchFeatureNameV2,type ExactSolidBatchFeatureCommandV2,type SolidBatchInputV2} from "./exactSolidBatchFeatureV2";

export type ExactSolidFeatureHitV2=Readonly<{intent:"body"|"subObject";pick:KernelDisplayPickV2}>;
type Mode="add"|"remove"|"replace"|"toggle";
type Phase="body"|"face"|"adjust";
type Ports={
  current():ExactAuthoringLeaseV2|undefined;selected():readonly ExactSolidFeatureHitV2[];
  owns(hit:ExactSolidFeatureHitV2):boolean;publish(hits:readonly ExactSolidFeatureHitV2[]):boolean;
  prepare(name:ExactSolidBatchFeatureNameV2,input:SolidBatchInputV2,hits:readonly ExactSolidFeatureHitV2[]):ExactSolidBatchFeatureCommandV2|undefined;
  stage(name:ExactSolidBatchFeatureNameV2,command:ExactSolidBatchFeatureCommandV2,hits:readonly ExactSolidFeatureHitV2[],current:()=>boolean,done:()=>void):boolean;
  cancelPreview():void;mode(phase:Phase|undefined):void;
  report(level:"info"|"error",message:string):void;
};
type Draft={name:ExactSolidBatchFeatureNameV2;units:MeasurementUnit;lease:ExactAuthoringLeaseV2;allow:()=>boolean;
  hits:ExactSolidFeatureHitV2[];phase:Phase;input:SolidBatchInputV2;generation:number;staged:boolean};
export const solidFeatureHitKeyV2=(h:ExactSolidFeatureHitV2)=>JSON.stringify([h.intent,h.pick.bodyId,h.intent==="body"?"":h.pick.kind,h.intent==="body"?"":h.pick.id]);
export function createExactSolidBatchToolV2(p:Ports){
  let draft:Draft|undefined;
  const live=(d:Draft)=>draft===d&&d.allow()&&p.current()?.documentId===d.lease.documentId&&p.current()?.revision===d.lease.revision;
  const valid=(name:ExactSolidBatchFeatureNameV2,h:ExactSolidFeatureHitV2)=>p.owns(h)&&
    (h.intent==="body"||name==="Shell"&&h.pick.kind==="face"||name==="Cap"&&(h.pick.kind==="face"||h.pick.kind==="edge"));
  function close(announce=false){const d=draft;if(!d)return false;draft=undefined;p.mode(undefined);if(d.staged)p.cancelPreview();if(announce)p.report("info",d.name+": cancelled.");return true;}
  function check(d:Draft){if(live(d))return true;close();p.report("info",d.name+": document or view changed; select the objects again.");return false;}
  const hasValue=(d:Draft)=>d.name==="Cap"||d.input.value!==undefined;
  const hint=(d:Draft)=>p.report("info",d.name+": "+(d.phase!=="adjust"?
    d.name==="Shell"?"Select bodies for closed shells or Ctrl+Shift opening faces ("+d.hits.length+"); press Enter when finished.":
      "Select editable "+(d.name==="Cap"?"open sheets":"solids")+" ("+d.hits.length+"); press Enter when finished.":
    hasValue(d)?"Review the native preview; "+(d.name==="Cap"?"":"enter a new value or ")+"press Enter to confirm.":
      d.name==="Shell"?"Enter positive wall thickness, e.g. 200mm.":"Enter positive or negative offset, e.g. -200mm."));
  function stage(d:Draft){
    if(!check(d)||!d.hits.length||!hasValue(d))return;
    if(!d.hits.every(h=>valid(d.name,h))){close();p.report("info",d.name+": selected objects changed; choose them again.");return;}
    const command=p.prepare(d.name,d.input,d.hits);
    if(!command){p.report("info",d.name+": check selected bodies/opening faces and the dimension.");return;}
    const serial=++d.generation;d.phase="adjust";d.staged=true;p.mode("adjust");
    const current=()=>live(d)&&d.generation===serial;
    if(!p.stage(d.name,command,d.hits,current,()=>{if(draft===d&&d.generation===serial){draft=undefined;p.mode(undefined);}}))
      p.report("info",d.name+": preview did not start; adjust the value or select the objects again.");
  }
  function text(raw:string){
    const d=draft;if(!d||d.name==="Cap")return false;
    const value=readExactSolidBatchInputV2(d.name,raw,d.units);if(value===undefined)return false;
    if(!check(d))return true;
    if(value===null){p.report("info",d.name+": enter a "+(d.name==="Shell"?"positive thickness":"nonzero signed offset")+", e.g. 200mm.");return true;}
    d.input={...d.input,...value};
    if(d.phase==="adjust"&&d.hits.length&&hasValue(d))stage(d);else hint(d);
    return true;
  }
  function pick(hits:readonly ExactSolidFeatureHitV2[],mode:Mode){
    const d=draft;if(!d)return false;if(!check(d))return true;
    if(d.phase==="adjust"&&d.name!=="Shell"){hint(d);return true;}
    if(!hits.every(h=>valid(d.name,h))){p.report("info",d.name+": select editable native "+(d.name==="Shell"?"bodies or opening faces":"bodies")+".");return true;}
    const next=new Map((mode==="replace"?[]:d.hits).map(h=>[solidFeatureHitKeyV2(h),h]));
    for(const hit of hits){
      const key=solidFeatureHitKeyV2(hit);
      if(mode==="remove"||mode==="toggle"&&next.has(key))next.delete(key);
      else if(!next.has(key))next.set(key,hit);
    }
    const selected=[...next.values()];
    if(selected.length===d.hits.length&&selected.every((v,i)=>v===d.hits[i]))return true;
    if (p.publish(selected)) {
      d.hits = selected;
      if (d.phase === "adjust" && d.name === "Shell" && hasValue(d)) stage(d);
      else hint(d);
    }
    return true;
  }
  function finish(){
    const d=draft;if(!d)return false;if(!check(d))return true;
    if(!d.hits.length){hint(d);return true;}
    d.phase="adjust";p.mode("adjust");if(hasValue(d))stage(d);else hint(d);return true;
  }
  return {
    start(name:string,raw:string,units:MeasurementUnit,allow=()=>true){
      if(!isExactSolidBatchFeatureV2(name))return false;
      close();const lease=p.current();
      if(!lease||!allow()){p.report("info",name+": open a native document and choose editable objects.");return true;}
      const pre=[...new Map(p.selected().filter(h=>valid(name,h)).map(h=>[solidFeatureHitKeyV2(h),h])).values()];
      if(!p.publish(pre)){p.report("info",name+": selection changed; select objects again.");return true;}
      const d:Draft=draft={name,units,lease,allow,hits:pre,input:{},phase:pre.length?"adjust":name==="Shell"?"face":"body",generation:0,staged:false};
      p.mode(d.phase);
      if(d.name==="Cap"){
        if(raw.trim()){hint(d);return true;}
        if(pre.length)stage(d);else hint(d);
      }else if(!raw.trim()||!text(raw))hint(d);
      return true;
    },
    active:()=>!!draft,picking:()=>!!draft&&(draft.phase!=="adjust"||draft.name==="Shell"),wantsFaces:()=>draft?.phase==="face"||(draft?.name==="Shell"&&draft?.phase==="adjust"),wantsEdges:()=>draft?.name==="Cap"&&draft.phase!=="adjust",
    pick,text,finish,cancel:close,invalidate(){if(draft&&!live(draft))close();}
  };
}
