import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {M2ToolPorts,M2Command} from "./m2ToolPortsV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {buildSphereCommandV2,buildSpherePreviewV2} from "./roundExactPointCommandsV2";

export const isSphereDiameterV2=(name:string,raw:string)=>name==="Sphere"&&/^_?diameter$/i.test(raw.trim());
type Pt=[number,number,number];
const toTuple=(v:{x:number;y:number;z:number}):Pt=>[v.x,v.y,v.z];

export function createSphereDiameterV2(p:M2ToolPorts){
  let d:{first?:Pt;id:string;lease:NonNullable<ReturnType<M2ToolPorts["current"]>>;chart:KernelDisplayPlacementV2;units:MeasurementUnit;
    mode?:InteractiveSessionState;creation?:ExactLayerCreationV2;allowed:()=>boolean;serial:number;busy:boolean}|undefined;
  type Draft=NonNullable<typeof d>;
  const live=(s:Draft)=>d===s&&s.mode===p.session()&&s.allowed()&&s.lease.documentId===p.current()?.documentId&&s.lease.revision===p.current()?.revision;
  function geometry(s:Draft,pt:Pt){
    const a=s.first;if(!a||!pt.every(Number.isFinite))return;
    const radius=Math.hypot(pt[0]-a[0],pt[1]-a[1],pt[2]-a[2])/2;
    if(radius<=1e-10||!Number.isFinite(radius))return;
    const center:Pt=[a[0]+(pt[0]-a[0])/2,a[1]+(pt[1]-a[1])/2,a[2]+(pt[2]-a[2])/2];
    return {center,radius};
  }
  function command(s:Draft,pt:Pt){
    const g=geometry(s,pt);
    if(!g)return;
    return buildSphereCommandV2(s.id,g.center,g.radius,s.chart);
  }
  function preview(s:Draft,pt:Pt){
    const g=geometry(s,pt);
    if(!g||!s.first)return null;
    return buildSpherePreviewV2(
      g.center,
      g.radius,
      toTuple(s.chart.x_axis),
      toTuple(s.chart.y_axis),
      toTuple(s.chart.normal),
      pt,
      s.units,
      {diameter:true,chordFrom:s.first,chordTo:pt},
    );
  }
  function cancel(announce=true){if(!d)return false;const s=d;d=undefined;p.paint(undefined);
    if(p.session()===s.mode)p.setSession(null);if(announce)p.report("info","Sphere: cancelled.");return true;}
  let flight:Promise<void>|undefined,wanted:{s:Draft;cmd:M2Command;ticket:number}|undefined;
  function hover(s:Draft,pt:Pt){
    if(!live(s)||s.busy||!s.first)return;
    const base=command(s,pt),wrapped=base&&s.creation?.wrap(base,s.lease),cmd=wrapped?.kind==="rejected"?undefined:wrapped?.command??base,ticket=++s.serial;
    if(!cmd){wanted=undefined;p.paint(undefined);return;}
    wanted={s,cmd,ticket};if(flight)return;
    flight=(async()=>{while(wanted){const j=wanted;wanted=undefined;
      if(!live(j.s)||j.s.busy)continue;
      try{const g=await p.peek(j.s.lease,j.cmd);if(j.ticket===j.s.serial&&live(j.s)&&!j.s.busy)p.paint(g);}
      catch{if(j.ticket===j.s.serial&&live(j.s))p.paint(undefined);}
    }})().finally(()=>{flight=undefined;});
  }
  function point(s:Draft,pt:Pt){
    if(!live(s)||s.busy||!pt.every(Number.isFinite))return;
    if(!s.first){s.first=[...pt];capture(s);return;}
    const base=command(s,pt),wrapped=base&&s.creation?.wrap(base,s.lease);
    if(wrapped?.kind==="rejected"){p.report("info",wrapped.reason);return;}
    const cmd=wrapped?.command??base;if(!cmd){p.report("error","Sphere: diameter endpoints must be distinct.");return;}
    s.busy=true;s.serial++;wanted=undefined;p.paint(undefined);
    void (async()=>{await flight;if(!live(s))return;try{
      const result=await p.execute(s.lease,cmd);
      if(d!==s)return;cancel(false);
      p.report(result.kind==="published"?"result":"error","Sphere: "+(result.kind==="published"?"created exact diameter sphere.":result.message??result.code??result.kind));
    }catch{if(d===s){cancel(false);p.report("error","Sphere: edit not confirmed.");}}})();
  }
  function capture(s:Draft){
    const prompt=s.first?"End of diameter:":"Start of diameter:";
    s.mode={commandName:"Sphere",prompt,options:{},stepIndex:s.first?1:0,selectedTargetIds:[],pickedPoints:s.first?[s.first]:[],
      pickConstraint:{kind:"cplane"},canFinishWithEnter:false,exactCurveConstruction:{point:pt=>point(s,pt),hover:pt=>hover(s,pt),preview:pt=>preview(s,pt),
        text(raw,cursor){const parts=raw.trim().replace(/^w/i,"").split(",").map(t=>parseModelLength(t,s.units));
          if(parts.length===3&&parts.every(x=>x!==null&&Number.isFinite(x))){point(s,parts as Pt);return;}
          const first=s.first,length=parts.length===1?parts[0]:null;
          if(first&&length!==null&&length>0){
            const dir=cursor?cursor.map((v,i)=>v-first[i]) as Pt:[s.chart.x_axis.x,s.chart.x_axis.y,s.chart.x_axis.z] as Pt;
            const mag=Math.hypot(...dir);
            if(mag>0){point(s,first.map((v,i)=>v+dir[i]*length/mag) as Pt);return;}
          }
          p.report("info","Sphere: pick a point, type x,y,z, or enter a positive diameter.");}}};
    p.setSession(s.mode);p.report("info","Sphere: "+prompt);
  }
  return {start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2,allowed=()=>true,creation?:ExactLayerCreationV2){
    if(!isSphereDiameterV2(name,raw))return false;
    const lease=p.current();if(!lease||p.session()||!allowed()){p.report("info","Sphere: exact point capture unavailable.");return true;}
    d={lease,chart,units,id:p.mint(),allowed,creation,serial:0,busy:false};capture(d);return true;
  },cancel,active:()=>!!d,pick:()=>!!d,finish:()=>!!d,text:()=>false};
}
