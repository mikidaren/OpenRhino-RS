// The viewport supplies revocable source picks. Rust computes all preview
// geometry, result IDs and real point positions; nothing is fitted in JS.
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {EditHit} from "./orderedExactEditV2";
import type {M2Command,M2Ghost,M2PickMode,M2Tool,M2ToolPorts} from "./m2ToolPortsV2";
import {paintPreviewFrameV2} from "./splitResultPreviewV2";

type Name="FilletCorners"|"CloseCrv"|"Divide"|"Rebuild";
type RebuildSettings={count:number;degree:number};
type RebuildField=keyof RebuildSettings;
type Draft=RebuildSettings&{name:Name;lease:ExactAuthoringLeaseV2;chart:KernelDisplayPlacementV2;units:MeasurementUnit;
  authorized?:()=>boolean;selected:EditHit[];prefix:string;stage:"select"|"options";radius:number;
  length:number;segments:number;by:"count"|"length";ends:boolean;mode?:InteractiveSessionState;
  awaiting?:RebuildField|"radius";sequence:number;preview?:{cmd:M2Command;ghost?:M2Ghost;frame:ReturnType<typeof paintPreviewFrameV2>};committing:boolean};
const isName=(n:string):n is Name=>n==="FilletCorners"||n==="CloseCrv"||n==="Divide"||n==="Rebuild";
const rebuildMaxDegree=11;
// The native curve-edit source list and staged multi-entity read both accept 256.
const maxSources=(name:Name)=>name==="Rebuild"?256:64;
const rebuildInputHint=`Enter PointCount (at least 2) and Degree (1–${rebuildMaxDegree}), with PointCount greater than Degree.`;
function rebuildField(raw:string):RebuildField|undefined {
  const option=raw.toLowerCase();
  if(option==="pointcount"||option==="count")return "count";
  if(option==="degree")return "degree";
}
function rebuildOptions(s:RebuildSettings,raw:string,field:RebuildField="count"):RebuildSettings|undefined {
  const text=raw.trim();
  const values:Partial<RebuildSettings>={};
  if(/^\d+$/.test(text))values[field]=Number(text);
  else if(/^\d+\s+\d+$/.test(text))[values.count,values.degree]=text.split(/\s+/).map(Number);
  else {
    const assignment=/_?(pointcount|count|degree)\s*=\s*(\d+)(?=\s|$)/gi;
    if(text.replace(assignment,"").trim())return;
    for(const [,key,value] of text.matchAll(assignment))values[rebuildField(key)!]=Number(value);
  }
  let {count=s.count,degree=s.degree}=values;
  if(!Number.isSafeInteger(count)||count<2||degree<1||degree>rebuildMaxDegree)return;
  // Changing one field keeps the requested value and adjusts the other only when necessary.
  // An explicit incompatible pair is not silently rewritten.
  if(count<=degree){
    if(values.count===undefined)count=degree+1;
    else if(values.degree===undefined)degree=count-1;
    else return;
  }
  return {count,degree};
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
export function createArchitectCurveToolsV2(p:M2ToolPorts,publishRebuildSelection?:(hits:readonly EditHit[])=>boolean):M2Tool{
  let d:Draft|undefined, queue:Promise<void>=Promise.resolve();
  function live(s:Draft){
    const l=p.current(),mode=p.session();
    return d===s&&!!l&&l.documentId===s.lease.documentId&&l.revision===s.lease.revision&&
      s.authorized?.()!==false&&(s.mode?mode===s.mode:!mode)&&s.selected.every(h=>h.kind==="curve"&&h.owns());
  }
  function cancel(announce=true){
    if(!d)return false;const s=d;d=undefined;s.sequence++;s.preview?.frame?.retire();p.paint(undefined);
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
    const seq=++s.sequence;s.preview?.frame?.retire();s.preview=undefined;
    if(!s.selected.length||!live(s)){p.paint(undefined);return;}
    const cmd=wire(s);
    const task=async()=>{
      if(seq!==s.sequence||!live(s))return;
      let ghost:M2Ghost|undefined;
      try{ghost=await p.peek(s.lease,cmd);}catch{/* refusal or a revoked native preview lease */}
      if(seq!==s.sequence||!live(s))return;
      if(ghost&&(ghost.lease.documentId!==s.lease.documentId||ghost.lease.revision!==s.lease.revision))ghost=undefined;
      s.preview={cmd,ghost,frame:paintPreviewFrameV2(p.paint,ghost)};
      if(!ghost)p.report("error",s.name+": Rust could not preview these inputs. No geometry changed.");
    };
    queue=queue.then(task,task);
  }
  async function publish(s:Draft){
    if(s.committing||!s.selected.length)return true;
    s.committing=true;await queue;
    if(!live(s)){stale(s);return true;}
    const prepared=s.preview;
    if(!prepared?.ghost){s.committing=false;p.report("error",s.name+": no current verified preview. Nothing committed.");return true;}
    if(prepared.frame?.status==="unavailable"){prepared.frame.retire();prepared.frame=paintPreviewFrameV2(p.paint,prepared.ghost);}
    const frame=prepared.frame;
    // The native result is verified. Visible curves/points draw first; a
    // completed offscreen viewport opportunity needs no second gesture.
    if(frame){
      await frame.done;
      if(frame.status==="retired")return true;
    }
    if(!live(s)){stale(s);return true;}
    try{
      const r=await p.execute(s.lease,prepared.cmd);
      if(d===s){cancel(false);p.report(r.kind==="published"?"result":"error",r.kind==="published"?
        s.name+": committed as one exact edit.":s.name+": "+(r.message??r.code??r.kind)+". Commit not confirmed.");}
    }catch{if(d===s){cancel(false);p.report("error",s.name+": commit not confirmed.");}}
    return true;
  }
  function capture(s:Draft){
    const prompt=s.awaiting==="count"?"Enter control point count.":s.awaiting==="degree"?"Enter curve degree.":
      s.awaiting==="radius"?"Enter a radius (e.g. 250 mm).":s.name==="Rebuild"?"Set PointCount and Degree. Enter accepts the preview.":
      s.name==="Divide"?(s.by==="length"?"Length per segment:":"Number of segments:")+" Press Enter to accept the preview.":
      s.name==="CloseCrv"?"Press Enter to close the previewed curves.":"Set the fillet radius. Enter accepts the preview.";
    const options:Record<string,string>=s.name==="Rebuild"?{PointCount:String(s.count),Degree:String(s.degree)}:
      s.name==="FilletCorners"?{Radius:formatMeasurement(s.radius,1,s.units)}:s.name==="Divide"?
      {Segments:String(s.segments),Length:formatMeasurement(s.length,1,s.units),MarkEnds:s.ends?"Yes":"No"}:{};
    const current=():boolean=>d===s&&p.session()===mode;
    const mode:InteractiveSessionState={commandName:s.name,stepIndex:1,prompt,options,selectedTargetIds:s.selected.map(h=>h.id),
      pickedPoints:[],pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactDocumentCancel:()=>{if(current())cancel(false);},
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
    if(s.name==="CloseCrv")return false;
    const option=s.name==="Rebuild"?rebuildField(t):t.toLowerCase()==="radius"?"radius":undefined;
    if(option){
      s.awaiting=option;capture(s);p.report("info",s.mode!.prompt);return true;
    }
    if(s.name==="Rebuild"){
      const next=rebuildOptions(s,t,s.awaiting==="degree"?"degree":"count");
      if(!next){p.report("error","Rebuild: "+rebuildInputHint+" Previous preview kept.");return true;}
      Object.assign(s,next);
    }else{
      const value=t.replace(/^radius\s*=\s*/i,""),radius=parseModelLength(value,s.units);
      if(radius===null||radius<=0){p.report("error",s.name+": enter a positive radius. Previous preview kept.");return true;}
      s.radius=radius;
    }
    s.awaiting=undefined;
    capture(s);refresh(s);return true;
  }
  function pickGroup(hits:EditHit[],mode:M2PickMode){
    const s=d;if(!s)return false;if(!live(s)){stale(s);return true;}
    if(s.committing||s.stage!=="select")return true;
    if(hits.some(h=>h.kind!=="curve"||!h.owns())){p.report("error",s.name+": select only live exact curves. Selection unchanged.");return true;}
    const next=new Map((mode==="replace"?[]:s.selected).map(h=>[h.id,h]));
    for(const h of new Map(hits.map(h=>[h.id,h])).values()){
      if(mode==="remove"||mode==="toggle"&&next.has(h.id))next.delete(h.id);else next.set(h.id,h);
    }
    const limit=maxSources(s.name);
    if(next.size>limit){p.report("error",s.name+": select at most "+limit+" curves. Selection unchanged.");return true;}
    const selected=[...next.values()];
    // Rebuild owns the selection; publish precisely the curves it accepted,
    // never the host's unfiltered input gesture or a second additive update.
    if(s.name==="Rebuild"&&publishRebuildSelection?.(selected)===false)return true;
    s.selected=selected;if(s.name==="CloseCrv")refresh(s);return true;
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
      length:unit,segments:4,count:10,degree:3,by:"count",ends:true,sequence:0,committing:false};d=s;
    const pre=p.selected();
    if(pre.length>maxSources(name)||pre.some(h=>h.kind!=="curve"||!h.owns())){p.report("error",name+": preselection contains incompatible objects. Reselect exact curves.");return true;}
    if(raw.trim()&&name!=="Rebuild"&&name!=="Divide"&&(!pre.length||name==="CloseCrv")){cancel(false);p.report("error",name+": pick curves before setting options.");return true;}
    if(name==="Rebuild"){
      // M2 routing may pass through the explicit curve/surface discriminator.
      const input=raw.replace(/(?:^|\s)_?curve(?=\s|$)/gi," ").trim();
      if(input){
        const next=rebuildOptions(s,input);
        if(next)Object.assign(s,next);
        else p.report("error","Rebuild: "+rebuildInputHint+" Default settings kept.");
      }
    }
    if(name==="Divide"&&raw.trim()&&!setDivideOption(s,raw))
      p.report("error","Divide: enter a valid segment count, length or MarkEnds. Default settings kept.");
    if(pre.length){
      pickGroup(pre,"replace");
      if(name==="CloseCrv"){
        s.stage="options";capture(s);p.report("info",s.mode!.prompt);
      }else{
        options(s);
        if(name==="FilletCorners"&&raw.trim())text(raw);
      }
    }else p.report("info",name+": select one or more exact curves, then press Enter.");
    return true;
  }
  return {start,pick:h=>pickGroup([h],"add"),pickGroup,text,finish,cancel,active:()=>!!d,
    managesSelection:()=>d?.name==="Rebuild"&&!!publishRebuildSelection};
}
