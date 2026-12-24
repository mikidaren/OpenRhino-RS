import type {M2Command,M2Ghost} from "./m2ToolPortsV2";

/** One preview lease at a time. The controller's peek resolves only after
 * retiring its native lease; no stale projection or interleaved execute. */
export function createOrientedBoxDraftV2(ports:{
  current():boolean;
  peek(command:M2Command):Promise<M2Ghost|undefined>;
  paint(ghost:M2Ghost|undefined):void;
}){
  let sequence=0,queued:{command:M2Command;sequence:number}|undefined,running:Promise<void>|undefined,closed=false,last="";
  const drain=async()=>{
    while(!closed&&queued){
      const job=queued;queued=undefined;
      let ghost:M2Ghost|undefined;
      try { if(ports.current())ghost=await ports.peek(job.command); } catch {/* failure is not a mesh fallback */}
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
      ports.paint(undefined);
      if(queued)schedule();
    },
    async retire(){
      closed=true;sequence++;queued=undefined;ports.paint(undefined);
      await running;
    },
  };
}
