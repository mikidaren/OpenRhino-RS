import type {M2Command,M2Ghost} from "./m2ToolPortsV2";

/** Lease-backed callers retain one active lease at a time. The controller's peek resolves only after
 * retiring its native lease. Passive reads coalesce with latest-wins and may retire immediately. */
export function createOrientedBoxDraftV2(ports:{
  current():boolean;
  peek(command:M2Command,signal?:AbortSignal):Promise<M2Ghost|undefined>;
  /** Only passive read jobs may release immediately and retain the last valid frame. */
  readOnly?:boolean;
  paint(ghost:M2Ghost|undefined):void;
}){
  let sequence=0,queued:{command:M2Command;sequence:number}|undefined,running:Promise<void>|undefined,closed=false,last="";
  let readAbort:AbortController|undefined;
  const drain=async()=>{
    while(!closed&&queued){
      const job=queued;queued=undefined;
      let ghost:M2Ghost|undefined;
      const abort=ports.readOnly?new AbortController():undefined;readAbort=abort;
      try { if(ports.current())ghost=await (abort?ports.peek(job.command,abort.signal):ports.peek(job.command)); } catch {/* failure is not a mesh fallback */}
      finally{readAbort=undefined;}
      if(!closed&&job.sequence===sequence&&ports.current())ports.paint(ghost);
    }
  };
  const schedule=()=>{
    if(running)return;
    running=Promise.resolve().then(drain).finally(()=>{running=undefined;if(!closed&&queued)schedule();});
  };
  return {
    hover(command:M2Command|undefined){
      if(closed)return;
      const key=command?JSON.stringify(command):"";
      if(key===last)return;
      last=key;sequence++;queued=command?{command,sequence}:undefined;
      if(!ports.readOnly||!command)ports.paint(undefined);
      if(queued)schedule();
    },
    async retire(){
      closed=true;sequence++;queued=undefined;ports.paint(undefined);
      if(ports.readOnly)readAbort?.abort();else await running;
    },
  };
}
