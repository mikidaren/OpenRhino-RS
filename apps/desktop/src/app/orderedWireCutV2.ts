// Finite wire / target set / world direction / signed penetration depth. Geometry stays in Rust.
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {M2Tool,M2ToolPorts,M2Command,M2PickMode} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

type XYZ={x:number;y:number;z:number};
type Pt=[number,number,number];
type Step="wire"|"targets"|"direction"|"depth";
type Draft={stage:Step;wire?:EditHit;targets:EditHit[];units:MeasurementUnit;lease:NonNullable<ReturnType<M2ToolPorts["current"]>>;
  prefix:string;live:()=>boolean;both:boolean;keep:boolean;first?:Pt;direction?:XYZ;depth?:number;session?:InteractiveSessionState;busy:boolean;n:number};
const axis=(a:string,sgn=1):XYZ=>({x:a==="x"?sgn:0,y:a==="y"?sgn:0,z:a==="z"?sgn:0});
const finite=(a:XYZ)=>[a.x,a.y,a.z].every(Number.isFinite);
const say=(s:Draft)=>({wire:"Select a finite wire curve.",targets:"Select solid targets; Enter confirms.",direction:"Enter X/Y/Z, enter a world vector x,y,z, or pick two direction points.",depth:"Enter signed penetration depth; Enter commits. KeepAll="+(s.keep?"Yes":"No")+", BothSides="+(s.both?"Yes":"No")})[s.stage];

export function createOrderedWireCutV2(p:M2ToolPorts):M2Tool{
 let d:Draft|undefined, queue:{s:Draft;n:number;cmd:M2Command}|undefined, flight:Promise<void>|undefined;
 const live=(s:Draft)=>d===s&&s.live()&&s.lease.documentId===p.current()?.documentId&&s.lease.revision===p.current()?.revision&&(!s.wire||s.wire.owns())&&s.targets.every(h=>h.owns());
 const report=(s:Draft)=>p.report("info","WireCut: "+say(s));
 const cmd=(s:Draft):M2Command|undefined=>s.wire&&s.targets.length&&s.direction&&s.depth!==undefined?{type:"replace_exact",edit:{
  operation:"wire_cut",wire:s.wire.id,targets:s.targets.map(h=>h.id),direction:s.direction,depth:s.depth,both_sides:s.both,keep_all:s.keep,output_prefix:s.prefix}}:undefined;
 function cancel(announce=true){
  const s=d;if(!s)return false;d=undefined;queue=undefined;p.paint(undefined);
  if(s.session&&s.session===p.session())p.setSession(null);if(announce)p.report("info","WireCut: cancelled.");return true;
 }
 function preview(s:Draft){
  const n=++s.n,command=cmd(s);queue=undefined;p.paint(undefined);if(!command||!live(s))return;
  queue={s,n,cmd:command};if(flight)return;
  flight=(async()=>{while(queue){const j=queue;queue=undefined;if(!live(j.s)||j.s.busy)continue;
    try{const g=await p.peek(j.s.lease,j.cmd);if(live(j.s)&&j.s.n===j.n&&!j.s.busy)p.paint(g);}catch{/* no uncertified preview */}}
  })().finally(()=>{flight=undefined;});
 }
 function capture(s:Draft){
  const mode:InteractiveSessionState={commandName:"WireCut",stepIndex:s.stage==="direction"?2:3,prompt:say(s),options:{KeepAll:s.keep?"Yes":"No",BothSides:s.both?"Yes":"No"},
   selectedTargetIds:s.targets.map(h=>h.id),pickedPoints:s.first?[s.first]:[],pickConstraint:{kind:"cplane"},canFinishWithEnter:s.stage==="depth",
   exactCurveConstruction:{point:(pt:Pt)=>{
    if(!live(s)||p.session()!==mode||s.busy||s.stage!=="direction"||!pt.every(Number.isFinite))return;
    if(!s.first){s.first=[...pt];capture(s);p.report("info","WireCut: pick direction end.");return;}
    setDir(s,{x:pt[0]-s.first[0],y:pt[1]-s.first[1],z:pt[2]-s.first[2]});
   },text:raw=>{if(p.session()!==mode||!live(s))return;if(raw.trim())text(raw);else void finish();},preview:()=>null,finish:()=>{if(p.session()===mode&&live(s))void finish();}}};
  s.session=mode;p.setSession(mode);report(s);
 }
 function setDir(s:Draft,v:XYZ){
  if(!finite(v)||[v.x,v.y,v.z].filter(k=>k!==0).length!==1){s.first=undefined;p.report("error","WireCut: this certified cutter requires a nonzero world-axis direction.");return;}
  s.direction=v;s.stage="depth";capture(s);
 }
 function pickGroup(hits:EditHit[],mode:M2PickMode){
  const s=d;if(!s)return false;if(s.busy||!live(s))return true;
  if(s.stage==="wire"){
   if(mode==="remove"||hits.length!==1||hits[0].kind!=="curve"||!hits[0].owns()){report(s);return true;}
   s.wire=hits[0];s.stage="targets";p.clear();report(s);return true;
  }
  if(s.stage!=="targets")return true;
  if(hits.some(h=>h.kind!=="body"||!h.owns()||h.id===s.wire?.id)){report(s);return true;}
  const next=new Map((mode==="replace"?[]:s.targets).map(h=>[h.id,h]));
  for(const h of hits){if(mode==="remove"||(mode==="toggle"&&next.has(h.id)))next.delete(h.id);else next.set(h.id,h);}
  if(next.size>64){p.report("error","WireCut: at most 64 solids.");return true;}
  s.targets=[...next.values()];return true;
 }
 function text(raw:string){
  const s=d;if(!s)return false;if(s.busy||!live(s))return true;
  const a=raw.trim().replace(/^_/,""), opt=/^(BothSides|KeepAll)\s*=\s*(Yes|No|True|False)$/i.exec(a);
  if(opt){const v=/^(yes|true)$/i.test(opt[2]);if(/^both/i.test(opt[1]))s.both=v;else s.keep=v;
   if(s.session)capture(s);preview(s);return true;}
  if(s.stage==="direction"){
   const arg=a.replace(/^Direction\s*=\s*/i,""),m=/^([+-]?)([XYZ])$/i.exec(arg);
   if(m){setDir(s,axis(m[2].toLowerCase(),m[1]==="-"?-1:1));return true;}
   const n=arg.split(",").map(t=>t.trim()?Number(t):NaN);
   if(n.length===3){setDir(s,{x:n[0],y:n[1],z:n[2]});return true;}
  }
  if(s.stage==="depth"){
   const len=parseModelLength(a.replace(/^Depth\s*=\s*/i,""),s.units);
   if(len===null||!Number.isFinite(len)||len===0){p.report("error","WireCut: enter a nonzero signed length.");return true;}
   s.depth=len;preview(s);p.report("info","WireCut: Enter accepts this depth; Esc cancels.");return true;
  }
  report(s);return true;
 }
 async function finish(){
  const s=d;if(!s)return false;if(s.busy)return true;
  if(!live(s)){cancel(false);p.report("error","WireCut: expired selection. No edit sent.");return true;}
  if(s.stage==="targets"&&s.targets.length){s.stage="direction";capture(s);return true;}
  const c=cmd(s);if(!c||s.stage!=="depth"){report(s);return true;}
  s.busy=true;queue=undefined;s.n++;p.paint(undefined);await flight;
  if(!live(s)){if(d===s)cancel(false);return true;}
  try{const r=await p.execute(s.lease,c);if(d!==s)return true;
   if(r.kind==="published")cancel(false);else s.busy=false;
   p.report(r.kind==="published"?"result":"error","WireCut: "+(r.kind==="published"?"cut committed; wire retained.":r.message??r.code??r.kind));}
  catch{if(d===s){s.busy=false;p.report("error","WireCut: edit not confirmed.");}}return true;
 }
 return {start(name:string,raw:string,units:MeasurementUnit,_chart:KernelDisplayPlacementV2,authorized=()=>true){
  if(name!=="WireCut")return false;cancel(false);const lease=p.current();
  if(!lease||!authorized()||p.session()||raw.trim()){p.report("info","WireCut: start with a standalone wire selection.");return true;}
  d={stage:"wire",lease,prefix:p.mint(),units,live:authorized,targets:[],both:false,keep:true,busy:false,n:0};report(d);
  const pre=p.selected();if(pre.length===1&&pre[0].kind==="curve")pickGroup(pre,"replace");return true;
 },pick:h=>pickGroup([h],"add"),pickGroup,text,finish,cancel,active:()=>!!d};
}
