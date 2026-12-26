import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {M2Command,M2Ghost} from "./m2ToolPortsV2";
export type SplitPreviewPortV2={peek(lease:ExactAuthoringLeaseV2,c:M2Command,kinds:readonly ("curve"|"body")[]):Promise<M2Ghost|undefined>;paint(g:M2Ghost|undefined):void};
/** Move/add/remove cutters rapidly without competing for the authoring lease. */
export function createSplitResultPreviewV2(p:SplitPreviewPortV2|undefined){
  let serial=0,flight:Promise<void>|undefined,next:(()=>Promise<void>)|undefined;
  function clear(){serial++;next=undefined;p?.paint(undefined);}
  function show(lease:ExactAuthoringLeaseV2,cmd:M2Command,kinds:readonly ("curve"|"body")[],live:()=>boolean,retain=false){
    if(!p)return;
    if(!retain)p.paint(undefined);
    const ticket=++serial;
    next=async()=>{
      if(!live())return;
      let ghost:M2Ghost|undefined;
      try{ghost=await p.peek(lease,cmd,kinds);}catch{/* failed certificate is not a preview */}
      if(ticket===serial&&live())p.paint(ghost);
    };
    if(!flight)flight=(async()=>{while(next){const job=next;next=undefined;await job();}})().finally(()=>{flight=undefined;});
  }
  return {clear,show,settled:()=>flight};
}
