import {isExactCurveEditV2,prepareExactCurveEditV2} from "./exactCurveEditV2";
import type {ExactEditAuthorityV2} from "./exactEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {MeasurementUnit} from "../core/measurement";
import type {M2Ghost,M2Command} from "./m2ToolPortsV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";

type Ports={
  authority():ExactEditAuthorityV2|undefined;
  mintId():string;
  execute(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string}>;
  peek?(lease:ExactAuthoringLeaseV2,command:M2Command):Promise<M2Ghost|undefined>;
  paint?(preview:M2Ghost|undefined):void;
  report(kind:"info"|"error"|"result",message:string):void;
};
type Draft={name:string;raw:string;units:MeasurementUnit;chart:KernelDisplayPlacementV2;lease:ExactAuthoringLeaseV2;ids:string[];output?:string;seq:number;candidateKey?:string;preview?:{key:string;command:M2Command;shown:boolean}};
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  !!a&&a.documentId===b.documentId&&a.revision===b.revision;
export function createExactCurveEditPickToolV2(ports:Ports){
  let pending:Draft|undefined,flight=Promise.resolve();
  const needed=(s:Draft)=>s.name==="JoinCurves"?256:
    s.name==="Offset2D"||s.name==="Trim2D"?1:2;
  function cancel(announce=true){
    if(!pending)return false;
    const {name}=pending;pending=undefined;ports.paint?.(undefined);
    if(announce)ports.report("info","Exact "+name+": selection cancelled. No geometry changed.");
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactCurveEditV2(name))return false;
    cancel(false);
    const authority=ports.authority();
    if(!authority){ports.report("error","Exact "+name+": no active Rust curve document.");return true;}
    pending={name,raw,units,chart,lease:{documentId:authority.documentId,revision:authority.revision},ids:[],seq:0};
    ports.report("info",name==="JoinCurves"
      ?"Exact JoinCurves: click curves in order, then press Enter. Esc cancels."
      :"Exact "+name+": click "+(needed(pending)===1?"the curve":"both curves in order")+". Esc cancels.");
    return true;
  }
  function prepare(d:Draft,ids:string[]){
    return prepareExactCurveEditV2(d.name,d.raw,d.units,{...d.lease,ids},ports.authority(),d.chart,
      ()=>d.output??=ports.mintId());
  }
  const key=(ids:string[])=>JSON.stringify(ids);
  function refresh(d:Draft,ids:string[]){
    if(!ports.peek)return;
    const k=key(ids);if(d.candidateKey===k)return;d.candidateKey=k;
    const seq=++d.seq,prepared=prepare(d,ids);
    d.preview=undefined;
    if(prepared.kind!=="ready"){ports.paint?.(undefined);return;}
    const task=async()=>{
      if(pending!==d||d.seq!==seq||!same(ports.authority(),d.lease))return;
      const ghost=await ports.peek!(d.lease,prepared.command).catch(()=>undefined);
      if(pending!==d||d.seq!==seq||!same(ports.authority(),d.lease))return;
      d.preview={key:key(ids),command:prepared.command,shown:!!ghost&&same(ghost.lease,d.lease)};
      ports.paint?.(d.preview.shown?ghost:undefined);
    };
    flight=flight.then(task,task);
  }
  async function commit(d:Draft){
    if(pending!==d)return false;
    await flight;
    if(pending!==d)return true;
    const prepared=prepare(d,d.ids);
    const cmd=d.preview?.key===key(d.ids)?d.preview.command:prepared.kind==="ready"?prepared.command:undefined;
    cancel(false);
    if(prepared.kind!=="ready"||!cmd){
      ports.report("error","Exact "+d.name+": "+(prepared.kind==="rejected"?prepared.reason:"unsupported")+". No geometry changed.");return true;
    }
    try{
      const result=await ports.execute(d.lease,cmd);
      ports.report(result.kind==="published"?"result":"error",result.kind==="published"
        ?"Exact "+d.name+": published."
        :"Exact "+d.name+": "+(result.code??result.kind)+". No mesh fallback was used.");
    }catch{ports.report("error","Exact "+d.name+": could not verify the edit.");}
    return true;
  }
  function valid(d:Draft,hit:ExactCurvePickV2){
    const authority=ports.authority();
    return same(authority,d.lease)&&same(hit,d.lease)&&authority?.entities.get(hit.entityId)?.kind==="curve";
  }
  function hovering(){return !!pending&&pending.name!=="JoinCurves"&&pending.ids.length===needed(pending)-1;}
  function hover(hit?:ExactCurvePickV2){
    const d=pending;if(!d||!hovering())return;
    if(!hit||!valid(d,hit)||d.ids.includes(hit.entityId)){
      d.seq++;d.candidateKey=undefined;d.preview=undefined;ports.paint?.(undefined);return;
    }
    const ids=[...d.ids,hit.entityId];
    if(d.preview?.key!==key(ids))refresh(d,ids);
  }
  async function pick(hit:ExactCurvePickV2){
    const d=pending;if(!d)return false;
    if(!valid(d,hit)){
      cancel(false);ports.report("error","Exact "+d.name+": selection expired. No geometry changed.");return true;
    }
    if(d.ids.includes(hit.entityId)||d.ids.length>=needed(d))return true;
    d.ids.push(hit.entityId);
    if(d.name==="JoinCurves"){
      if(d.ids.length>=2)refresh(d,[...d.ids]);return true;
    }
    if(d.ids.length!==needed(d))return true;
    // A normal hover followed by click retains the selected native candidate.
    // On a click without hover give the user the same candidate to inspect.
    if(!ports.peek||d.preview?.key===key(d.ids)&&d.preview.shown)return commit(d);
    refresh(d,[...d.ids]);await flight;
    if(pending===d)ports.report("info",d.preview?.shown
      ?"Exact "+d.name+": Enter accepts the preview. Esc cancels."
      :"Exact "+d.name+": native preview unavailable. Enter applies the edit; Esc cancels.");
    return true;
  }
  async function finish(){
    const d=pending;if(!d)return false;
    if(d.name==="JoinCurves"&&d.ids.length<2){ports.report("info","Exact JoinCurves: select at least two curves in order.");return true;}
    if(d.name!=="JoinCurves"&&d.ids.length!==needed(d))return false;
    return commit(d);
  }
  return {start,cancel,pick,finish,hover,hovering,active:()=>!!pending,
    awaitingConfirmation:()=>!!pending&&(pending.name==="JoinCurves"||pending.ids.length===needed(pending))};
}
