import {isExactCurveEditV2,prepareExactCurveEditV2} from "./exactCurveEditV2";
import type {ExactEditAuthorityV2} from "./exactEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {MeasurementUnit} from "../core/measurement";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";

type Ports={
  authority():ExactEditAuthorityV2|undefined;
  mintId():string;
  execute(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string}>;
  report(kind:"info"|"error"|"result",message:string):void;
};
type Draft={name:string;raw:string;units:MeasurementUnit;chart:KernelDisplayPlacementV2;lease:ExactAuthoringLeaseV2;ids:string[]};
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  !!a&&a.documentId===b.documentId&&a.revision===b.revision;
export function createExactCurveEditPickToolV2(ports:Ports){
  let pending:Draft|undefined;
  const needed=(s:Draft)=>s.name==="JoinCurves"?256:
    s.name==="Offset2D"||s.name==="Trim2D"?1:2;
  function cancel(announce=true){
    if(!pending)return false;
    const {name}=pending;pending=undefined;
    if(announce)ports.report("info","Exact "+name+": selection cancelled. No geometry changed.");
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactCurveEditV2(name))return false;
    cancel(false);
    const authority=ports.authority();
    if(!authority){ports.report("error","Exact "+name+": no active Rust curve document.");return true;}
    pending={name,raw,units,chart,lease:{documentId:authority.documentId,revision:authority.revision},ids:[]};
    ports.report("info",name==="JoinCurves"
      ?"Exact JoinCurves: click curves in order, then press Enter. Esc cancels."
      :"Exact "+name+": click "+(needed(pending)===1?"the curve":"both curves in order")+". Esc cancels.");
    return true;
  }
  async function commit(d:Draft){
    if(pending!==d)return false;
    pending=undefined;
    const selection={...d.lease,ids:d.ids};
    const prepared=prepareExactCurveEditV2(d.name,d.raw,d.units,selection,ports.authority(),d.chart,ports.mintId);
    if(prepared.kind!=="ready"){
      ports.report("error","Exact "+d.name+": "+(prepared.kind==="rejected"?prepared.reason:"unsupported")+". No geometry changed.");return true;
    }
    try{
      const result=await ports.execute(d.lease,prepared.command);
      ports.report(result.kind==="published"?"result":"error",result.kind==="published"
        ?"Exact "+d.name+": published."
        :"Exact "+d.name+": "+(result.code??result.kind)+". No mesh fallback was used.");
    }catch{ports.report("error","Exact "+d.name+": could not verify the edit.");}
    return true;
  }
  async function pick(hit:ExactCurvePickV2){
    const d=pending;if(!d)return false;
    const authority=ports.authority();
    if(!same(authority,d.lease)||!same(hit,d.lease)||authority?.entities.get(hit.entityId)?.kind!=="curve"){
      cancel(false);ports.report("error","Exact "+d.name+": selection expired. No geometry changed.");return true;
    }
    if(!d.ids.includes(hit.entityId)&&d.ids.length<needed(d))d.ids.push(hit.entityId);
    if(d.name!=="JoinCurves"&&d.ids.length===needed(d))return commit(d);
    return true;
  }
  async function finish(){
    if(!pending||pending.name!=="JoinCurves")return false;
    if(pending.ids.length<2){ports.report("info","Exact JoinCurves: select at least two curves in order.");return true;}
    return commit(pending);
  }
  return {start,cancel,pick,finish,awaitingConfirmation:()=>pending?.name==="JoinCurves"};
}
