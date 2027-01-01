import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {ExactCurveExtrudePreviewV2} from "./exactCurveExtrudePreviewV2";
import type {CircleHeightPort} from "./exactCircleHeightPortV2";
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {PreparedSurfaceV2} from "./exactSurfacePickToolV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

type Pt=[number,number,number];
type XYZ=Readonly<{x:number;y:number;z:number}>;
export type ExactCurveConstructionNameV2="ExtrudeCrv"|"Offset";
export const isExactCurveConstructionV2=(name:string):name is ExactCurveConstructionNameV2=>
  name==="ExtrudeCrv"||name==="Offset";
type Input=Readonly<{bodyId:string;profile:string;frame:KernelDisplayPlacementV2}>;
export type ExactCurveConstructionRequestV2 =
  | Readonly<Input & {type:"extrude_curve";distance:number;authored?:true;solid?:boolean;bothSides?:true;sourcePlane?:true}>
  | Readonly<Input & {type:"offset_curve";distance?:number;sidePoint:XYZ}>;

export type ExactCurveConstructionCaptureV2={
  /** Use the selected native curve's world-space pick, never the CPlane intersection. */
  curveTarget?: Readonly<{entityId:string;documentId:string;revision:number}>;
  point(point:Pt,source?:import("../types/blueprint").InteractiveViewportPointSource):void;
  text(raw:string,cursor?:Pt):void;
  /** A held primary button edits the value; its release confirms the last point. */
  dragToPick?:true;
  constrainPoint?(point:Pt,shift:boolean):Pt;
  finish?():void;
  hover?(point:Pt):void;
  /** Clear the transient drawn preview when no valid viewport ray exists. */
  hoverInvalid?():void;
  /** Authored input rubberband may not outlive its pinned layer/document. */
  layerAuthorityCurrent?():boolean;
  preview(point:Pt):InteractivePreview|null;
};
type Ports={
  circleHeight?:CircleHeightPort;
  extrudePreview:ExactCurveExtrudePreviewV2;
  current():ExactAuthoringLeaseV2|undefined;
  resolve(pick:ExactCurvePickV2):KernelCurveRenderCacheV2|undefined;
  selected():ExactCurvePickV2|undefined;
  session():InteractiveSessionState|null;
  setSession(session:InteractiveSessionState|null):void;
  prepare(lease:ExactAuthoringLeaseV2,request:ExactCurveConstructionRequestV2):Promise<PreparedSurfaceV2>;
  execute(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string}>;
  mintId():string;
  report(kind:"info"|"error"|"result",message:string):void;
};

type Draft={
  name:ExactCurveConstructionNameV2; lease:ExactAuthoringLeaseV2;creation?:ExactLayerCreationV2;
  frame:KernelDisplayPlacementV2; units:MeasurementUnit; pick?:ExactCurvePickV2;
  stage:"select"|"height"|"distance"|"side"; distance?:number; through?:boolean; solid?:boolean; fixedSolid?:true; bothSides?:boolean;
  previewJob?:Promise<void>; profilePoint?:Pt;
  mode?:InteractiveSessionState; submitting?:boolean;
};
const EPS=1e-9;
const xyz=(p:Pt)=>({x:p[0],y:p[1],z:p[2]});
const tuple=(p:XYZ):Pt=>[p.x,p.y,p.z];
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul=(a:Pt,b:number):Pt=>[a[0]*b,a[1]*b,a[2]*b];
const dot=(a:Pt,b:Pt)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross=(a:Pt,b:Pt):Pt=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const unit=(p:Pt)=>mul(p,1/Math.max(EPS,Math.hypot(...p)));
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  a?.documentId===b.documentId&&a.revision===b.revision;
const worldCurve=(cache:KernelCurveRenderCacheV2)=>{
  const {origin,x_axis,y_axis,normal}=cache.placement;
  return cache.positions.map(([x,y,z])=>add(tuple(origin),add(mul(tuple(x_axis),x),add(mul(tuple(y_axis),y),mul(tuple(normal),z)))));
};
const prompt=(d:Draft)=>d.stage==="height"?"Pick extrusion height or type a distance:"
  :d.stage==="distance"?"Set offset distance or choose ThroughPoint:"
  :d.stage==="side"?"Click the side to offset:":"Select an exact curve and confirm with Enter:";
const lines=(points:Pt[])=>points.slice(1).map((to,i)=>({from:points[i],to}));
const measure=(d:Draft,distance:number,anchor:Pt,guideLines:InteractivePreview["guideLines"]):InteractivePreview=>
  ({curves:[],meshes:[],markers:[],guideLines,dimensionLabel:formatMeasurement(Math.abs(distance),1,d.units),dimensionAnchor:anchor});

/** Read-projection chords are used only to show a provisional guide. The
 * worker computes the offset sign, radius and distance from the canonical curve. */
function offsetDisplay(d:Draft,points:Pt[],pointer:Pt):InteractivePreview|null{
  const normal=tuple(d.frame.normal);
  let closest:{delta:Pt,point:Pt;distance:number}|undefined;
  for(let i=1;i<points.length;i++){
    const a=points[i-1],edge=sub(points[i],a),len=dot(edge,edge);
    if(len<=EPS*EPS)continue;
    const slope=dot(sub(pointer,a),edge)/len,foot=add(a,mul(edge,Math.min(1,Math.max(0,slope))));
    const delta=sub(pointer,foot),distance=dot(delta,delta),sign=dot(delta,unit(cross(normal,edge)));
    if(!closest||distance<closest.distance)closest={delta:[sign,0,0],point:foot,distance};
  }
  if(!closest||Math.abs(closest.delta[0])<=EPS)return null;
  const distance=d.through?closest.delta[0]:Math.sign(closest.delta[0])*(d.distance??0);
  const closed=Math.hypot(...sub(points[0],points[points.length-1]))<=EPS;
  const ghost=points.map((p,i)=>{
    const before=points[i?i-1:closed?points.length-2:0],
      after=points[i+1]??(closed?points[1]:p);
    return add(p,mul(unit(cross(normal,sub(after,before))),distance));
  });
  return measure(d,distance,pointer,[...lines(ghost),{from:closest.point,to:pointer,dashed:true}]);
}

/** Read-only straight edges from the exact Rust preparation, never from source display chords.
 * An unsupported curve edge is not replaced with a fabricated straight segment. */
function preparedLineGuides(reply:PreparedSurfaceV2,id:string,origin:Pt|undefined,axis:Pt,distance:number):InteractivePreview["guideLines"]|undefined {
  const cmd=reply.kind==="prepared"&&reply.command;
  if(!origin||!cmd||cmd.type!=="import_brep"||typeof cmd.archive!=="string")return;
  const isXYZ=(v:unknown):v is XYZ=>!!v&&typeof v==="object"&&["x","y","z"].every(k=>Number.isFinite((v as Record<string,unknown>)[k]));
  try {
    const b=JSON.parse(cmd.archive);
    if(b?.schema!=="tomo.brep/2"||b.id!==id||!Array.isArray(b.edges)||!b.edges.length||b.edges.length>4096)return;
    const f=b.placement;
    if(!f||![f.origin,f.x_axis,f.y_axis,f.normal].every(isXYZ))return;
    const world=(v:XYZ):Pt=>add(tuple(f.origin),add(mul(tuple(f.x_axis),v.x),add(mul(tuple(f.y_axis),v.y),mul(tuple(f.normal),v.z))));
    const guides:{from:Pt;to:Pt}[]=[];
    let low=Infinity,high=-Infinity;
    for(const e of b.edges){
      if(e?.curve?.kind!=="line"||!isXYZ(e.curve.start)||!isXYZ(e.curve.end))return;
      const from=world(e.curve.start),to=world(e.curve.end);
      if(!from.every(Number.isFinite)||!to.every(Number.isFinite))return;
      for(const p of [from,to]){
        const projection=dot(sub(p,origin),axis);
        low=Math.min(low,projection);high=Math.max(high,projection);
      }
      guides.push({from,to});
    }
    // A same-ID, well-formed single-sided body is still the wrong reply.
    const h=Math.abs(distance),tolerance=Math.max(h*1e-6,Math.max(EPS,32*Number.EPSILON*Math.max(h,...origin.map(Math.abs))));
    if(!Number.isFinite(low)||!Number.isFinite(high)||Math.abs(low+h)>tolerance||Math.abs(high-h)>tolerance)return;
    return guides;
  }catch{return;}
}

export function createExactCurveConstructionV2(ports:Ports){
  let draft:Draft|undefined;
  const qualified=(d:Draft)=>same(ports.current(),d.lease)&&d.creation?.current()!==false;
  function cancel(announce=true){
    if(!draft)return false;
    ports.circleHeight?.cancel();
    if(draft.name==="ExtrudeCrv")ports.extrudePreview.cancel();
    const d=draft;draft=undefined;
    if(d.mode&&ports.session()===d.mode)ports.setSession(null);
    if(announce)ports.report("info",d.name+": cancelled without writing geometry.");
    return true;
  }
  function capture(d:Draft){
    const cache=d.pick&&ports.resolve(d.pick);
    if(!cache||cache.positions.length<2||!qualified(d)){
      cancel(false);ports.report("info",d.name+": the selected exact curve is no longer available.");return;
    }
    const points=worldCurve(cache), basePoint=points[0],axis=tuple(d.frame.normal);
    d.profilePoint=basePoint;
    const usable=()=>draft===d&&ports.session()===d.mode&&qualified(d)&&!!d.pick&&!!ports.resolve(d.pick);
    let nextDistance:number|undefined,shown:{distance:number;guides:InteractivePreview["guideLines"]|undefined}|undefined,epoch=0;
    const nativeHover=()=>!d.bothSides||d.solid===false;
    const circle=()=>!!ports.circleHeight&&d.bothSides&&d.solid!==false&&cache.representation==="conic_polyline";
    const circleRequest=(distance:number)=>({lease:d.lease,pick:d.pick!,frame:d.frame,distance,creation:d.creation,current:()=>usable()&&!!circle()});
    const invalidatePreview=()=>{ports.circleHeight?.cancel();if(d.name==="ExtrudeCrv")ports.extrudePreview.cancel();
      ++epoch;nextDistance=undefined;shown=undefined;};
    const setMode=()=>{
      const options:Record<string,string>=d.name==="Offset"
        ?{Distance:d.distance===undefined?"":String(d.distance),ThroughPoint:d.through?"Yes":"No"}
        :{Solid:d.solid===false?"No":"Yes",BothSides:d.bothSides?"Yes":"No"};
      d.mode={commandName:d.name,stepIndex:1,prompt:prompt(d),options,pickedPoints:[],selectedTargetIds:[cache.entityId],
        pickConstraint:d.stage==="height"?{kind:"surface-distance",basePoint,axis}:{kind:"cplane"},
        canFinishWithEnter:false,exactDocumentCancel:()=>{if(draft===d)cancel(false);},
        exactCurveConstruction:{point,text,preview,hover,hoverInvalid(){
          if(d.stage==="height"&&nativeHover()&&!d.submitting)invalidatePreview();
        }}};
      ports.setSession(d.mode);
      ports.report("info",d.mode.prompt);
    };
    d.stage=d.name==="ExtrudeCrv"?"height":d.distance===undefined&&!d.through?"distance":"side";
    // Coalesce pointer moves while one read-only Rust request owns the document.
    // The selected curve's display tessellation is never the extrusion profile.
    const drain=()=>{
      if(d.previewJob||!usable()||d.stage!=="height"||d.submitting||nextDistance===undefined)return;
      const distance=nextDistance,version=epoch,bodyId=ports.mintId();
      nextDistance=undefined;
      const native=nativeHover();
      const request={type:"extrude_curve",profile:cache!.entityId,bodyId,frame:d.frame,sourcePlane:true,
        distance,solid:d.solid,...(d.bothSides?{bothSides:true as const}:{}),...(native&&d.creation?.authored?{authored:true as const}:{})} as const;
      d.previewJob=(async()=>{
        try{
          if(native){
            await ports.extrudePreview.retire();
            if(version!==epoch||!usable()||d.submitting||(nextDistance!==undefined&&nextDistance!==distance))return;
          }
          const reply=await ports.prepare(d.lease,request);
          if(version!==epoch||!usable()||d.submitting||
             (nextDistance!==undefined&&nextDistance!==distance))return;
          if(native){
            if(reply.kind!=="prepared"){ports.extrudePreview.cancel();return;}
            const wrapped=d.creation?.wrap(reply.command,d.lease);
            if(wrapped?.kind==="rejected"){ports.extrudePreview.cancel();return;}
            ports.extrudePreview.show({lease:d.lease,id:bodyId,command:wrapped?.command??reply.command,
              current:()=>version===epoch&&usable()&&!d.submitting&&(nextDistance===undefined||nextDistance===distance)});
            shown={distance,guides:[]};
          }else shown={distance,guides:preparedLineGuides(reply,bodyId,basePoint,axis,distance)};
          // Invalidate React's memo even if the mouse is no longer moving.
          d.mode={...d.mode!};ports.setSession(d.mode);
        }catch{/* A refused/unavailable read must not leave a made-up ghost. */}
      })().finally(()=>{d.previewJob=undefined;if(nextDistance!==undefined&&nextDistance!==shown?.distance)drain();});
    };
    function hover(p:Pt){
      if(!qualified(d)){cancel(false);return;}
      if(!usable()||d.stage!=="height"||d.submitting)return;
      const distance=dot(sub(p,basePoint),axis);
      if(!Number.isFinite(distance)||Math.abs(distance)<=EPS){invalidatePreview();return;}
      if(circle()){ports.circleHeight!.hover(circleRequest(distance));return;}
      if(shown?.distance===distance&&!d.previewJob)return;
      nextDistance=distance;drain();
    }
    function submitHeight(distance:number){
      if(!circle()){void submit(d,{distance,solid:d.solid});return;}
      if(!Number.isFinite(distance)||Math.abs(distance)<=EPS){ports.report("info","ExtrudeCrv: specify a finite nonzero height.");return;}
      d.submitting=true;
      void ports.circleHeight!.confirm(circleRequest(distance)).then(ok=>{if(ok&&draft===d)cancel(false);})
        .catch(()=>ports.report("error","ExtrudeCrv: native circle preview unavailable; no fallback."))
        .finally(()=>{d.submitting=false;});
    }
    function point(p:Pt){
      if(!qualified(d)){cancel(false);return;}
      if(!usable()||!p.every(Number.isFinite)||d.submitting)return;
      if(d.stage==="distance"){ports.report("info",prompt(d));return;}
      if(d.stage==="height"){submitHeight(dot(sub(p,basePoint),axis));return;}
      void submit(d,{sidePoint:xyz(p),distance:d.through?undefined:d.distance});
    }
    function text(raw:string){
      if(!qualified(d)){cancel(false);return;}
      if(!usable()||d.submitting)return;
      const trimmed=raw.trim().replace(/^_/,"");
      if(d.stage==="height"){
        const both=/^bothsides(?:\s*=\s*(yes|no))?$/i.exec(trimmed);
        if(both){invalidatePreview();d.bothSides=both[1]?both[1].toLowerCase()==="yes":!d.bothSides;setMode();return;}
        const solid=/^solid(?:\s*=\s*(yes|no))?$/i.exec(trimmed);
        if(solid&&d.fixedSolid){ports.report("info","ExtrudeCrvSolid: this tool keeps Solid=Yes.");return;}
        if(solid){invalidatePreview();d.solid=solid[1]?solid[1].toLowerCase()==="yes":d.solid===false;setMode();return;}
        const value=parseModelLength(trimmed,d.units);
        if(value!==null){submitHeight(value);return;}
      }else{
        if(/^throughpoint(?:\s*=\s*(?:yes|no))?$/i.test(trimmed)){
          d.through=!/no$/i.test(trimmed);d.stage=d.through||d.distance!==undefined?"side":"distance";setMode();return;
        }
        const value=parseModelLength(trimmed.replace(/^distance\s*=\s*/i,""),d.units);
        if(value!==null&&value>EPS){d.distance=value;d.through=false;d.stage="side";setMode();return;}
      }
      ports.report("info",prompt(d));
    }
    function preview(p:Pt):InteractivePreview|null{
      if(!usable()||d.submitting||!p.every(Number.isFinite))return null;
      if(d.stage==="side")return offsetDisplay(d,points,p);
      if(d.stage!=="height")return null;
      const distance=dot(sub(p,basePoint),axis);
      if(Math.abs(distance)<=EPS)return null;
      if(d.bothSides||shown?.distance===distance)return shown?.distance===distance&&shown.guides
        ?measure(d,distance,p,shown.guides):null;
      const delta=mul(axis,distance),top=points.map(q=>add(q,delta));
      const stride=Math.max(1,Math.floor(points.length/12));
      const risers=points.flatMap((from,i)=>i%stride===0?[{from,to:top[i]}]:[]);
      return measure(d,distance,top[0],[...lines(top),...risers,{from:basePoint,to:top[0],dashed:true}]);
    }
    setMode();
  }
  async function submit(d:Draft,parameters:{sidePoint:XYZ;distance?:number}|{distance:number;solid?:boolean}){
    if(!d.pick||!qualified(d)||d.submitting)return;
    if(!("sidePoint" in parameters)&&(!Number.isFinite(parameters.distance)||Math.abs(parameters.distance)<=EPS)){
      ports.report("info","ExtrudeCrv: specify a finite nonzero height.");return;
    }
    const input={bodyId:ports.mintId(),profile:d.pick.entityId,frame:d.frame};
    const request:ExactCurveConstructionRequestV2="sidePoint" in parameters?
      {...input,...parameters,type:"offset_curve"}:{...input,...parameters,type:"extrude_curve",sourcePlane:true as const,...(d.creation?.authored?{authored:true as const}:{}),...(d.bothSides?{bothSides:true as const}:{})};
    d.submitting=true;
    try{
      if(d.previewJob)await d.previewJob;
      if(request.type==="extrude_curve"&&(!d.bothSides||d.solid===false))await ports.extrudePreview.retire();
      if(draft!==d||ports.session()!==d.mode||!qualified(d)||!ports.resolve(d.pick))return;
      const response=await ports.prepare(d.lease,request);
      if(draft!==d||ports.session()!==d.mode||!qualified(d)||!ports.resolve(d.pick))return;
      if(response.kind!=="prepared"){
        ports.report("error",d.name+": "+response.code+". No geometry changed.");
        return;
      }
      if(d.bothSides&&d.solid!==false&&!d.creation?.authored&&!("sidePoint" in parameters)&&!preparedLineGuides(response,input.bodyId,d.profilePoint,tuple(d.frame.normal),parameters.distance)){
        ports.report("error","ExtrudeCrv: no certified two-sided line-profile result. No geometry changed.");return;
      }
      const wrapped=d.creation?.wrap(response.command,d.lease);
      if(wrapped?.kind==="rejected"){ports.report("info",wrapped.reason);return;}
      const command=wrapped?.command??response.command;
      let result;
      if(request.type==="extrude_curve"){
        const current=()=>draft===d&&ports.session()===d.mode&&qualified(d)&&!!d.pick&&!!ports.resolve(d.pick);
        result=await ports.extrudePreview.confirm({lease:d.lease,id:input.bodyId,command,current});
        if(draft!==d&&result.kind!=="published")return;
        if(result.kind==="published"&&draft===d)cancel(false);
      }else{
        cancel(false);result=await ports.execute(d.lease,command);
      }
      ports.report(result.kind==="published"?"result":"error",result.kind==="published"?d.name+": exact result published."
        :d.name+": "+(result.code??result.kind)+". No mesh fallback was used.");
    }catch{
      if(draft===d)ports.report("error",d.name+": could not verify the preparation.");
      else ports.report("error",d.name+": could not verify the edit.");
    }finally{d.submitting=false;}
  }
  return {
    start(name:ExactCurveConstructionNameV2,raw:string,units:MeasurementUnit,frame:KernelDisplayPlacementV2,fixedSolid?:true,creation?:ExactLayerCreationV2){
      cancel(false);
      const lease=ports.current();
      if(!lease){ports.report("info",name+": open a live exact curve document first.");return;}
      if(fixedSolid&&(name!=="ExtrudeCrv"||raw.trim()))return;
      const d:Draft={name,lease,creation,frame,units,stage:"select",fixedSolid,solid:fixedSolid};
      if(raw.trim()){
        const value=name==="ExtrudeCrv"?/^_?(solid|bothsides)(?:\s*=\s*(yes|no))?$/i.exec(raw.trim())
          :/^_?(distance=(\S+)|throughpoint)$/i.exec(raw.trim());
        if(!value){ports.report("info",name+": unsupported options. No geometry changed.");return;}
        if(name==="ExtrudeCrv"){
          if(value[1].toLowerCase()==="bothsides")d.bothSides=value[2]?value[2].toLowerCase()==="yes":!d.bothSides;
          else d.solid=value[2]?value[2].toLowerCase()==="yes":d.solid===false;
        }
        else if(value[2]){
          const parsed=parseModelLength(value[2],units);
          if(parsed===null||parsed<=EPS){ports.report("info","Offset: enter a positive distance.");return;}
          d.distance=parsed;
        }else d.through=true;
      }
      draft=d;
      const selected=ports.selected();
      if(selected&&same(selected,lease)&&ports.resolve(selected)){d.pick=selected;capture(d);}
      else ports.report("info",prompt(d));
    },
    pick(hit:ExactCurvePickV2){
      const d=draft;if(!d)return false;
      if(!qualified(d)){cancel(false);return true;}
      if(d.stage==="select"&&same(hit,d.lease)&&ports.resolve(hit)){d.pick=hit;ports.report("info",prompt(d));}
      return true;
    },
    finish(){
      const d=draft;if(!d)return false;
      if(!qualified(d)){cancel(false);return true;}
      if(d.stage!=="select")return false;
      if(d.pick)capture(d);else ports.report("info",prompt(d));
      return true;
    },
    cancel,
    active:()=>!!draft,
  };
}
