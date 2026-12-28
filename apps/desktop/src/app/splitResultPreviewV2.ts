import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {M2Command,M2Ghost} from "./m2ToolPortsV2";
export type PreviewFrameV2={rendered?():void;frameUnavailable?():void};
export type SplitPreviewPortV2={observeFrame?:true;peek(lease:ExactAuthoringLeaseV2,c:M2Command,kinds:readonly ("curve"|"body")[]):Promise<M2Ghost|undefined>;
  paint(g:(M2Ghost&PreviewFrameV2)|undefined):void};
type Frame={ghost:M2Ghost;status:"pending"|"drawn"|"unavailable"|"retired";
  done:Promise<void>;drawn:Promise<boolean>;retire():void};
type Candidate={lease:ExactAuthoringLeaseV2;cmd:M2Command;kinds:readonly ("curve"|"body")[];live:()=>boolean;frame?:Frame};

/** The first draw opportunity can finish without a visible result. Only the
 * actual Three draw certifies presentation; retirement releases either wait. */
export function paintPreviewFrameV2(paint:SplitPreviewPortV2["paint"],ghost:M2Ghost|undefined):Frame|undefined{
  if(!ghost||!(ghost.bodies.length+ghost.curves.length+ghost.points.length)){paint(ghost);return;}
  let opportunity!:()=>void,drawn!:(visible:boolean)=>void;
  const frame:Frame={ghost,status:"pending",done:new Promise<void>(done=>{opportunity=done;}),
    drawn:new Promise<boolean>(done=>{drawn=done;}),retire(){
    frame.status="retired";opportunity();drawn(false);
  }};
  paint({...ghost,rendered(){
    if(frame.status!=="retired"){frame.status="drawn";opportunity();drawn(true);}
  },frameUnavailable(){
    if(frame.status==="pending"){frame.status="unavailable";opportunity();}
  }});
  return frame;
}

export async function waitForPreviewDrawV2(frame:Frame,onUnavailable:()=>void):Promise<boolean>{
  if(frame.status==="pending")await frame.done;
  if(frame.status==="unavailable")onUnavailable();
  return frame.drawn;
}

/** Move/add/remove cutters rapidly without competing for the authoring lease. */
export function createSplitResultPreviewV2(p:SplitPreviewPortV2|undefined){
  let serial=0,flight:Promise<void>|undefined,next:(()=>Promise<void>)|undefined;
  let latest:Candidate|undefined;
  function clear(){serial++;latest?.frame?.retire();latest=undefined;next=undefined;p?.paint(undefined);}
  function paint(candidate:Candidate,ghost:M2Ghost|undefined){
    if(p?.observeFrame)candidate.frame=paintPreviewFrameV2(p.paint,ghost);
    else p?.paint(ghost);
  }
  function show(lease:ExactAuthoringLeaseV2,cmd:M2Command,kinds:readonly ("curve"|"body")[],live:()=>boolean,retain=false){
    if(!p)return;
    latest?.frame?.retire();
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
      if(latest.frame?.status==="unavailable"){const ghost=latest.frame.ghost;latest.frame.retire();paint(latest,ghost);}
    }else show(lease,cmd,kinds,live);
  }
  return {clear,show,confirm,settled:()=>flight,frame:()=>latest?.frame};
}
