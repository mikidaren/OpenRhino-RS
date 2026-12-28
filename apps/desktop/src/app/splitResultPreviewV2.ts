import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {M2Command,M2Ghost} from "./m2ToolPortsV2";
export type PreviewFrameV2={rendered?():void;frameUnavailable?():void};
export type SplitPreviewPortV2={observeFrame?:true;peek(lease:ExactAuthoringLeaseV2,c:M2Command,kinds:readonly ("curve"|"body")[]):Promise<M2Ghost|undefined>;
  paint(g:(M2Ghost&PreviewFrameV2)|undefined):void};
type Frame={ghost:M2Ghost;status:"pending"|"drawn"|"unavailable";done:Promise<void>;unavailable():void};
type Candidate={lease:ExactAuthoringLeaseV2;cmd:M2Command;kinds:readonly ("curve"|"body")[];live:()=>boolean;frame?:Frame};

/** A drawable candidate is ready when its actual Three draw (or an unavailable
 * frame) is reported. A candidate already drawn needs no further frame. */
export function paintPreviewFrameV2(paint:SplitPreviewPortV2["paint"],ghost:M2Ghost|undefined):Frame|undefined{
  if(!ghost||!(ghost.bodies.length+ghost.curves.length+ghost.points.length)){paint(ghost);return;}
  let resolve!:()=>void;
  const frame:Frame={ghost,status:"pending",done:new Promise<void>(done=>{resolve=done;}),unavailable(){
    if(frame.status==="pending"){frame.status="unavailable";resolve();}
  }};
  paint({...ghost,rendered(){frame.status="drawn";resolve();},frameUnavailable:frame.unavailable});
  return frame;
}

/** Move/add/remove cutters rapidly without competing for the authoring lease. */
export function createSplitResultPreviewV2(p:SplitPreviewPortV2|undefined){
  let serial=0,flight:Promise<void>|undefined,next:(()=>Promise<void>)|undefined;
  let latest:Candidate|undefined;
  function clear(){serial++;latest?.frame?.unavailable();latest=undefined;next=undefined;p?.paint(undefined);}
  function paint(candidate:Candidate,ghost:M2Ghost|undefined){
    if(p?.observeFrame)candidate.frame=paintPreviewFrameV2(p.paint,ghost);
    else p?.paint(ghost);
  }
  function show(lease:ExactAuthoringLeaseV2,cmd:M2Command,kinds:readonly ("curve"|"body")[],live:()=>boolean,retain=false){
    if(!p)return;
    latest?.frame?.unavailable();
    if(!retain)p.paint(undefined);
    const ticket=++serial;
    const candidate:Candidate=latest={lease,cmd,kinds,live};
    next=async()=>{
      if(!candidate.live()){if(latest===candidate)latest=undefined;return;}
      let ghost:M2Ghost|undefined;
      try{ghost=await p.peek(lease,cmd,kinds);}catch{/* failed certificate is not a preview */}
      if(ticket===serial){
        if(candidate.live())paint(candidate,ghost);
        else latest=undefined;
      }
    };
    if(!flight)flight=(async()=>{while(next){const job=next;next=undefined;await job();}})().finally(()=>{flight=undefined;});
  }
  function confirm(lease:ExactAuthoringLeaseV2,cmd:M2Command,kinds:readonly ("curve"|"body")[],live:()=>boolean){
    // Enter freezes the chosen draft, including any native preview already
    // queued for it. A merely hovered Trim candidate is not the chosen draft.
    if(latest?.lease===lease&&latest.kinds.length===kinds.length&&latest.kinds.every((k,i)=>k===kinds[i])&&
      (latest.cmd===cmd||JSON.stringify(latest.cmd)===JSON.stringify(cmd))){
      latest.live=live;
      // A prior offscreen frame doesn't certify a later confirmation.
      if(latest.frame?.status==="unavailable")paint(latest,latest.frame.ghost);
    }else show(lease,cmd,kinds,live);
  }
  return {clear,show,confirm,settled:()=>flight,presented:()=>latest?.frame?.done};
}
