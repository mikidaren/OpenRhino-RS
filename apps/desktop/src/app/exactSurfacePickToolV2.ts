import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactCurveConstructionRequestV2} from "./exactCurveConstructionV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

type XYZ=Readonly<{x:number;y:number;z:number}>;
type Name="Revolve"|"Sweep1"|"Sweep2"|"PlanarSrf"|"Loft";
export type ExactPointCurvePreparationV2 = Readonly<{
  type:"curve_points"; bodyId:string; points:readonly XYZ[]; mode:"controls"|"interpolate";
  degree?:number; closed:boolean;
}>;
export type ExactSurfaceFeatureV2 = ExactCurveConstructionRequestV2 | ExactPointCurvePreparationV2
  | Readonly<{type:"revolve";bodyId:string;profile:string;origin:XYZ;axis:XYZ;radians:number}>
  | Readonly<{type:"sweep1";bodyId:string;rail:string;profile:string}>
  | Readonly<{type:"sweep2";bodyId:string;railA:string;railB:string;profile:string}>
  | Readonly<{type:"planar_srf_curves";bodyId:string;authored?:true;curves:readonly string[];frame:KernelDisplayPlacementV2}>
  | Readonly<{type:"loft_curves";bodyId:string;authored?:true;sections:readonly string[]}>;
export type PreparedSurfaceV2 = Readonly<{kind:"prepared";command:Readonly<Record<string,unknown>>}> |
  Readonly<{kind:"rejected";code:string}>;
type Ports=Readonly<{
  current:()=>ExactAuthoringLeaseV2|undefined|null;
  prepare:(lease:ExactAuthoringLeaseV2,feature:ExactSurfaceFeatureV2)=>Promise<PreparedSurfaceV2>;
  execute:(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>)=>Promise<{kind:string;code?:string}>;
  report:(severity:"info"|"error"|"result",message:string)=>void;
  mintId:()=>string;
  selectedCurves?:()=>readonly ExactCurvePickV2[];
  loftReview?:{
    owner():object|undefined;resolve(hit:ExactCurvePickV2):KernelCurveRenderCacheV2|undefined;
    session():InteractiveSessionState|null;setSession(mode:InteractiveSessionState|null):void;
  };
}>;
type AxisArgs=Readonly<{origin:XYZ;axis:XYZ;radians:number}>;
type Draft={name:Name;lease:ExactAuthoringLeaseV2;creation?:ExactLayerCreationV2;axis?:AxisArgs;frame?:KernelDisplayPlacementV2;picks:string[];busy:boolean;
  operands?:ExactCurvePickV2[];owner?:object;select?:InteractiveSessionState;mode?:InteractiveSessionState;
};
const WORLD_XY_FRAME:KernelDisplayPlacementV2={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const same=(a:ExactAuthoringLeaseV2|undefined|null,b:ExactAuthoringLeaseV2)=>
  !!a&&a.documentId===b.documentId&&a.revision===b.revision;
const scalar=(raw:string)=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(raw)?Number(raw):NaN;
const cues={Revolve:["profile"],Sweep1:["rail","profile"],Sweep2:["first rail","second rail","section"]} as const;
export const isExactSurfaceFeatureV2=(name:string):name is Name=>name==="Revolve"||name==="Sweep1"||name==="Sweep2"||name==="PlanarSrf"||name==="Loft";
function vec(raw:string,read:(token:string)=>number|null):XYZ|undefined{
  const parts=raw.split(",");if(parts.length!==3)return;
  const [x,y,z]=parts.map(read);
  if(x===null||y===null||z===null||![x,y,z].every(Number.isFinite))return;
  return {x,y,z};
}
function axisArgs(raw:string,units:MeasurementUnit):AxisArgs|undefined{
  const values=new Map<string,string>();
  for(const pair of raw.trim().split(/\s+/)){
    const p=/^(origin|axis|angle)=(\S+)$/i.exec(pair); if(!p)return;
    const key=p[1].toLowerCase();if(values.has(key))return;values.set(key,p[2]);
  }
  const origin=vec(values.get("origin")??"",v=>parseModelLength(v,units));
  const axis=vec(values.get("axis")??"",scalar),angle=scalar(values.get("angle")??"");
  if(!origin||!axis||!Number.isFinite(angle)||angle===0||Math.abs(angle)>360||
    !Number.isFinite(Math.hypot(axis.x,axis.y,axis.z))||Math.hypot(axis.x,axis.y,axis.z)===0)return;
  return {origin,axis,radians:angle*Math.PI/180};
}

// Read only the ordered native display samples. These are inspection glyphs,
// never operands fed back to the kernel. Closed seams and flips are not implemented.
type Pt=[number,number,number];
const palette=["#00bfff","#ffb347","#bb88ff","#69db7c","#ff8fa3","#ffe066","#72efdd","#ffa8a8"];
function loftDirections(rows:readonly KernelCurveRenderCacheV2[]):InteractivePreview|undefined{
  const guideLines:InteractivePreview["guideLines"]=[], markers:Pt[]=[];
  for(const [i,row] of rows.entries()){
    if(row.representation==="conic_polyline"||row.positions.length<2)return;
    const f=row.placement,world=([x,y,z]:readonly number[]):Pt=>["x","y","z"].map(k=>{
      const a=k as keyof XYZ;return f.origin[a]+x*f.x_axis[a]+y*f.y_axis[a]+z*f.normal[a];}) as Pt;
    const pp=row.positions.map(world),length=(p:Pt,q:Pt)=>Math.hypot(p[0]-q[0],p[1]-q[1],p[2]-q[2]);
    if(!pp.every(p=>p.every(Number.isFinite))||length(pp[0],pp[pp.length-1])<=1e-7)return;
    const spans=pp.slice(1).map((p,j)=>length(p,pp[j])),total=spans.reduce((a,b)=>a+b,0);
    if(!Number.isFinite(total)||total<=1e-5)return;
    let j=0,at=total/2;while(j<spans.length-1&&at>spans[j])at-=spans[j++];
    const size=spans[j];if(size<=1e-10)return;
    const u=pp[j+1].map((n,k)=>(n-pp[j][k])/size) as Pt;
    const head=pp[j].map((n,k)=>n+u[k]*at) as Pt,scale=total*.08;
    const v:Pt=Math.abs(u[2])<.8?[u[1],-u[0],0]:[0,u[2],-u[1]],vl=Math.hypot(...v);
    const guide=(from:Pt,to:Pt)=>guideLines.push({from,to,color:palette[i],dashed:false});
    guide(pp[0],pp[1]); // starting marker and direction arrow identify the authored orientation
    for(const sign of [-1,1])guide(head.map((n,k)=>n-scale*u[k]+sign*scale*.42*v[k]/vl) as Pt,head);
    markers.push(pp[0]);
  }
  return {curves:[],meshes:[],markers,guideLines};
}

/** Only minted picks from the current read frame can supply operands. The
 * final pick runs one revision-pinned command, never a chain of scene edits. */
export function createExactSurfacePickToolV2(ports:Ports){
  let pending:Draft|undefined;
  const help=(d:Draft)=>{
    if(d.name==="PlanarSrf")return ports.report("info",`Exact PlanarSrf: ${d.picks.length} curve${d.picks.length===1?"":"s"} selected; press Enter to build. Esc cancels.`);
    if(d.name==="Loft")return ports.report("info",`Exact Loft: ${d.picks.length} section${d.picks.length===1?"":"s"} selected in order; press Enter to review section directions. Esc cancels.`);
    ports.report("info",`Exact ${d.name}: click the ${cues[d.name][d.picks.length]}. Esc cancels.`);
  };
  function cancel(announce=true){
    if(!pending)return false;
    const retired=pending,name=retired.name;pending=undefined;
    const ui=ports.loftReview,ownedMode=retired.mode??retired.select;
    if(ownedMode&&ui?.session()===ownedMode)ui.setSession(null);
    if(announce)ports.report("info",`Exact ${name}: selection cancelled. No geometry changed.`);
    return true;
  }
  // Use the workbench's existing native post-selection route (also used by
  // Properties/Block); never treat a surface click's XYZ as a section ID.
  function collectLoft(d:Draft){
    const ui=ports.loftReview;
    if(!ui||!d.owner)return;
    if(ui.session()&&ui.session()!==d.select){cancel(false);return;}
    const active=()=>pending===d&&!d.mode&&ui.session()===d.select&&d.owner===ui.owner()&&same(ports.current(),d.lease)&&d.creation?.current()!==false;
    const accept=()=>{if(active())void finish();else if(pending===d)cancel(false);};
    const prompt="Select open sections in order ("+d.picks.length+"/8). Enter to review section directions; Esc cancels.";
    d.select={commandName:"Loft",stepIndex:0,prompt,options:{},pickedPoints:[],selectedTargetIds:[...d.picks],
      pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactTransformPostSelect:active,exactDocumentFinish:accept,exactDocumentCancel:()=>{if(pending===d)cancel();},
      exactDocumentText:raw=>{if(!raw.trim())accept();else ports.report("info",prompt);return true;}};
    ui.setSession(d.select);
  }
  // A marquee with multiple hits has no defensible section order. Reject it
  // without passing through to an unrelated selection or persisting any edit.
  function selectLoft(hits:{bodies:readonly unknown[];curves:readonly ExactCurvePickV2[];points?:readonly unknown[]},
      mode:"replace"|"add"|"remove"|"toggle"):"add"|"remove"|"refused"|undefined{
    const d=pending,ui=ports.loftReview;
    if(!d||d.name!=="Loft"||!d.select||d.mode||!ui)return;
    if(d.busy||ui.session()!==d.select||d.owner!==ui.owner()||!(same(ports.current(),d.lease)&&d.creation?.current()!==false))return "refused";
    if(hits.bodies.length||hits.points?.length||hits.curves.length!==1){
      ports.report("info","Loft: select one open section at a time to preserve the order.");return "refused";}
    const h=hits.curves[0];if(!same(h,d.lease)||!ui.resolve(h))return "refused";
    const index=d.picks.indexOf(h.entityId),remove=mode==="remove"||(mode==="toggle"&&index>=0);
    if(remove){
      if(index<0)return "refused";d.picks.splice(index,1);d.operands!.splice(index,1);
    }else{
      if(index>=0||d.picks.length>=8)return "refused";d.picks.push(h.entityId);d.operands!.push(h);
    }
    collectLoft(d);return remove?"remove":"add";
  }
  function reviewLoft(d:Draft,bodyId:string,command:Readonly<Record<string,unknown>>){
    const ui=ports.loftReview,ops=d.operands??[];
    const rows=ui&&ops.map(p=>ui.resolve(p));
    const preview=rows&&rows.every((r):r is KernelCurveRenderCacheV2=>!!r)?loftDirections(rows):undefined;
    const live=()=>pending===d&&!!ui&&!!d.owner&&d.owner===ui.owner()&&same(ports.current(),d.lease)&&d.creation?.current()!==false
      &&ops.length===d.picks.length&&ops.every((p,i)=>p.entityId===d.picks[i]&&!!rows?.[i]&&ui.resolve(p)===rows[i]);
    const stop=()=>{cancel(false);ports.report("error","Loft: direction review is unavailable or expired. No geometry changed.");};
    if(!preview||!ui||!live()||!d.select||ui.session()!==d.select){stop();return;}
    try{
      if(d.creation?.authored){
        if(command.type!=="loft_sections"||command.id!==bodyId||!Array.isArray(command.sections)||command.sections.length!==d.picks.length){stop();return;}
      }else{
        const body=command.type==="import_brep"&&typeof command.archive==="string"&&JSON.parse(command.archive);
        if(body?.schema!=="tomo.brep/2"||body.id!==bodyId||body.shells?.length!==1||body.shells[0]?.kind!=="open"){stop();return;}
      }
    }catch{stop();return;}
    let style=false;
    const active=()=>live()&&ui.session()===d.mode;
    const text=async(raw:string)=>{
      if(pending!==d||d.busy)return;
      if(!active()){stop();return;}
      const token=raw.trim().replace(/^_/,"").toLowerCase();
      if(!style&&(token==="directions"||token==="directions=accept")){style=true;show();return;}
      if(style&&(token==="normal"||token==="style=normal")){
        const wrapped=d.creation?.wrap(command,d.lease);
        if(wrapped?.kind==="rejected"){ports.report("info",wrapped.reason);return;}
        d.busy=true;cancel(false);
        const result=await ports.execute(d.lease,wrapped?.command??command).catch(()=>({kind:"unverified"}));
        ports.report(result.kind==="published"?"result":"error",result.kind==="published"?"Exact Loft: published.":"Loft: could not verify the edit.");return;
      }
      ports.report("info",style?"Loft: select Normal to create; other styles and ClosedLoft are not supported.":"Loft: inspect the arrows, then accept Directions. Reversing sections is not supported.");
    };
    const show=()=>{
      const colors=["cyan","orange","violet","green","pink","yellow","teal","peach"];
      const order=ops.map((o,i)=>(i+1)+" "+colors[i]+": "+o.entityId).join(" → ");
      const options:Record<string,string>=style?{Normal:"Create"}:{Directions:"Accept"};
      d.mode={commandName:"Loft",stepIndex:style?2:1,selectedTargetIds:[...d.picks],pickedPoints:[],canFinishWithEnter:false,pickConstraint:{kind:"cplane"},
        prompt:style?"Confirm Normal (native open loft). Loose, Tight, StraightSections and ClosedLoft are unavailable. Esc cancels.":
          "Review start markers and direction arrows in section order "+order+". Open sections have no seam. Accept Directions or Esc to reselect.",
        options,exactCurveConstruction:{point:()=>{},text:raw=>void text(raw),preview:()=>active()?preview:null}};
      ui.setSession(d.mode);
    };
    d.busy=false;show();
  }
  async function submit(d:Draft){
    d.busy=true;
    try{
      const [a,b,c]=d.picks,bodyId=ports.mintId();
      const feature:ExactSurfaceFeatureV2=d.name==="Revolve"?{type:"revolve",bodyId,profile:a,...d.axis!}:
        d.name==="Sweep1"?{type:"sweep1",bodyId,rail:a,profile:b}:
          d.name==="Sweep2"?{type:"sweep2",bodyId,railA:a,railB:b,profile:c}:
            d.name==="PlanarSrf"?{type:"planar_srf_curves",bodyId,curves:[...d.picks],frame:d.frame??WORLD_XY_FRAME,...(d.creation?.authored?{authored:true as const}:{})}:
              {type:"loft_curves",bodyId,sections:[...d.picks],...(d.creation?.authored?{authored:true as const}:{})};
      const prepared=await ports.prepare(d.lease,feature);
      if(pending!==d)return true;
      if(d.name==="Loft"&&prepared.kind==="prepared"&&same(ports.current(),d.lease)&&d.creation?.current()!==false){
        reviewLoft(d,bodyId,prepared.command);return true;
      }
      cancel(false);
      if(!(same(ports.current(),d.lease)&&d.creation?.current()!==false)){ports.report("error",`Exact ${d.name}: document changed. No geometry changed by this command.`);return true;}
      if(prepared.kind!=="prepared"){ports.report("error",`Exact ${d.name}: ${prepared.code}. No geometry changed.`);return true;}
      const wrapped=d.creation?.wrap(prepared.command,d.lease);
      if(wrapped?.kind==="rejected"){ports.report("info",wrapped.reason);return true;}
      const result=await ports.execute(d.lease,wrapped?.command??prepared.command);
      ports.report(result.kind==="published"?"result":"error",result.kind==="published"?
        `Exact ${d.name}: published.`:`Exact ${d.name}: ${result.code??result.kind}. No mesh fallback was used.`);
    }catch{
      if(pending===d)pending=undefined;
      ports.report("error",`Exact ${d.name}: could not verify the edit. No mesh fallback was used.`);
    }
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,frame?:KernelDisplayPlacementV2,creation?:ExactLayerCreationV2){
    if(!isExactSurfaceFeatureV2(name))return false;
    cancel(false);
    const lease=ports.current();
    if(!lease){ports.report("info",`Exact ${name}: open an exact document containing the source curves first.`);return true;}
    if(name==="PlanarSrf"||name==="Loft"){
      if(raw.trim()){ports.report("info",`Exact ${name}: run the command alone, then click the curves and press Enter.`);return true;}
      const operands=[...new Map((ports.selectedCurves?.()??[]).filter(hit=>same(hit,lease)&&hit.kind==="curve"&&hit.entityId.trim()).map(hit=>[hit.entityId,hit] as const)).values()];
      const preselected=operands.map(hit=>hit.entityId);
      const d:Draft={name,lease,creation,frame:frame??WORLD_XY_FRAME,picks:preselected,busy:false,operands,owner:ports.loftReview?.owner()};
      pending=d;
      if(name==="PlanarSrf"&&preselected.length>=1&&preselected.length<=33){void submit(d);return true;}
      if(name==="Loft"&&preselected.length>8){cancel(false);ports.report("error","Loft: select 2–8 ordered open sections. No geometry changed.");return true;}
      if(name==="Loft"){collectLoft(d);if(pending!==d)return true;}
      if(name==="Loft"&&preselected.length>=2){help(d);return true;}
      if(name==="PlanarSrf")ports.report("info","Exact PlanarSrf: click 1+ closed coplanar curves, then press Enter. Esc cancels.");
      else if(preselected.length===1)ports.report("info","Exact Loft: 1 section selected; click 1+ more curves in order, then press Enter. Esc cancels.");
      else ports.report("info","Exact Loft: click 2–8 curves in order, then press Enter. Esc cancels.");
      return true;
    }
    const axis=name==="Revolve"?axisArgs(raw,units):undefined;
    if(name==="Revolve"?!axis:!!raw.trim()){
      ports.report("info",name==="Revolve"?
        "Exact Revolve: enter Origin=x,y,z Axis=x,y,z Angle=degrees, then click the profile.":
        `Exact ${name}: run the command alone, then click the curves in order.`);
      return true;
    }
    pending={name,lease,axis,picks:[],busy:false};
    help(pending);return true;
  }
  async function pick(hit:ExactCurvePickV2){
    const d=pending;if(!d)return false;
    if(!(same(ports.current(),d.lease)&&d.creation?.current()!==false)||!same(hit,d.lease)){
      cancel(false);ports.report("error",`Exact ${d.name}: selection expired. No geometry changed.`);return true;
    }
    if(d.busy||d.mode)return true;
    if(hit.kind!=="curve"||!hit.entityId.trim()||d.picks.includes(hit.entityId)){help(d);return true;}
    if(d.name==="PlanarSrf"||d.name==="Loft"){
      const cap=d.name==="PlanarSrf"?33:8;
      if(d.picks.length>=cap){ports.report("info",`Exact ${d.name}: ${cap} is the maximum; press Enter to build. Esc cancels.`);return true;}
      d.picks.push(hit.entityId);d.operands?.push(hit);if(d.name==="Loft")collectLoft(d);help(d);return true;
    }
    d.picks.push(hit.entityId);
    if(d.picks.length<cues[d.name].length){help(d);return true;}
    await submit(d);
    return true;
  }
  async function finish():Promise<boolean>{
    const d=pending;
    if(!d||(d.name!=="PlanarSrf"&&d.name!=="Loft"))return false;
    if(!(same(ports.current(),d.lease)&&d.creation?.current()!==false)){
      cancel(false);ports.report("error",`Exact ${d.name}: selection expired. No geometry changed.`);return true;
    }
    if(d.busy||d.mode)return true;
    if(d.name==="PlanarSrf"&&d.picks.length<1){
      ports.report("info","Exact PlanarSrf: select at least 1 closed coplanar curve before pressing Enter.");return true;
    }
    if(d.name==="Loft"&&d.picks.length<2){
      ports.report("info","Exact Loft: select at least 2 curves in order before pressing Enter.");return true;
    }
    if(d.name==="Loft"&&d.select&&(ports.loftReview?.session()!==d.select||ports.loftReview.owner()!==d.owner)){
      cancel(false);return true;
    }
    await submit(d);return true;
  }
  return {start,pick,finish,cancel,selectLoft};
}
