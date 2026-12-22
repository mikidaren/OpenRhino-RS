import type {EditHit} from "./orderedExactEditV2";
import type {M2Command,M2PickMode,M2ToolPorts} from "./m2ToolPortsV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {MeasurementUnit} from "../core/measurement";

export function createM2SelectionToolV2(p:M2ToolPorts,prepare:(name:string,id:string,hits:EditHit[])=>M2Command|undefined) {
  type Draft={name:string;hits:EditHit[];lease:NonNullable<ReturnType<M2ToolPorts["current"]>>;id:string;allow:()=>boolean;busy:boolean;n:number};
  let d:Draft|undefined,wanted:{s:Draft;cmd:M2Command;n:number}|undefined,flight:Promise<void>|undefined;
  const live=(s:Draft)=>d===s&&s.allow()&&p.current()?.documentId===s.lease.documentId&&p.current()?.revision===s.lease.revision&&s.hits.every(h=>h.owns());
  function build(s:Draft){try{return prepare(s.name,s.id,s.hits);}catch{return undefined;}}
  const tell=(s:Draft)=>p.report("info",s.name+(s.name==="EdgeSrf"?": select 2, 3 or 4 boundary curves; Enter confirms.":": select whole exact bodies for coplanar cleanup; Enter confirms."));
  const cancel=(announce=true)=>{if(!d)return false;const s=d;d=undefined;wanted=undefined;p.paint(undefined);if(announce)p.report("info",s.name+": cancelled.");return true;};
  function preview(s:Draft){
    const n=++s.n,cmd=build(s);wanted=undefined;p.paint(undefined);
    if(!cmd||!live(s))return;
    wanted={s,cmd,n};if(flight)return;
    flight=(async()=>{while(wanted){const j=wanted;wanted=undefined;if(!live(j.s)||j.s.busy)continue;
      try{const ghost=await p.peek(j.s.lease,j.cmd);if(live(j.s)&&j.n===j.s.n&&!j.s.busy)p.paint(ghost);}catch{/* no speculative geometry */}
    }})().finally(()=>{flight=undefined;});
  }
  function pickGroup(hits:EditHit[],mode:M2PickMode){
    const s=d;if(!s)return false;if(s.busy||!live(s))return true;
    const kind=s.name==="EdgeSrf"?"curve":"body",cap=s.name==="EdgeSrf"?4:256;
    if(hits.some(h=>!h.owns()||h.kind!==kind)){if(mode==="replace"){s.hits=[];preview(s);}p.report("info",s.name+": select only whole exact "+(kind==="body"?"bodies.":"curves."));return true;}
    const next=new Map((mode==="replace"?[]:s.hits).map(h=>[h.id,h]));
    for(const h of hits){if(mode==="remove"||mode==="toggle"&&next.has(h.id))next.delete(h.id);else next.set(h.id,h);}
    if(next.size>cap){p.report("error",s.name+": at most "+cap+" sources.");return true;}
    s.hits=[...next.values()];preview(s);return true;
  }
  async function finish(){
    const s=d;if(!s)return false;if(s.busy)return true;
    if(!live(s)){cancel(false);p.report("error",s.name+": selection expired.");return true;}
    const cmd=build(s);if(!cmd){tell(s);return true;}
    s.busy=true;wanted=undefined;s.n++;p.paint(undefined);await flight;
    if(!live(s)){if(d===s)cancel(false);return true;}
    try{const out=await p.execute(s.lease,cmd);if(d!==s)return true;cancel(false);
      p.report(out.kind==="published"?"result":"info",s.name+": "+(out.kind==="published"?"exact edit committed.":out.message??out.code??out.kind));
    }catch{if(d===s){cancel(false);p.report("error",s.name+": edit not confirmed.");}}return true;
  }
  return {start(name:string,raw:string,_units:MeasurementUnit,_chart:KernelDisplayPlacementV2,allow=()=>true){
    if(name!=="EdgeSrf"&&name!=="MergeAllCoplanarFaces")return false;
    const lease=p.current();if(!lease||!allow()||p.session()||raw.trim()){p.report("info",name+": use standalone viewport selection.");return true;}
    d={name,lease,allow,hits:[],id:p.mint(),busy:false,n:0};tell(d);
    const selected=p.selected();if(selected.length)pickGroup(selected,"replace");return true;
  },pick:(hit:EditHit)=>pickGroup([hit],"add"),pickGroup,finish,cancel,active:()=>!!d,text:()=>false};
}
