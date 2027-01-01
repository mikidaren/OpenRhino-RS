import {isExactCurveEditV2,prepareExactCurveEditV2,JOIN_CURVES_DISPLAY_SEGMENT_LIMIT} from "./exactCurveEditV2";
import type {ExactEditAuthorityV2} from "./exactEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {MeasurementUnit} from "../core/measurement";
import type {M2Ghost,M2Command} from "./m2ToolPortsV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import {createSplitResultPreviewV2,type PreviewFrameV2} from "./splitResultPreviewV2";

type Ports={
  authority():ExactEditAuthorityV2|undefined;
  selected?():readonly ExactCurvePickV2[];
  mintId():string;
  execute(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string}>;
  peek(lease:ExactAuthoringLeaseV2,command:M2Command):Promise<M2Ghost|undefined>;
  paint(preview:(M2Ghost&PreviewFrameV2)|undefined):void;
  setPicking?(active:boolean):void;
  report(kind:"info"|"error"|"result",message:string):void;
};
type Draft={name:string;raw:string;units:MeasurementUnit;chart:KernelDisplayPlacementV2;lease:ExactAuthoringLeaseV2;
  ids:string[];output?:string;hovered?:string;confirming?:true;repick?:true};
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  !!a&&a.documentId===b.documentId&&a.revision===b.revision;
export function createExactCurveEditPickToolV2(ports:Ports){
  const preview=createSplitResultPreviewV2({observeFrame:true,paint:ports.paint,async peek(lease,command){
    const ghost=await ports.peek(lease,command);
    return same(ghost?.lease,lease)?ghost:undefined;
  }});
  let pending:Draft|undefined;
  const needed=(s:Draft)=>s.name==="JoinCurves"?JOIN_CURVES_DISPLAY_SEGMENT_LIMIT:
    s.name==="Offset2D"||s.name==="Trim2D"?1:2;
  const live=(d:Draft)=>pending===d&&same(ports.authority(),d.lease);
  function cancel(announce=true){
    if(!pending)return false;
    const {name}=pending;pending=undefined;preview.clear();ports.setPicking?.(false);
    if(announce)ports.report("info","Exact "+name+": selection cancelled. No geometry changed.");
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactCurveEditV2(name))return false;
    cancel(false);
    const authority=ports.authority();
    if(!authority){ports.report("error","Exact "+name+": no active Rust curve document.");return true;}
    const d:Draft=pending={name,raw,units,chart,lease:{documentId:authority.documentId,revision:authority.revision},ids:[]};
    ports.setPicking?.(true);
    const pre=[...new Set((ports.selected?.()??[]).filter(hit=>valid(d,hit)).map(hit=>hit.entityId))];
    if(name==="JoinCurves"&&pre.length>JOIN_CURVES_DISPLAY_SEGMENT_LIMIT){
      cancel(false);
      ports.report("error",`JoinCurves: ${pre.length} selected curves exceed the complete display capacity of ${JOIN_CURVES_DISPLAY_SEGMENT_LIMIT} straight segments. Use smaller ordered groups or native CLI. No geometry changed.`);
      return true;
    }
    if(pre.length<=needed(d))d.ids=pre;
    const selected=d.ids.length>=(name==="JoinCurves"?2:needed(d));
    if(selected)refresh(d,d.ids);
    ports.report("info",name==="JoinCurves"
      ?"Exact JoinCurves: select curves in order, then press Enter. Esc cancels."
      :selected?"Exact "+name+": Enter accepts the preview. Esc cancels."
      :"Exact "+name+": click "+(needed(d)===1?"the curve":d.ids.length?"the next curve":"both curves in order")+". Esc cancels.");
    return true;
  }
  function prepare(d:Draft,ids:string[]){
    return prepareExactCurveEditV2(d.name,d.raw,d.units,{...d.lease,ids},ports.authority(),d.chart,
      ()=>d.output??=ports.mintId());
  }
  function refresh(d:Draft,ids:string[]){
    const prepared=prepare(d,ids);
    if(prepared.kind==="ready")preview.show(d.lease,prepared.command,[],()=>live(d));
    else preview.clear();
  }
  async function commit(d:Draft){
    if(pending!==d)return false;
    if(d.confirming)return true;
    const prepared=prepare(d,d.ids);
    if(prepared.kind!=="ready"){
      cancel(false);
      ports.report("error","Exact "+d.name+": "+(prepared.kind==="rejected"?prepared.reason:"unsupported")+". No geometry changed.");return true;
    }
    d.confirming=true;
    preview.confirm(d.lease,prepared.command,[],()=>live(d));
    await preview.settled();
    if(!live(d)){if(pending===d)cancel(false);return true;}
    const frame=preview.frame();
    if(!frame){
      d.confirming=undefined;d.repick=true;d.hovered=undefined;preview.clear();
      ports.report("error","Exact "+d.name+": the kernel did not supply a displayable preview. Pick another curve or press Esc.");
      return true;
    }
    // Wait for a genuine viewport opportunity. Visible geometry draws first;
    // a certified native result offscreen never requires a second gesture.
    await frame.done;
    if(frame.status==="retired"||!live(d)){if(pending===d)cancel(false);return true;}
    cancel(false);
    try{
      const result=await ports.execute(d.lease,prepared.command);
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
  function fixed(d:Draft){return d.repick?d.ids.slice(0,-1):d.ids;}
  function hovering(){return !!pending&&!pending.confirming&&pending.name!=="JoinCurves"&&fixed(pending).length===needed(pending)-1;}
  function hover(hit?:ExactCurvePickV2){
    const d=pending;if(!d||!hovering())return;
    const ids=fixed(d);
    if(!hit||!valid(d,hit)||ids.includes(hit.entityId)){
      if(d.hovered!==undefined){d.hovered=undefined;preview.clear();}
      return;
    }
    if(d.hovered===hit.entityId)return;
    d.hovered=hit.entityId;refresh(d,[...ids,hit.entityId]);
  }
  async function pick(hit:ExactCurvePickV2){
    const d=pending;if(!d)return false;
    if(d.confirming)return true;
    if(!valid(d,hit)){
      cancel(false);ports.report("error","Exact "+d.name+": selection expired. No geometry changed.");return true;
    }
    const ids=d.name==="JoinCurves"?d.ids:fixed(d);
    if(ids.includes(hit.entityId))return true;
    if(ids.length>=needed(d)){
      if(d.name==="JoinCurves")ports.report("error",`JoinCurves: the complete display supports ${JOIN_CURVES_DISPLAY_SEGMENT_LIMIT} straight segments. Confirm this group or cancel and select smaller groups.`);
      return true;
    }
    d.ids=[...ids,hit.entityId];d.repick=undefined;
    if(d.name==="JoinCurves"){
      if(d.ids.length>=2)refresh(d,[...d.ids]);return true;
    }
    if(d.ids.length!==needed(d))return true;
    // Freeze this physical pick, including a preview already queued by hover.
    // The same click publishes after its final curve is actually drawn.
    return commit(d);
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
