import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
import type {ExactCurvePickV2,ExactCurveHitV2} from "../viewport/kernelReadDisplay";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {isExactPickedCornerV2,planExactPickedCornerV2,updateExactCornerOptionsV2,
  type ExactCornerCommandV2,type ExactCornerCurveV2,type ExactCornerOptionsV2,type ExactPickedCornerNameV2} from "./exactCurveEditV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelLineRenderCacheV2} from "./kernelReadProjectionV2";

type Receipt={kind:string;code?:string;message?:string};
export type ExactCornerPreviewV2=Readonly<{lease:ExactAuthoringLeaseV2;cache:KernelCurveRenderCacheV2}>;
type Ports={
  current:()=>ExactAuthoringLeaseV2|undefined;
  resolve:(pick:ExactCurvePickV2)=>KernelLineRenderCacheV2|undefined;
  mintId:()=>string;
  execute:(lease:ExactAuthoringLeaseV2,command:ExactCornerCommandV2)=>Promise<Receipt>;
  peek:(lease:ExactAuthoringLeaseV2,connector:string,command:ExactCornerCommandV2)=>Promise<{cache?:KernelCurveRenderCacheV2}>;
  paint:(preview:ExactCornerPreviewV2|undefined)=>void;
  report:(kind:"info"|"error"|"result",message:string)=>void;
};
type Draft={name:ExactPickedCornerNameV2;lease:ExactAuthoringLeaseV2;units:MeasurementUnit;chart:KernelDisplayPlacementV2;
  connector:string;options:ExactCornerOptionsV2;first?:ExactCurveHitV2;committing?:boolean};
const defaults={first:2,second:2,trim:true,join:false};
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  a?.documentId===b.documentId&&a.revision===b.revision;

export function createExactCornerToolV2(ports:Ports){
  let draft:Draft|undefined;
  let candidate:ExactCurveHitV2|undefined;
  let latest:{draft:Draft;key:string;command:ExactCornerCommandV2}|undefined;
  let running:Promise<void>|undefined;
  const live=(d:Draft)=>draft===d&&same(ports.current(),d.lease);
  const length=(d:Draft,value:number)=>formatMeasurement(value,1,d.units);
  const describe=(d:Draft)=>d.name+": pick the "+(d.first?"second":"first")+" straight line on the side to keep. "+
    (d.name==="Fillet"?"Radius="+length(d,d.options.first):"Distances="+length(d,d.options.first)+","+length(d,d.options.second))+
    ", Trim="+(d.options.trim?"Yes":"No")+", Join="+(d.options.join?"Yes":"No")+".";
  const prompt=(d:Draft)=>ports.report("info",describe(d));
  function clearHover(){
    if(!latest)return;
    latest=undefined;ports.paint(undefined);
  }
  function cancel(announce=true){
    if(!draft)return false;
    const d=draft;draft=undefined;candidate=undefined;clearHover();
    if(announce)ports.report("info",d.name+": cancelled. No geometry changed.");
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactPickedCornerV2(name))return false;
    cancel(false);
    const lease=ports.current(),options=updateExactCornerOptionsV2(name,defaults,raw,units);
    if(!lease){ports.report("error",name+": no active exact document.");return true;}
    if(!options){ports.report("error",name+": invalid radius, distances or Yes/No option.");return true;}
    draft={name,lease,units,chart,connector:ports.mintId(),options};
    prompt(draft);return true;
  }
  function text(raw:string){
    const d=draft;
    if(!d||!raw.trim()||!/^(?:[+\-.\d]|(?:radius|distances|distancea|distanceb|trim|join)\b)/i.test(raw.trim()))return false;
    if(d.committing){ports.report("info",d.name+": finishing the current corner.");return true;}
    const next=updateExactCornerOptionsV2(d.name,d.options,raw,d.units);
    if(!next){ports.report("error",d.name+": enter a positive length (or two comma-separated distances), Trim=Yes/No, or Join=Yes/No.");return true;}
    d.options=next;prompt(d);
    void hover(candidate);
    return true;
  }
  function source(d:Draft,h:ExactCurveHitV2):ExactCornerCurveV2|undefined{
    if(!same(h.pick,d.lease))return;
    const cache=ports.resolve(h.pick);
    return cache?{cache,point:h.point}:undefined;
  }
  function plan(d:Draft,h:ExactCurveHitV2){
    const a=d.first&&source(d,d.first),b=source(d,h);
    return a&&b?planExactPickedCornerV2(d.name,d.options,a,b,d.chart,d.connector):undefined;
  }
  function hover(h?:ExactCurveHitV2){
    const d=draft;candidate=h;
    const resolution=d&&h&&!d.committing&&live(d)?plan(d,h):undefined;
    const command=resolution?.kind==="ready"?resolution.command:undefined;
    if(!d||!command){clearHover();return running;}
    const key=JSON.stringify(command);
    if(latest?.key===key)return running;
    const queued={draft:d,key,command};latest=queued;
    ports.paint(undefined);
    // At most one request in flight. A newer hover position/option replaces,
    // rather than queues behind, the previous pending candidate.
    if(!running){
      running=(async()=>{
        for(let item=latest;item;){
          let result:Awaited<ReturnType<Ports["peek"]>>={};
          try{result=await ports.peek(item.draft.lease,item.draft.connector,item.command);}catch{/* preview stays empty */}
          if(latest===item){
            if(result.cache&&live(item.draft)&&!item.draft.committing)
              ports.paint({lease:item.draft.lease,cache:result.cache});
            break;
          }
          item=latest;
        }
      })().finally(()=>{running=undefined;});
    }
    return running;
  }
  async function pick(h:ExactCurveHitV2){
    const d=draft;if(!d)return false;
    if(d.committing)return true;
    if(!live(d)){cancel(false);ports.report("error",d.name+": selection expired. No geometry changed.");return true;}
    if(!source(d,h)){ports.report("info",d.name+": pick an editable exact straight line.");return true;}
    if(!d.first){d.first=h;prompt(d);return true;}
    const resolution=plan(d,h);
    if(resolution?.kind!=="ready"){
      clearHover();
      ports.report("info",d.name+": "+(resolution?.reason??"the first line is no longer available")+". No geometry changed.");
      return true;
    }
    const cmd=resolution.command;
    d.committing=true;clearHover();await running;
    if(!live(d)||!source(d,h)||!source(d,d.first)){
      if(draft===d)cancel(false);
      return true;
    }
    try{
      const result=await ports.execute(d.lease,cmd);
      if(draft!==d)return true;
      if(result.kind==="published"){
        cancel(false);ports.report("result",d.name+": exact corner created. Undo restores the original lines.");
      }else{
        d.committing=false;
        ports.report("error",d.name+": "+(result.code??result.kind)+(result.message?": "+result.message:"")+". Exact corner was not confirmed.");
      }
    }catch{
      if(draft===d){d.committing=false;ports.report("error",d.name+": could not verify the exact corner.");}
    }
    return true;
  }
  function finish(){
    if(!draft)return false;
    if(!draft.committing)prompt(draft);
    return true;
  }
  return {start,cancel,text,pick,hover,finish,active:()=>!!draft,hovering:()=>!!draft?.first&&!draft.committing};
}
