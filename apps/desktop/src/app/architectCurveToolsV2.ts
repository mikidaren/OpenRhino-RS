// The viewport supplies revocable source picks. Rust computes all preview
// geometry, result IDs and real point positions; nothing is fitted in JS.
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {EditHit} from "./orderedExactEditV2";
import type {M2Command,M2Ghost,M2PickMode,M2Tool,M2ToolPorts} from "./m2ToolPortsV2";

type Name="FilletCorners"|"CloseCrv"|"Divide"|"Rebuild";
type Draft={name:Name;lease:ExactAuthoringLeaseV2;chart:KernelDisplayPlacementV2;units:MeasurementUnit;
  authorized?:()=>boolean;selected:EditHit[];prefix:string;stage:"select"|"options";radius:number;
  length:number;segments:number;count:number;degree:number;by:"count"|"length";ends:boolean;mode?:InteractiveSessionState;
  awaiting?:"count"|"degree"|"radius";sequence:number;preview?:{seq:number;cmd:M2Command;ghost?:M2Ghost};invalid:boolean;committing:boolean};
const isName=(n:string):n is Name=>n==="FilletCorners"||n==="CloseCrv"||n==="Divide"||n==="Rebuild";
function rebuildOptions(s:Pick<Draft,"count"|"degree">,raw:string,field:"count"|"degree"="count") {
  const text=raw.trim().replace(/^_/,"");
  if(/^\d+$/.test(text))return {count:s.count,degree:s.degree,[field]:Number(text)};
  const tokens=text.match(/_?(?:count|degree)\s*=\s*\d+/gi);
  if(!tokens||tokens.join("").replace(/\s/g,"").toLowerCase()!==text.replace(/\s/g,"").toLowerCase())return;
  const next={count:s.count,degree:s.degree};
  for(const part of tokens){
    const [key,value]=part.split("=");
    next[key.trim().replace(/^_/,"").toLowerCase() as "count"|"degree"]=Number(value);
  }
  return next;
}
function setDivideOption(s:Draft,raw:string):boolean {
  const text=raw.trim().replace(/^_/,"");
  const mark=/^markends(?:\s*=\s*(yes|no|true|false))?$/i.exec(text);
  if(mark){s.ends=mark[1]===undefined?!s.ends:/^(yes|true)$/i.test(mark[1]);return true;}
  const option=/^(segments|count|length|segmentlength)(?:\s*=\s*(.*))?$/i.exec(text);
  const by=option?(/length$/i.test(option[1])?"length":"count"):s.by;
  const value=option?option[2]:text;
  if(value===undefined){s.by=by;return true;}
  if(by==="length"){
    const length=parseModelLength(value,s.units);
    if(length===null||length<=0)return false;
    s.length=length;
  }else{
    const segments=Number(value);
    if(!/^\d+$/.test(value)||segments<1||segments>257)return false;
    s.segments=segments;
  }
  s.by=by;return true;
}
export function createArchitectCurveToolsV2(p:M2ToolPorts):M2Tool{
  let d:Draft|undefined, queue:Promise<void>=Promise.resolve();
  function live(s:Draft){
    const l=p.current(),mode=p.session();
    return d===s&&!!l&&l.documentId===s.lease.documentId&&l.revision===s.lease.revision&&
      s.authorized?.()!==false&&(s.mode?mode===s.mode:!mode)&&s.selected.every(h=>h.kind==="curve"&&h.owns());
  }
  function cancel(announce=true){
    if(!d)return false;const s=d;d=undefined;s.sequence++;p.paint(undefined);
    if(s.mode&&p.session()===s.mode)p.setSession(null);
    if(announce)p.report("info",s.name+": cancelled. No command sent.");return true;
  }
  function stale(s:Draft){
    if(d===s){cancel(false);p.report("error",s.name+": selection or document changed. No command sent.");}
  }
  function wire(s:Draft):M2Command{
    const sources=s.selected.map(h=>h.id),output_prefix=s.prefix;
    if(s.name==="Rebuild")return {type:"curve_edit",edits:[{operation:"rebuild_curves",sources,count:s.count,degree:s.degree}]};
    if(s.name==="Divide")return {type:"divide_curve",sources,output_prefix,mark_ends:s.ends,
      division:s.by==="count"?{mode:"count",segments:s.segments}:{mode:"length",spacing:s.length}};
    return {type:"replace_exact",edit:s.name==="CloseCrv"?{operation:"close_curve",sources,output_prefix}:
      {operation:"fillet_corners",sources,output_prefix,chart:s.chart,radius:s.radius}};
  }
  function refresh(s:Draft){
    const seq=++s.sequence;s.preview=undefined;p.paint(undefined);
    if(!s.selected.length||s.invalid||!live(s))return;
    const cmd=wire(s);
    const task=async()=>{
      if(seq!==s.sequence||!live(s))return;
      let ghost:M2Ghost|undefined;
      try{ghost=await p.peek(s.lease,cmd);}catch{/* refusal or a revoked native preview lease */}
      if(seq!==s.sequence||!live(s))return;
      if(ghost&&(ghost.lease.documentId!==s.lease.documentId||ghost.lease.revision!==s.lease.revision))ghost=undefined;
      s.preview={seq,cmd,ghost};p.paint(ghost);
      if(!ghost)p.report("error",s.name+": Rust could not preview these inputs. No geometry changed.");
    };
    queue=queue.then(task,task);
  }
  async function publish(s:Draft){
    if(s.committing||s.invalid||!s.selected.length)return true;
    s.committing=true;await queue;
    if(!live(s)){stale(s);return true;}
    const prepared=s.preview;
    if(!prepared?.ghost||prepared.seq!==s.sequence){s.committing=false;p.report("error",s.name+": no current verified preview. Nothing committed.");return true;}
    try{
      const r=await p.execute(s.lease,prepared.cmd);
      if(d===s){cancel(false);p.report(r.kind==="published"?"result":"error",r.kind==="published"?
        s.name+": committed as one exact edit.":s.name+": "+(r.message??r.code??r.kind)+". Commit not confirmed.");}
    }catch{if(d===s){cancel(false);p.report("error",s.name+": commit not confirmed.");}}
    return true;
  }
  function capture(s:Draft){
    const prompt=s.awaiting==="count"?"Enter control point count.":s.awaiting==="degree"?"Enter curve degree.":
      s.awaiting==="radius"?"Enter a radius (e.g. 250 mm).":s.name==="Rebuild"?"Set Count and Degree, then press Enter to rebuild. Closed Count includes the clamped seam.":s.name==="Divide"?(s.by==="length"?"Length per segment:":"Number of segments:")+" Press Enter to accept the preview.":"Enter fillet radius. Enter accepts the preview.";
    const options:Record<string,string>=s.name==="Rebuild"?{Count:String(s.count),Degree:String(s.degree)}:s.name==="FilletCorners"?{Radius:formatMeasurement(s.radius,1,s.units)}:
      {Segments:String(s.segments),Length:formatMeasurement(s.length,1,s.units),MarkEnds:s.ends?"Yes":"No"};
    const current=():boolean=>d===s&&p.session()===mode;
    const mode:InteractiveSessionState={commandName:s.name,stepIndex:1,prompt,options,selectedTargetIds:s.selected.map(h=>h.id),
      pickedPoints:[],pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactCurveConstruction:{point:()=>{},preview:()=>null,text:raw=>{if(current()){if(raw.trim())text(raw);else void finish();}},
        finish:()=>{if(current())void finish();}}};
    s.mode=mode;p.setSession(mode);
  }
  function options(s:Draft){s.stage="options";capture(s);p.report("info",s.mode!.prompt);refresh(s);}
  function text(raw:string){
    const s=d;if(!s)return false;
    if(!live(s)){stale(s);return true;}if(s.committing)return true;
    if(s.stage!=="options")return false;
    const t=raw.trim().replace(/^_/,"");
    if(!t){void finish();return true;}
    if(s.name==="Divide"){
      if(!setDivideOption(s,t)){
        p.report("error","Divide: enter a valid segment count, length or MarkEnds. Previous preview kept.");
        return true;
      }
      capture(s);refresh(s);return true;
    }
    const option=t.toLowerCase();
    if(s.name==="Rebuild"&&(option==="count"||option==="degree")||s.name==="FilletCorners"&&option==="radius"){
      s.awaiting=option;
      capture(s);p.report("info",s.mode!.prompt);
      return true;
    }
    let valid=false,submit=false;
    const parseLength=(v:string)=>{const n=parseModelLength(v,s.units);return n!==null&&n>0?n:undefined;};
    if(s.name==="Rebuild"){
      const next=rebuildOptions(s,t,s.awaiting==="degree"?"degree":"count");
      if(next&&Number.isSafeInteger(next.count)&&next.count>=2&&next.degree>=1&&next.degree<=7){
        Object.assign(s,next);valid=true;submit=next.count>next.degree&&!t.includes("=");
      }
    }else if(s.name==="FilletCorners"){
      const opt=/^radius\s*=\s*(.*)$/i.exec(t),n=parseLength(opt?opt[1]:t);
      if(n!==undefined){s.radius=n;valid=true;submit=!opt;}
    }
    if(s.name==="Rebuild"){
      if(!valid){p.report("error","Rebuild: enter Count and Degree (1–7). Previous settings kept.");return true;}
      s.awaiting=undefined;
      if(s.count<=s.degree){
        s.invalid=true;capture(s);refresh(s);
        p.report("error","Rebuild: Count must exceed Degree.");return true;
      }
    }
    if(!valid){p.report("error",s.name+": enter a positive radius. Previous preview kept.");return true;}
    s.awaiting=undefined;s.invalid=false;
    capture(s);refresh(s);if(submit)void publish(s);return true;
  }
  function pickGroup(hits:EditHit[],mode:M2PickMode){
    const s=d;if(!s)return false;if(!live(s)){stale(s);return true;}
    if(s.committing||s.stage!=="select")return true;
    if(hits.some(h=>h.kind!=="curve"||!h.owns())){p.report("error",s.name+": select only live exact curves. Selection unchanged.");return true;}
    const next=new Map((mode==="replace"?[]:s.selected).map(h=>[h.id,h]));
    for(const h of new Map(hits.map(h=>[h.id,h])).values()){
      if(mode==="remove"||mode==="toggle"&&next.has(h.id))next.delete(h.id);else next.set(h.id,h);
    }
    if(next.size>64){p.report("error",s.name+": select at most 64 curves. Selection unchanged.");return true;}
    s.selected=[...next.values()];if(s.name==="CloseCrv")refresh(s);return true;
  }
  function finish():boolean|Promise<boolean>{
    const s=d;if(!s)return false;if(!live(s)){stale(s);return true;}
    if(!s.selected.length){p.report("info",s.name+": select one or more exact curves.");return true;}
    if(s.stage==="select"&&s.name!=="CloseCrv"){options(s);return true;}
    return publish(s);
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2,authorized?:()=>boolean){
    if(!isName(name))return false;cancel(false);
    const lease=p.current();if(!lease||p.session()){p.report("error",name+": finish the current tool first.");return true;}
    const unit=parseModelLength("1",units)!;
    const s:Draft={name,lease,chart,units,authorized,selected:[],prefix:p.mint(),stage:"select",radius:unit,
      length:unit,segments:4,count:10,degree:3,by:"count",ends:true,sequence:0,committing:false,invalid:false};d=s;
    const pre=p.selected();
    if(pre.length>64||pre.some(h=>h.kind!=="curve"||!h.owns())){p.report("error",name+": preselection contains incompatible objects. Reselect exact curves.");return true;}
    if(raw.trim()&&name!=="Rebuild"&&name!=="Divide"&&(!pre.length||name==="CloseCrv")){cancel(false);p.report("error",name+": pick curves before setting options.");return true;}
    if(name==="Rebuild"&&raw.trim()&&!pre.length){
      const next=rebuildOptions(s,raw);
      if(next&&Number.isSafeInteger(next.count)&&next.count>=2&&next.degree>=1&&next.degree<=7){
        Object.assign(s,next);s.invalid=s.count<=s.degree;
      }else p.report("error","Rebuild: enter Count and Degree (1–7). Default settings kept.");
    }
    if(name==="Divide"&&raw.trim()&&!setDivideOption(s,raw))
      p.report("error","Divide: enter a valid segment count, length or MarkEnds. Default settings kept.");
    if(pre.length){
      pickGroup(pre,"replace");
      if(name==="CloseCrv")void publish(s);
      else{options(s);if(name!=="Divide"&&raw.trim())text(raw);}
    }else p.report("info",name+": select one or more exact curves, then press Enter.");
    return true;
  }
  return {start,pick:h=>pickGroup([h],"add"),pickGroup,text,finish,cancel,active:()=>!!d};
}
