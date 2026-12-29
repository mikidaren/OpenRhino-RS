import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactSurfaceFeatureV2,PreparedSurfaceV2} from "./exactSurfacePickToolV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

type Pt=[number,number,number];
type XYZ=Readonly<{x:number;y:number;z:number}>;
type Ports={
  current():ExactAuthoringLeaseV2|undefined;
  selected():ExactCurvePickV2|undefined;
  resolve(pick:ExactCurvePickV2):KernelCurveRenderCacheV2|undefined;
  session():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  prepare(lease:ExactAuthoringLeaseV2,request:ExactSurfaceFeatureV2):Promise<PreparedSurfaceV2>;
  execute(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string}>;
  mintId():string;
  report(kind:"info"|"error"|"result",message:string):void;
};
type Stage="select"|"axisStart"|"axisEnd"|"angle";
type Draft={
  lease:ExactAuthoringLeaseV2; units:MeasurementUnit; frame:KernelDisplayPlacementV2;
  stage:Stage; pick?:ExactCurvePickV2; axisStart?:Pt; axisDir?:Pt; busy:boolean;
  mode?:InteractiveSessionState;
};
const EPS=1e-9;
const xyz=(p:Pt):XYZ=>({x:p[0],y:p[1],z:p[2]});
const tuple=(p:XYZ):Pt=>[p.x,p.y,p.z];
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul=(a:Pt,k:number):Pt=>[a[0]*k,a[1]*k,a[2]*k];
const norm=(a:Pt)=>Math.hypot(...a);
const unit=(a:Pt):Pt=>mul(a,1/Math.max(EPS,norm(a)));
const same=(a:{documentId:string;revision:number}|undefined|null,b:{documentId:string;revision:number})=>
  !!a&&a.documentId===b.documentId&&a.revision===b.revision;

/** Plain coordinates are CPlane coordinates; w is world and r is relative to
 * the previous axis point (or the CPlane origin). */
function coordinate(raw:string,units:MeasurementUnit,frame:KernelDisplayPlacementV2,previous?:Pt):Pt|undefined{
  const text=raw.trim(),match=/^([wr])\s*/i.exec(text),prefix=match?.[1].toLowerCase();
  const parts=text.slice(match?match[0].length:0).split(",");
  if(parts.length!==3)return;
  const values=parts.map(part=>parseModelLength(part.trim(),units));
  const [x,y,z]=values;
  if(x===null||y===null||z===null||![x,y,z].every(Number.isFinite))return;
  if(prefix==="w")return [x,y,z];
  const base=prefix==="r"&&previous?previous:tuple(frame.origin);
  return add(base,add(mul(tuple(frame.x_axis),x),add(mul(tuple(frame.y_axis),y),mul(tuple(frame.normal),z))));
}

/** Interactive exact revolve: profile, then a two-point axis (Enter = CPlane
 * Z), then an angle. Only the final step mints one prepared native command. */
export function createExactRevolveToolV2(ports:Ports){
  let draft:Draft|undefined;
  const qualified=(d:Draft)=>same(ports.current(),d.lease);
  function cancel(announce=true){
    const d=draft;
    if(!d)return false;
    draft=undefined;
    if(d.mode&&ports.session()===d.mode)ports.setSession(null);
    if(announce)ports.report("info","Exact Revolve: cancelled without writing geometry.");
    return true;
  }
  function capture(d:Draft){
    if(!qualified(d)){cancel(false);ports.report("error","Exact Revolve: selection expired. No geometry changed.");return;}
    const prompt=d.stage==="axisStart"?"Start of revolve axis:"
      :d.stage==="axisEnd"?"End of revolve axis (Enter for CPlane Z):"
      :"Revolution angle in degrees (Enter for 360):";
    const mode:InteractiveSessionState={
      commandName:"Revolve",stepIndex:d.stage==="axisStart"?1:d.stage==="axisEnd"?2:3,prompt,
      options:d.stage==="angle"?{Angle:"360"}:{},pickedPoints:d.axisStart?[d.axisStart]:[],
      pickConstraint:{kind:"cplane"},canFinishWithEnter:d.stage!=="axisStart",
      selectedTargetIds:d.pick?[d.pick.entityId]:[],
      exactCurveConstruction:{point:pointInput,text:textInput,finish:finishInput,preview:previewInput},
    };
    d.mode=mode;
    ports.setSession(mode);
    ports.report("info",prompt);

    const usable=()=>draft===d&&ports.session()===d.mode&&qualified(d);
    function pointInput(p:Pt){
      if(!usable()||!p.every(Number.isFinite))return;
      if(d.stage==="axisStart"){d.axisStart=p;d.stage="axisEnd";capture(d);return;}
      if(d.stage==="axisEnd"){
        if(norm(sub(p,d.axisStart!))<=EPS){ports.report("error","Pick an axis end distinct from the start point.");return;}
        d.axisDir=unit(sub(p,d.axisStart!));d.stage="angle";capture(d);
      }
    }
    function textInput(raw:string){
      if(!usable())return;
      const trimmed=raw.trim();
      if(!trimmed){finishInput();return;}
      if(d.stage==="axisStart"||d.stage==="axisEnd"){
        const p=coordinate(trimmed,d.units,d.frame,d.stage==="axisEnd"?d.axisStart:undefined);
        if(!p){ports.report("error","Exact Revolve: enter a point as x,y,z, wx,y,z, or rx,y,z.");return;}
        pointInput(p);return;
      }
      const value=trimmed.replace(/^angle\s*=\s*/i,"").replace(/\s*(?:deg|°)$/i,"").trim();
      const degrees=Number(value);
      if(!Number.isFinite(degrees)||Math.abs(degrees)<=1e-6||Math.abs(degrees)>360){
        ports.report("error","Enter a nonzero angle between -360 and 360 degrees.");return;
      }
      void submit(d,degrees);
    }
    function finishInput(){
      if(!usable())return;
      if(d.stage==="axisEnd"){d.axisDir=unit(tuple(d.frame.normal));d.stage="angle";capture(d);return;}
      if(d.stage==="angle")void submit(d,360);
    }
    function previewInput(cursor:Pt):InteractivePreview|null{
      if(!usable())return null;
      if(d.stage==="axisEnd"&&d.axisStart){
        if(norm(sub(cursor,d.axisStart))<=EPS)return null;
        return {curves:[],meshes:[],markers:[],guideLines:[{from:d.axisStart,to:cursor,dashed:true}]};
      }
      if(d.stage==="angle"&&d.axisStart&&d.axisDir)
        return {curves:[],meshes:[],markers:[],guideLines:[{from:d.axisStart,to:add(d.axisStart,mul(d.axisDir,5)),dashed:true}]};
      return null;
    }
  }
  async function submit(d:Draft,degrees:number){
    if(d.busy||!d.pick||!d.axisStart||!d.axisDir||!qualified(d)||ports.session()!==d.mode)return;
    d.busy=true;
    try{
      const prepared=await ports.prepare(d.lease,{type:"revolve",bodyId:ports.mintId(),profile:d.pick.entityId,
        origin:xyz(d.axisStart),axis:xyz(d.axisDir),radians:(degrees*Math.PI)/180});
      if(draft!==d||ports.session()!==d.mode||!qualified(d)){d.busy=false;return;}
      if(prepared.kind!=="prepared"){
        ports.report("error","Exact Revolve: "+prepared.code+". No geometry changed.");
        cancel(false);return;
      }
      cancel(false);
      const result=await ports.execute(d.lease,prepared.command);
      ports.report(result.kind==="published"?"result":"error",result.kind==="published"?
        "Exact Revolve: exact result published.":
        "Exact Revolve: "+(result.code??result.kind)+". No mesh fallback was used.");
    }catch{
      ports.report("error","Exact Revolve: could not verify the edit. No mesh fallback was used.");
    }
  }
  return {
    start(raw:string,units:MeasurementUnit,frame:KernelDisplayPlacementV2):boolean{
      if(raw.trim())return false;
      cancel(false);
      const lease=ports.current();
      if(!lease){ports.report("info","Exact Revolve: open an exact document containing a profile curve first.");return true;}
      const d:Draft={lease,units,frame,stage:"select",busy:false};
      draft=d;
      const selected=ports.selected();
      if(selected&&same(selected,lease)&&ports.resolve(selected)){d.pick=selected;d.stage="axisStart";capture(d);}
      else ports.report("info","Exact Revolve: click the profile curve, then press Enter. Esc cancels.");
      return true;
    },
    pick(hit:ExactCurvePickV2):boolean{
      const d=draft;
      if(!d)return false;
      if(!qualified(d)){cancel(false);ports.report("error","Exact Revolve: selection expired. No geometry changed.");return true;}
      if(d.stage==="select"&&same(hit,d.lease)&&ports.resolve(hit)){
        d.pick=hit;
        ports.report("info","Exact Revolve: profile selected. Press Enter to pick axis start. Esc cancels.");
      }
      return true;
    },
    finish():boolean{
      const d=draft;
      if(!d||d.stage!=="select")return false;
      if(d.pick){d.stage="axisStart";capture(d);}
      else ports.report("info","Exact Revolve: click the profile curve, then press Enter. Esc cancels.");
      return true;
    },
    cancel,
    active:()=>!!draft,
  };
}
