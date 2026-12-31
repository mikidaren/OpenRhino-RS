import type { MeasurementUnit } from "../core/measurement";
import type { InteractiveSessionState } from "../types/blueprint";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelDisplayPickV2 } from "./kernelReadProjectionV2";
import type { bindExactSubobjectEditV2 } from "./exactSubobjectEditV2";

export const isExactSingleComponentCommandV2=(name:string):name is "MoveEdge"|"OffsetFace"=>name==="MoveEdge"||name==="OffsetFace";
type Name="MoveEdge"|"OffsetFace";
type Component="edge"|"face";
type Ports={
  current():ExactAuthoringLeaseV2|undefined; selected():readonly KernelDisplayPickV2[];
  owns(pick:KernelDisplayPickV2):boolean; publish(pick:KernelDisplayPickV2):boolean; clearSelection?():void;
  prepare:ReturnType<typeof bindExactSubobjectEditV2>["prepare"];
  execute(lease:ExactAuthoringLeaseV2,command:object):Promise<{kind:string;code?:string}>;
  mode(kind:Component|undefined):void; notify(level:"info"|"error"|"result",message:string):void;
  session():InteractiveSessionState|null; setSession(next:InteractiveSessionState|null):void;
  retain():()=>void;
};
type Draft={name:Name;kind:Component;units:MeasurementUnit;lease:ExactAuthoringLeaseV2;allow:()=>boolean;
  pick?:KernelDisplayPickV2;argument:string;pointSession?:InteractiveSessionState;base?:[number,number,number];busy:boolean};

/** Select one authenticated component, then reuse the exact existing native
 * preparer. The component mode ends before acquiring displacement points. */
export function createExactSingleComponentToolV2(p:Ports){
  let draft:Draft|undefined;
  const live=(d:Draft)=>draft===d&&d.allow()&&p.current()?.documentId===d.lease.documentId&&p.current()?.revision===d.lease.revision;
  const target=(d:Draft,hit:KernelDisplayPickV2)=>hit.kind===d.kind&&p.owns(hit);
  function close(announce=false){
    const d=draft;if(!d)return false;draft=undefined;p.mode(undefined);
    if(d.pointSession&&p.session()===d.pointSession)p.setSession(null);
    if(announce)p.notify("info",d.name+": cancelled.");return true;
  }
  function valid(d:Draft){if(live(d))return true;close();p.notify("info",d.name+": document changed; choose the target again.");return false;}
  function prompt(d:Draft){
    p.notify("info",d.name+": "+(!d.pick?"select one native "+d.kind+".":d.name==="MoveEdge"?
      (d.base?"pick the destination point or enter Delta=x,y,z.":"pick a base point or enter Delta=x,y,z."):"enter signed Distance (e.g. -200mm)."));
  }
  function pointMode(d:Draft){
    if(d.name!=="MoveEdge")return;
    const s:InteractiveSessionState={commandName:d.name,stepIndex:d.base?1:0,options:{},pickedPoints:d.base?[d.base]:[],
      prompt:d.base?"MoveEdge: destination point or Delta=x,y,z":"MoveEdge: base point or Delta=x,y,z",
      selectedTargetIds:[],canFinishWithEnter:false,pickConstraint:{kind:"cplane"},
      exactDocumentPoint(pt,source){
        if(p.session()!==s||source?.session!==s||!valid(d)||d.busy)return;
        if(!d.base){d.base=[...pt];pointMode(d);return;}
        const delta=pt.map((n,i)=>n-d.base![i]!);
        void commit(d,"Delta="+delta.map(n=>n+"m").join(","));
      },
      exactDocumentText:raw=>text(raw),exactDocumentFinish:()=>prompt(d),exactDocumentCancel:()=>{if(draft===d)close();}};
    d.pointSession=s;p.setSession(s);
  }
  async function commit(d:Draft,raw:string){
    if(!valid(d)||d.busy||!d.pick)return;
    const prepared=p.prepare(d.name,raw,d.units,{intent:"subObject",picks:[d.pick]});
    if(prepared.kind!=="ready"||prepared.documentId!==d.lease.documentId||prepared.expectedRevision!==d.lease.revision){
      p.notify("info",d.name+": invalid "+(d.name==="MoveEdge"?"displacement":"distance")+"; enter a nonzero value.");return;
    }
    if(!target(d,d.pick)){close();return;}
    d.busy=true;const release=p.retain();
    try{
      const result=await p.execute(d.lease,prepared.command);
      if(result.kind==="published"){p.notify("result",d.name+": published.");if(draft===d)close();}
      else {release();p.notify("error",d.name+": "+(result.code??result.kind)+".");if(draft===d&&!d.pointSession)pointMode(d);}
    }catch{release();p.notify("error",d.name+": edit not confirmed.");if(draft===d&&!d.pointSession)pointMode(d);}
    finally{d.busy=false;}
  }
  function select(d:Draft,hit:KernelDisplayPickV2){
    if(!valid(d)||!target(d,hit)||!p.publish(hit))return;
    d.pick=hit;p.mode(undefined);
    if(d.argument)void commit(d,d.argument);
    if(!d.busy){pointMode(d);prompt(d);}
  }
  function text(raw:string){
    const d=draft;if(!d)return false;
    const trimmed=raw.trim(),key=d.name==="MoveEdge"?"Delta":"Distance";
    if(trimmed&&!new RegExp("^(?:"+key+"\\s*=|[+\\-.\\d])","i").test(trimmed))return false;
    if(!valid(d)||d.busy)return true;
    if(!trimmed){prompt(d);return true;}
    d.argument=trimmed.includes("=")?trimmed:key+"="+trimmed;
    if(d.pick)void commit(d,d.argument);else prompt(d);
    return true;
  }
  return {start(name:string,raw:string,units:MeasurementUnit,allow=()=>true){
    if(!isExactSingleComponentCommandV2(name))return false;
    close();const lease=p.current();if(!lease||!allow()){p.notify("info",name+": open an editable native document.");return true;}
    const argument=raw.trim(),key=name==="MoveEdge"?"Delta":"Distance";
    const d:Draft=draft={name,kind:name==="MoveEdge"?"edge":"face",units,lease,allow,argument:argument&&!argument.includes("=")?key+"="+argument:argument,busy:false};
    const selected=p.selected().filter(hit=>target(d,hit));
    if(selected.length===1)select(d,selected[0]!);else{p.clearSelection?.();p.mode(d.kind);prompt(d);}
    return true;
  },active:()=>!!draft,picking:()=>!!draft&&!draft.pick,pick(hits:readonly KernelDisplayPickV2[],mode:"add"|"remove"|"replace"){
    const d=draft;if(!d)return false;if(!d.pick&&mode!=="remove"&&hits.length===1)select(d,hits[0]!);return true;
  },text,finish(){if(!draft)return false;prompt(draft);return true;},cancel:close,
  invalidate(){if(draft&&!draft.busy&&!live(draft))close();}};
}
