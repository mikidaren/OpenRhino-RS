import {createSplitResultPreviewV2,paintPreviewFrameV2,waitForPreviewDrawV2,type SplitPreviewPortV2} from "./splitResultPreviewV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";
import type {M2Command} from "./m2ToolPortsV2";
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2,ExactPreviewOutputsLeaseV2} from "./exactAuthoringV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
type Pt=[number,number,number];
type XYZ=KernelDisplayPlacementV2["origin"];
type Name="Join"|"Explode"|"Split"|"Trim"|"Offset"|"Extend";
export const isOrderedExactEdit=(name:string):name is Name=>["Join","Explode","Split","Trim","Offset","Extend"].includes(name);
export type OffsetSourceV2="loose"|"bound"|"unsupported"|"unknown";
export type EditHit=Readonly<{id:string;kind:"body"|"curve"|"point";owns():boolean;projectionFace?:string;projectionPane?:import("../types/blueprint").CameraPreset;component?:Readonly<{kind:"edge"|"face";id:string}>;offsetSource?():OffsetSourceV2}>;
type OffsetCap="flat"|"round";
export type OffsetEdit={type:"curve_edit";edits:[{operation:"offset_picked";curve:string;chart:KernelDisplayPlacementV2;distance:number|null;both_sides?:true;corner?:"round";cap?:OffsetCap;pick:[number,number];output_prefix:string}]};
type PairOutcome={kind:string;code?:string;message?:string};
export type OffsetSideVerdictV2="same"|"opposite"|"zero"|"unknown";
export type OffsetPairGhostV2=Readonly<{lease:ExactPreviewOutputsLeaseV2;projection:KernelReadProjectionV2;
  side?(pick:readonly [number,number]):Promise<OffsetSideVerdictV2>;
  mark(ids:readonly string[]):boolean;commit():Promise<PairOutcome>;cancel():Promise<PairOutcome>}>;
/** Installed together with an actual two-output renderer. Missing port never exposes BothSides. */
export type OffsetPairPortV2={
  capture(l:ExactAuthoringLeaseV2):()=>boolean;
  peek(l:ExactAuthoringLeaseV2,cmd:OffsetEdit,current:()=>boolean):Promise<OffsetPairGhostV2|undefined>;
  show(g:OffsetPairGhostV2,drawn:(ids:readonly string[],projection:KernelReadProjectionV2)=>void):void;
  clear():void;
};
type Ports={
  pairPreview?:OffsetPairPortV2;
  splitPreview?:SplitPreviewPortV2;
  pickedPreview?:SplitPreviewPortV2;
  setPicking?(active:boolean):void;
  resolveCurve?(id:string):KernelCurveRenderCacheV2|undefined;
  current():ExactAuthoringLeaseV2|undefined;selected():EditHit[];clear():void;
  session():InteractiveSessionState|null;setSession(s:InteractiveSessionState|null):void;
  execute(l:ExactAuthoringLeaseV2,cmd:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string;message?:string}>;
  peek(l:ExactAuthoringLeaseV2,cmd:OffsetEdit):Promise<import("./exactCornerToolV2").ExactCornerPreviewV2|undefined>;
  observeOffsetFrame?:true;
  paint:SplitPreviewPortV2["paint"];
  paintCap?:SplitPreviewPortV2["paint"];
  mint():string;report(level:"info"|"error"|"result",msg:string):void;
};
type Draft={name:Name;frame:KernelDisplayPlacementV2;units:MeasurementUnit;lease:ExactAuthoringLeaseV2;
  first:EditHit[];second:EditHit[];points:XYZ[];clicks:{hit:EditHit;world:XYZ;extra:XYZ[]}[];step:"first"|"second"|"distance"|"side"|"points";
  trimHistory:string[];
  selectionEdit?:M2Command;
  prefix:string;authorized?:()=>boolean;mode?:InteractiveSessionState;distance?:number|null;both?:boolean;corner?:"sharp"|"round";cap?:OffsetCap;offsetCursor?:Pt;busy?:boolean};

function inlineOffsetOptions(input:string,units:MeasurementUnit):Pick<Draft,"both"|"distance"|"corner"|"cap">|string{
  const clause=/\s*_?(?:cap\s*=\s*(none|flat|round)|corner\s*=\s*(sharp|round)|(bothsides|throughpoint)(?:\s*=\s*(yes|no))?|(?:distance\s*=\s*)?([^\s=]+)(?:\s+(mm|cm|m|ft|in))?)(?=\s|$)/igy;
  let both:boolean|undefined,through:boolean|undefined,distance:number|undefined,corner:Draft["corner"],cap:Draft["cap"];
  while(clause.lastIndex<input.length){
    const part=clause.exec(input);
    if(!part)return "use Distance, ThroughPoint, BothSides, Corner, or Cap=None/Flat/Round.";
    if(part[1])cap=parseCap(part[1]);
    else if(part[2])corner=part[2].toLowerCase()==="round"?"round":"sharp";
    else if(part[3]){
      const enabled=part[4]?.toLowerCase()!=="no";
      if(part[3].toLowerCase()==="bothsides")both=enabled;else through=enabled;
    }else{
      const length=parseModelLength(part[5]+(part[6]??""),units);
      if(length===null||length<=0)return "invalid distance.";
      distance=length;
    }
  }
  if(through&&distance!==undefined)return "choose Distance or ThroughPoint, not both.";
  return {both,corner,cap,distance:through?null:distance};
}
const parseCap=(s:string):OffsetCap|undefined=>/^flat$/i.test(s)?"flat":/^round$/i.test(s)?"round":undefined;
const xyz=([x,y,z]:Pt)=>({x,y,z});
const uv=(p:XYZ,frame:KernelDisplayPlacementV2):[number,number]=>{
  const x=p.x-frame.origin.x,y=p.y-frame.origin.y,z=p.z-frame.origin.z;
  const dot=(a:XYZ)=>a.x*x+a.y*y+a.z*z;
  return [dot(frame.x_axis),dot(frame.y_axis)];
};
const prompt=(d:Draft)=>d.step==="first"?
  ({Join:"Select curves or surfaces to join; Enter confirms.",Explode:"Select curves or polysurfaces to explode; press Enter.",Split:"Select objects to split; press Enter before picking cutters.",Trim:"Select cutters; press Enter.",Extend:"Click one boundary, or window-select boundaries and press Enter.",Offset:"Select the curve to offset."})[d.name]:
  d.step==="second"?({Split:"Select cutting objects, or type Point; Enter splits and keeps all pieces.",Trim:"Click pieces to remove; U undoes the last pick, Enter applies the edit.",Extend:"Click near the end of the curve to extend to the boundary:",Join:"",Explode:"",Offset:""})[d.name]:
  d.step==="points"?"Pick or enter split coordinates; U removes the last point, Enter confirms.":d.step==="distance"?"Enter a positive offset distance or choose ThroughPoint.":d.cap?"Click to accept the capped offset preview.":"Click the offset side.";
const EPS=1e-9;
const tuple=(p:XYZ):Pt=>[p.x,p.y,p.z];
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul=(a:Pt,b:number):Pt=>[a[0]*b,a[1]*b,a[2]*b];
const dot=(a:Pt,b:Pt)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross=(a:Pt,b:Pt):Pt=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const unit=(p:Pt)=>mul(p,1/Math.max(EPS,Math.hypot(...p)));
function worldCurvePoints(cache:KernelCurveRenderCacheV2):Pt[]{
  const {origin,x_axis,y_axis,normal}=cache.placement;
  const o=tuple(origin),x=tuple(x_axis),y=tuple(y_axis),n=tuple(normal);
  return cache.positions.map(([u,v,w])=>add(o,add(mul(x,u),add(mul(y,v),mul(n,w)))));
}
function lineTrimNeedsWorld(cache:KernelCurveRenderCacheV2,frame:KernelDisplayPlacementV2):boolean{
  const cardinal=(axis:XYZ)=>[axis.x,axis.y,axis.z].filter(value=>value!==0).length===1&&
    Math.max(Math.abs(axis.x),Math.abs(axis.y),Math.abs(axis.z))===1;
  if(!cardinal(frame.x_axis)||!cardinal(frame.y_axis))return true;
  const normal=tuple(frame.normal),origin=tuple(frame.origin);
  return worldCurvePoints(cache).some(point=>dot(sub(point,origin),normal)!==0);
}
function buildOffsetGuide(s:Draft,cache:KernelCurveRenderCacheV2|undefined,pointer:Pt):InteractivePreview|null{
  if(!cache||cache.positions.length<2)return null;
  const points=worldCurvePoints(cache);
  const closed=Math.hypot(...sub(points[0],points[points.length-1]))<=EPS;
  const sourceCurve={kind:"Polyline" as const,points:points.map(xyz),closed};
  if(!pointer.every(Number.isFinite)){
    return {curves:[sourceCurve],meshes:[],markers:[],guideLines:[]};
  }
  const normal=tuple(s.frame.normal);
  let closest:{signed:number;point:Pt;distSq:number}|undefined;
  for(let i=1;i<points.length;i++){
    const a=points[i-1],edge=sub(points[i],a),len=dot(edge,edge);
    if(len<=EPS*EPS)continue;
    const slope=dot(sub(pointer,a),edge)/len;
    const foot=add(a,mul(edge,Math.min(1,Math.max(0,slope))));
    const delta=sub(pointer,foot),distSq=dot(delta,delta);
    const sideNormal=unit(cross(normal,edge));
    const signed=dot(delta,sideNormal);
    if(!closest||distSq<closest.distSq)closest={signed,point:foot,distSq};
  }
  if(!closest||Math.abs(closest.signed)<=EPS){
    return {curves:[sourceCurve],meshes:[],markers:[],guideLines:[]};
  }
  return {
    curves:[sourceCurve],
    meshes:[],
    markers:[],
    // This is a cursor annotation, not a second guessed offset. Only the
    // Rust peek paints the result curve (including its actual corner shape).
    guideLines:[{from:closest.point,to:pointer,dashed:true}],
    dimensionLabel:formatMeasurement(s.distance??Math.abs(closest.signed),1,s.units),
    dimensionAnchor:pointer,
  };
}
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>a?.documentId===b.documentId&&a.revision===b.revision;
const fits=(d:Draft,h:EditHit)=>d.step==="first"?(d.name==="Split"?h.kind!=="point":d.name==="Join"||d.name==="Explode"?h.kind!=="point":h.kind==="curve"):
  d.name==="Split"||h.kind==="curve";
const finite=(p:XYZ)=>[p.x,p.y,p.z].every(Number.isFinite);
// Explode has no pairwise geometric solver: the native transaction charges
// every retired source and resulting segment/face against its 32,768-record
// history capacity. Input roots alone cannot exceed that budget.
const EXPLODE_SOURCE_LIMIT=32768;
const stageCap=(s:Draft)=>s.name==="Explode"?EXPLODE_SOURCE_LIMIT:
  s.name==="Offset"?1:s.name==="Split"&&s.step==="second"?64-s.points.length:64;

export function createOrderedExactEditV2(p:Ports){
  let d:Draft|undefined;
  const selectionPreview=createSplitResultPreviewV2(p.splitPreview),pickedPreview=createSplitResultPreviewV2(p.pickedPreview);
  let pickedHover:{hit:EditHit;world:XYZ}|undefined;
  const samePoint=(a:XYZ,b:XYZ)=>a.x===b.x&&a.y===b.y&&a.z===b.z;
  let ticket=0,held:OffsetPairGhostV2|undefined,flight=Promise.resolve();
  type PairClick={pick:[number,number];current():boolean};
  type Review=PairClick&{authority():boolean;click?:PairClick;drawn?:{ghost:OffsetPairGhostV2;ids:readonly string[]}};
  let offsetHandoff:{draft:Draft;point:Pt;confirm:boolean;authority():boolean;done:Promise<void>;release():void}|undefined;
  let review:Review|undefined, single:OffsetEdit|undefined, sideTicket=0;
  type CapReview={cmd:OffsetEdit;ready:boolean;accept:boolean;frame?:ReturnType<typeof paintPreviewFrameV2>};
  let capReview:CapReview|undefined;
  const pairPort=()=>typeof p.pairPreview?.capture==="function"?p.pairPreview:undefined;
  function schedule<T>(run:()=>Promise<T>){
    const next=flight.then(run);flight=next.then(()=>{},()=>{});return next;
  }
  const queue=(run:()=>Promise<void>)=>{void schedule(run).catch(()=>p.report("error","Offset: could not verify the native preview state."));};
  const singlePreview=createSplitResultPreviewV2({observeFrame:p.observeOffsetFrame,paint:p.paint,peek:(lease,cmd)=>schedule(async()=>{
    if(cmd!==single)return;
    const preview=await p.peek(lease,cmd as OffsetEdit);
    if(preview)return {lease:preview.lease,bodies:[],curves:[preview.cache],points:[]};
  })});
  const live=(s:Draft)=>d===s&&s.authorized?.()!==false&&same(p.current(),s.lease)&&[...s.first,...s.second,...s.clicks.map(c=>c.hit)].every(h=>h.owns());
  const say=(s:Draft)=>p.report("info",s.name+": "+prompt(s));
  function invalidate(){
    ticket++;
    offsetHandoff?.release();offsetHandoff=undefined;review=undefined;single=undefined;sideTicket++;
    if(capReview){capReview.frame?.retire();capReview=undefined;p.paintCap?.(undefined);}
    if(held){
      const old=held;held=undefined;
      queue(async()=>{const r=await old.cancel();if(r.kind!=="unchanged")p.report("error","Offset: preview cancellation not confirmed.");});
    }
    p.pairPreview?.clear();
  }
  function clearHover(){selectionPreview.clear();pickedPreview.clear();singlePreview.clear();pickedHover=undefined;invalidate();}
  function block(s:Draft):string|undefined{
    if(!s.both||s.cap)return;
    const source=s.first[0]?.offsetSource?.()??"unknown";
    if(source==="unknown")return "Cannot verify the selected curve's document binding. No geometry changed.";
    if(source==="unsupported")return "This source does not support a native BothSides offset. No geometry changed.";
    if(!pairPort())return "BothSides preview is unavailable. No geometry changed.";
    if(s.distance===null)return "BothSides with ThroughPoint is not supported. No geometry changed.";
    if(s.distance===undefined)return "Enter a positive fixed distance for BothSides.";
  }
  function cancel(announce=true){
    if(!d)return false;
    const s=d;d=undefined;p.setPicking?.(false);clearHover();
    if(s.mode&&s.mode===p.session())p.setSession(null);
    if(announce)p.report("info",s.name+": cancelled.");
    return true;
  }
  function offset(s:Draft,world:XYZ):OffsetEdit{return {type:"curve_edit",edits:[{operation:"offset_picked",
    curve:s.first[0].id,chart:s.frame,distance:s.distance??null,...(s.both&&!s.cap?{both_sides:true as const}:{}),
    ...(s.corner==="round"?{corner:"round" as const}:{}),...(s.cap?{cap:s.cap}:{}),pick:uv(world,s.frame),output_prefix:s.prefix}]};}
  function confirmPair(s:Draft,stage:Review){
    const ack=stage.drawn,click=stage.click;
    if(!ack||!click||held!==ack.ghost)return;
    const serial=++sideTicket;
    const current=()=>{
      if(serial!==sideTicket||held!==ack.ghost||review!==stage)return false;
      if(stage.current()&&click.current())return true;
      cancel(false);p.report("error","Offset: confirmation expired. No edit sent.");return false;
    };
    queue(async()=>{
      if(!current())return;
      const side=await ack.ghost.side?.(click.pick).catch(()=>"unknown");
      if(!current())return;
      // A fixed BothSides pair has the same source-relative outputs on either
      // side. Still ask Rust to disambiguate this click from a zero/invalid pick.
      if(side!=="same"&&side!=="opposite"){
        invalidate();p.report("info",side==="zero"?"Offset: pick lies on the source. No geometry changed.":
          "Offset: native side could not be certified. No geometry changed.");return;
      }
      if(!ack.ghost.mark(ack.ids))return;
      s.busy=true;held=undefined;
      try{
        const r=await ack.ghost.commit();if(r.kind!=="published")await ack.ghost.cancel();
        if(d===s){cancel(false);p.report(r.kind==="published"?"result":"error",r.kind==="published"
          ?"Offset: two exact curves created. One Undo removes both.":"Offset: "+(r.message??r.code??r.kind)+". Edit not confirmed.");}
      }catch{await ack.ghost.cancel();if(d===s){cancel(false);p.report("error","Offset: paired commit not confirmed.");}}
    });
  }
  function acceptCap(s:Draft,stage:CapReview){
    stage.accept=true;
    if(!stage.ready)return;
    if(stage.frame?.status==="unavailable"&&p.paintCap){
      const ghost=stage.frame.ghost;
      stage.frame.retire();
      stage.frame=paintPreviewFrameV2(p.paintCap,ghost);
    }
    return commit(s,stage.cmd);
  }
  function hoverCap(s:Draft,cmd:OffsetEdit,accept:boolean){
    const prior=capReview,edit=cmd.edits[0];
    const last=prior?.cmd.edits[0].pick;
    // A fixed-width outline is independent of which side the pointer selects.
    // ThroughPoint, in contrast, must render the exact last measured width.
    if(prior&&(edit.distance!==null||(last?.[0]===edit.pick[0]&&last?.[1]===edit.pick[1]))){
      if(accept)void acceptCap(s,prior);
      return;
    }
    invalidate();
    const stage:CapReview={cmd,ready:false,accept};
    capReview=stage;
    const current=()=>capReview===stage&&live(s)&&s.mode===p.session()&&!s.busy;
    queue(async()=>{
      if(!current())return;
      const receipt=await p.peek(s.lease,cmd).catch(()=>undefined);
      if(!current())return;
      const native=receipt&&same(receipt.lease,s.lease)&&receipt.cache.entityId===s.prefix+":1"?receipt:undefined;
      const ghost=native?{lease:native.lease,bodies:[],curves:[native.cache],points:[]}:undefined;
      if(p.paintCap&&p.observeOffsetFrame)stage.frame=paintPreviewFrameV2(p.paintCap,ghost);
      else p.paintCap?.(ghost);
      stage.ready=true;
      if(stage.accept)void acceptCap(s,stage);
    });
  }
  function hover(s:Draft,point:Pt,confirm=false,captured?:()=>boolean){
    if(s.busy)return;
    if(!live(s)||s.mode!==p.session()||!point.every(Number.isFinite)){
      s.offsetCursor=undefined;clearHover();return;
    }
    if(s.name==="Offset")s.offsetCursor=[...point];
    if(offsetHandoff?.draft===s){
      if(confirm||!offsetHandoff.confirm){offsetHandoff.point=[...point];offsetHandoff.confirm=confirm;}
      return;
    }
    if(s.step!=="side"){clearHover();return;}
    const blocked=block(s);
    if(blocked){invalidate();if(confirm)p.report("error","Offset: "+blocked);return;}
    const cmd=offset(s,xyz(point)),pick=cmd.edits[0].pick,port=pairPort();
    if(s.cap){hoverCap(s,cmd,confirm);return;}
    const last=single?.edits[0].pick;
    if(!s.both&&single&&last?.[0]===pick[0]&&last?.[1]===pick[1]){
      if(confirm)void commit(s,single);
      return;
    }
    // Capture the input event's selection/plane/document incarnation before any queued work.
    const input=s.both?(captured??port?.capture(s.lease)):undefined;
    if(s.both&&(!input||!input()||(review&&!review.current()))){
      cancel(false);p.report("error","Offset: preview authority changed. No edit sent.");return;
    }
    const prior=review;
    const samePick=prior?.pick[0]===pick[0]&&prior.pick[1]===pick[1];
    const click=confirm&&input?{pick,current:input}:undefined;
    if(s.both&&prior&&(samePick||prior.drawn||(!click&&prior.click))){
      if(click){prior.click=click;confirmPair(s,prior);}
      return;
    }
    invalidate();
    const serial=ticket,valid=()=>ticket===serial&&live(s)&&s.mode===p.session()&&!block(s)&&(!s.both||input?.()===true);
    if(!s.both){
      single=cmd;singlePreview.show(s.lease,cmd,[],valid,true);
      if(confirm)void commit(s,cmd);
      return;
    }
    const stage:Review={pick,current:valid,authority:()=>input?.()===true,click};
    review=stage;
    queue(async()=>{
      if(!valid())return;
      if(!port)return;
      let g:OffsetPairGhostV2|undefined;
      try{g=await port.peek(s.lease,cmd,valid);}catch{/* reject, never submit a single offset */}
      if(!valid()){if(g)await g.cancel();return;}
      const ids=[s.prefix+":1",s.prefix+":2"];
      const exact=(actual:readonly string[])=>actual.length===2&&ids.every(id=>actual.includes(id));
      const curves=g?.projection.curveCaches??[];
      const expectsBound=s.first[0].offsetSource?.()==="bound";
      if(g&&expectsBound!==!!g.lease.boundOffset){await g.cancel();if(review===stage)review=undefined;
        p.report("error","Offset: native document binding for both output curves could not be verified. No geometry changed.");return;}
      if(!g||!same(g.lease,s.lease)||!same(g.projection,s.lease)||!exact(g.lease.outputs.map(v=>v.id))||
          !exact(curves.map(v=>v.entityId))){
        if(review===stage)review=undefined;if(g)await g.cancel();
        if(stage.click)p.report("error","Offset: both native preview curves are required. No geometry changed.");
        return;
      }
      const draft=held=g;
      try{port.show(draft,(painted,projection)=>{
        if(held!==draft||s.busy)return;
        if(!valid()){cancel(false);p.report("error","Offset: source, workplane or document changed. No edit sent.");return;}
        if(review===stage&&projection===draft.projection&&exact(painted)){
          const firstDraw=!stage.drawn;
          if(firstDraw&&draft.lease.boundOffset&&!stage.click){
            const {base,objects}=draft.lease.boundOffset;
            p.report("info",`Offset: two native curves on layer “${base.layer}”; material: ${base.material} (${base.source.material_source}). Objects: ${objects.join(", ")}. Click to confirm.`);
          }
          stage.drawn={ghost:draft,ids:Object.freeze([...painted])};
          if(firstDraw)confirmPair(s,stage);
        }
      });}catch{invalidate();p.report("error","Offset: could not draw the two native curves. No edit sent.");}
    });
  }
  const splitCommand=(s:Draft)=>({type:"replace_exact",edit:{operation:"split_batch",targets:s.first.map(h=>h.id),cutters:s.second.map(h=>h.id),points:s.points.map(q=>({...q})),chart:s.frame,output_prefix:s.prefix}});
  function previewSelection(s:Draft){
    if(s.name==="Split"){
      if(s.step==="first")return;
      if(!s.second.length&&!s.points.length){selectionPreview.clear();return;}
      selectionPreview.show(s.lease,splitCommand(s),s.first.map(h=>h.kind==="body"?"body":"curve"),()=>live(s)&&!s.busy);
      return;
    }
    if(s.name!=="Join"&&s.name!=="Explode")return;
    const sources=s.first.map(h=>h.id);
    s.selectionEdit=s.name==="Explode"&&sources.length?{type:"replace_exact",edit:{
      operation:s.first.some(h=>h.kind==="body")?"explode_objects":"explode_curves",sources,output_prefix:s.prefix}}:s.name==="Join"&&sources.length>=2?{type:"replace_exact",edit:{
      operation:"join",sources,chart:s.frame,result:s.prefix,closed:false}}:undefined;
    if(!s.selectionEdit){selectionPreview.clear();return;}
    selectionPreview.show(s.lease,s.selectionEdit,s.first.map(h=>h.kind==="body"?"body":"curve"),()=>live(s)&&!s.busy);
  }
  function pickedCommand(s:Draft,hover?:{hit:EditHit;world:XYZ}) {
    const trim=s.name==="Trim", picks=s.clicks.map(p=>({...p,extra:[...p.extra]}));
    if(hover){
      const row=picks.find(p=>p.hit.id===hover.hit.id);
      if(!row)picks.push({...hover,extra:[]});
      else if(![row.world,...row.extra].some(p=>samePoint(p,hover.world)))row.extra.push(hover.world);
    }
    return {type:"curve_edit",edits:picks.map(({hit,world,extra},i)=>{
      const source=p.resolveCurve?.(hit.id),kind=source?.representation;
      const worldTrim=trim&&(kind==="conic_polyline"||kind==="nurbs_polyline"||
        (source?.representation==="line"&&lineTrimNeedsWorld(source,s.frame)));
      return {
        operation:trim?"trim_picked":"extend_picked",curve:hit.id,cutters:s.first.map(h=>h.id),chart:s.frame,pick:uv(world,s.frame),
        ...(trim?{output_prefix:s.prefix+":"+i,...(extra.length?{additional_picks:extra.map(p=>uv(p,s.frame))}:{}),
          ...(worldTrim?{world_picks:[world,...extra]}:{})}:
          kind==="line"||kind==="conic_polyline"?{world_pick:world}:{}),
      };
    })};
  }
  function previewPicked(s:Draft,hover?:{hit:EditHit;world:XYZ}){
    const command=pickedCommand(s,hover);
    if(!command.edits.length){pickedPreview.clear();return;}
    pickedPreview.show(s.lease,command,[],()=>live(s)&&(!s.busy||s.name==="Extend")&&(!hover||hover.hit.owns()),s.name==="Trim");
  }
  const hoverPicking=()=>!!d&&(d.name==="Trim"||d.name==="Extend")&&d.step==="second"&&!d.busy;
  function invalidatePicked(){
    if(d&&hoverPicking()&&!live(d))cancel(false);
  }
  function hoverPicked(hit?:EditHit,world?:XYZ){
    const s=d;if(!s||!hoverPicking())return;
    if(!live(s)){cancel(false);return;}
    const hover=hit?.kind==="curve"&&hit.owns()&&world&&finite(world)&&!s.first.some(h=>h.id===hit.id)?{hit,world}:undefined;
    if(pickedHover?.hit.id===hover?.hit.id&&(!pickedHover||!hover||samePoint(pickedHover.world,hover.world)))return;
    pickedHover=hover;previewPicked(s,hover);
  }
  async function commit(s:Draft,cmd:M2Command){
    if(s.busy)return;
    s.busy=true;
    let presentation:typeof selectionPreview|undefined;
    if(s.name==="Extend"){
      presentation=pickedPreview;
      const click=s.clicks[0],hover=pickedHover;
      // Down/up may resolve a different point than the rendered hover. Stage
      // the exact click before writing, with no second confirmation gesture.
      if(!hover||hover.hit.id!==click.hit.id||!samePoint(hover.world,click.world)||!hover.hit.owns())
        pickedPreview.show(s.lease,cmd,[],()=>live(s),true);
    }else if(s.name==="Offset"&&!s.both&&!s.cap){
      presentation=singlePreview;
      singlePreview.confirm(s.lease,cmd,[],()=>live(s)&&s.mode===p.session());
    }else if(s.name==="Trim"){
      presentation=pickedPreview;
      pickedPreview.confirm(s.lease,cmd,[],()=>live(s));
    }else if(s.name!=="Offset"){
      presentation=selectionPreview;
      selectionPreview.confirm(s.lease,cmd,s.first.map(h=>h.kind==="body"?"body":"curve"),()=>live(s));
    }
    await flight;await selectionPreview.settled();await pickedPreview.settled();await singlePreview.settled();
    const frame=capReview?.cmd===cmd?capReview.frame:presentation?.frame();
    if(frame){
      // Verified curve results can leave the view. Give them a real viewport
      // opportunity without requiring a pan; visible results still draw first.
      const curveInputs=s.first.every(h=>h.kind==="curve");
      const curveSplit=s.name==="Split"&&curveInputs&&s.points.length===0&&s.second.every(h=>h.kind==="curve");
      const canFinishOffscreen=s.name==="Explode"||s.name==="Join"&&curveInputs||
        s.name==="Trim"||curveSplit||s.name==="Offset"&&(!!s.cap||!s.both);
      const ready=canFinishOffscreen
        ? await frame.done.then(()=>frame.status!=="retired")
        : await waitForPreviewDrawV2(frame,()=>{
          if(live(s))p.report("info",s.name+": bring the preview into view or press Esc.");
        });
      if(!ready)return;
    }
    if(!live(s)){if(d===s){cancel(false);p.report("error",s.name+": input expired. No edit sent.");}return;}
    try{
      const r=await p.execute(s.lease,cmd);
      if(d!==s)return;
      if(s.name==="Trim"&&r.kind==="rejected"){
        s.busy=false;pickedPreview.clear();pickedHover=undefined;
        p.report("error","Trim: "+(r.message??r.code)+". Type Undo to remove the last pick, or Esc to cancel.");
        return;
      }
      if(s.step==="points"&&r.kind==="rejected"&&live(s)){
        s.busy=false;selectionPreview.clear();
        p.report("error","Split: "+(r.message??"Could not split at the supplied points")+". Type U to remove the last point.");
        return;
      }
      cancel(false);
      if(s.name==="Explode"&&r.kind==="unchanged")p.report("info","Explode: no selected object has separate segments or faces.");
      else p.report(r.kind==="published"?"result":"error",r.kind==="published"?s.name+": exact edit committed. One Undo restores the sources.":
        s.name+": "+(r.message??r.code??r.kind)+". Edit not confirmed.");
    }catch{if(d===s){cancel(false);p.report("error",s.name+": edit not confirmed.");}}
  }
  function addSplitPoint(s:Draft,point:Pt){
    if(s.points.length+s.second.length>=64){p.report("error","Split: at most 64 cutters and points combined.");return;}
    s.points.push(xyz(point));previewSelection(s);say(s);
  }
  function capture(s:Draft){
    const fn=(point:Pt)=>{
      if(!live(s)||s.mode!==p.session()||s.busy||!point.every(Number.isFinite))return;
      if(s.step==="points")addSplitPoint(s,point);
      else if(s.step==="side")hover(s,point,true);
      else say(s);
    };
    s.mode={commandName:s.name,stepIndex:2,prompt:prompt(s),options:s.name==="Offset"?{Distance:s.distance==null?"":formatMeasurement(s.distance,1,s.units),ThroughPoint:s.distance===null?"Yes":"No",Corner:s.corner==="round"?"Round":"Sharp",Cap:s.cap==="flat"?"Flat":s.cap==="round"?"Round":"None",...(pairPort()?{BothSides:s.both?"Yes":"No"}:{})}:{},
      pickedPoints:[],selectedTargetIds:s.first.map(v=>v.id),pickConstraint:{kind:"cplane"},canFinishWithEnter:s.step==="points"||s.step==="side"&&!!s.cap,
      exactDocumentCancel:()=>{if(d===s)cancel(false);},
      exactCurveConstruction:{point:fn,preview:point=>s.name==="Offset"&&(!s.both||s.cap)&&s.first[0]?buildOffsetGuide(s,p.resolveCurve?.(s.first[0].id),point):null,text:raw=>{if(raw.trim())text(raw);else void finish();},
        hover:point=>{if(s.mode===p.session())hover(s,point);},
        hoverInvalid(){
          if(s.name!=="Offset"||d!==s||s.mode!==p.session()||!s.offsetCursor)return;
          s.offsetCursor=undefined;
          if(!s.busy&&!review?.click&&!capReview?.accept&&!offsetHandoff?.confirm)clearHover();
        },finish:()=>{void finish();}}};
    p.setSession(s.mode);say(s);
  }
  function refreshOffsetOptions(s:Draft){
    // An option edit may replace the draft, not its source/plane authority.
    if(review&&!review.authority()){
      cancel(false);p.report("error","Offset: preview authority changed. No edit sent.");return;
    }
    const prior=offsetHandoff?.draft===s?offsetHandoff:undefined;
    const handoff=s.both&&!s.cap&&(prior||single||capReview);
    const authority=handoff?(prior?.authority??pairPort()?.capture(s.lease)):undefined;
    // The command line's last world coordinate is not a live viewport ray.
    const point=s.offsetCursor;
    clearHover();
    if(s.step==="first")return;
    capture(s);
    const reason=block(s);
    if(reason){p.report("error","Offset: "+reason);return;}
    if(!point||s.step!=="side")return;
    if(handoff&&authority&&!authority()){
      // The host's React layout must retire our single/cap ghost before the
      // pair can own a frame. Keep the input event's grant through that handoff.
      let release!:()=>void;
      const done=new Promise<void>(resolve=>{release=resolve;});
      const next={draft:s,point:[...point] as Pt,confirm:false,authority,done,release};
      offsetHandoff=next;
      const replay=()=>{
        if(offsetHandoff!==next)return;
        offsetHandoff=undefined;
        try{hover(s,next.point,next.confirm,next.authority);}
        finally{void flight.then(next.release);}
      };
      if(typeof requestAnimationFrame==="function")requestAnimationFrame(replay);
      else queueMicrotask(replay);
      return;
    }
    hover(s,point,false,authority);
  }
  function text(raw:string){
    const s=d;if(!s)return false;
    const arg=raw.trim().replace(/^_/,"");
    if(s.name==="Trim"&&s.step==="second"&&/^(?:u|undo)$/i.test(arg)){
      if(s.busy)return true;
      if(!live(s)){cancel(false);return true;}
      const last=s.trimHistory.pop();
      if(last===undefined){p.report("info","Trim: no pick to undo.");return true;}
      const i=s.clicks.findIndex(c=>c.hit.id===last),row=s.clicks[i];
      if(row.extra.length)row.extra.pop();else s.clicks.splice(i,1);
      pickedHover=undefined;previewPicked(s);say(s);return true;
    }
    if(s.busy||!live(s))return false;
    if(s.name==="Split"&&s.step==="second"&&/^point$/i.test(arg)){s.step="points";capture(s);return true;}
    if(s.step==="points"&&arg){
      if(/^(?:u|undo)$/i.test(arg)){
        if(s.points.pop()){previewSelection(s);say(s);}
        else p.report("info","Split: no point to undo.");
        return true;
      }
      if(!/^(?:[rw]\s*)?[+\d.-]/i.test(arg))return false;
      const {origin,x_axis,y_axis}=s.frame;
      const plane={name:"Split",origin:tuple(origin),xAxis:tuple(x_axis),yAxis:tuple(y_axis)};
      const prior=s.points[s.points.length-1];
      const point=typedExactInputPointV2(arg,{id:s.prefix,units:s.units,plane},prior&&tuple(prior));
      if(point?.every(Number.isFinite))addSplitPoint(s,point);
      else p.report("info","Split: pick a point or enter CPlane x,y,z or world wX,Y,Z.");
      return true;
    }
    if(s.name==="Offset"&&/^Cap\b/i.test(arg)){
      const m=/^Cap(?:\s*=\s*(None|Flat|Round))?$/i.exec(arg);
      if(!m){p.report("info","Offset: use Cap=None, Flat, or Round.");return true;}
      const cap=m[1]?parseCap(m[1]):s.cap==="round"?undefined:s.cap==="flat"?"round":"flat";
      if(cap===s.cap)return true;
      s.cap=cap;refreshOffsetOptions(s);
      return true;
    }
    if(s.name==="Offset"&&/^Corner\b/i.test(arg)){
      const m=/^Corner(?:\s*=\s*(Sharp|Round))?$/i.exec(arg);
      if(!m){p.report("error","Offset: use Corner=Sharp or Round. Current settings kept.");return true;}
      const corner=m[1]?m[1].toLowerCase()==="round"?"round":"sharp":s.corner==="round"?"sharp":"round";
      if(corner===(s.corner??"sharp"))return true;
      s.corner=corner;refreshOffsetOptions(s);
      return true;
    }
    if(s.name==="Offset"&&/^BothSides\b/i.test(arg)){
      const m=/^BothSides(?:\s*=\s*(Yes|No))?$/i.exec(arg);
      if(!m){p.report("error","Offset: use BothSides=Yes or No. Current settings kept.");return true;}
      const both=m[1]?/^yes$/i.test(m[1]):!s.both;
      if(both===(s.both??false))return true;
      s.both=both;refreshOffsetOptions(s);
      if(s.step==="first"&&both&&!s.cap&&!pairPort())p.report("error","Offset: BothSides preview is unavailable. No geometry changed.");
      return true;
    }
    if(s.name!=="Offset"||!["first","distance","side"].includes(s.step))return false;
    if(/^throughpoint\s*=\s*no$/i.test(arg)){
      s.distance=undefined;if(s.step!=="first")s.step="distance";
      refreshOffsetOptions(s);return true;
    }
    if(/^throughpoint(?:\s*=\s*yes)?$/i.test(arg))s.distance=null;
    else{
      if(!/^(?:distance\s*=|[\d+.-])/i.test(arg))return false;
      const n=parseModelLength(arg.replace(/^distance\s*=\s*/i,""),s.units);
      if(n===null||!Number.isFinite(n)||n<=0){p.report("error","Offset: enter a positive length.");return true;}
      s.distance=n;
    }
    if(s.step==="first"){
      p.report("info","Offset: "+(s.distance===null?"ThroughPoint":"Distance="+s.distance)+" set. Select one exact curve.");
      return true;
    }
    s.step="side";refreshOffsetOptions(s);return true;
  }
  function advance(s:Draft){
    if(!s.first.length){say(s);return;}
    if(s.name==="Offset"){
      if(s.first.length!==1){p.report("info","Offset: select one exact curve.");return;}
      s.step=s.distance===undefined?"distance":"side";capture(s);const reason=block(s);if(reason)p.report("error","Offset: "+reason);
    }else if(s.name==="Explode"||s.name==="Join"){
      if(s.selectionEdit)return commit(s,s.selectionEdit);
      say(s);
    }else{s.step="second";p.clear();say(s);}
  }
  async function finish(){
    const s=d;if(!s)return false;
    if(s.busy)return true;
    if(!live(s)){cancel(false);p.report("error",s.name+": input expired. No edit sent.");return true;}
    if(s.step==="first"){await advance(s);return true;}
    if(s.name==="Offset"&&s.cap&&capReview){
      await acceptCap(s,capReview);
    }else if(s.name==="Split"&&(s.second.length||s.points.length)){
      await commit(s,splitCommand(s));
    }else if((s.name==="Trim"||s.name==="Extend")&&s.clicks.length){
      await commit(s,pickedCommand(s));
    }else say(s);
    return true;
  }
  function pick(h:EditHit,world?:XYZ,mode:"add"|"remove"|"toggle"="add",refresh=true){
    const s=d;if(!s)return false;
    if(s.busy||!live(s)||!h.owns()||!fits(s,h))return true;
    if(s.step!=="first"&&s.step!=="second")return true;
    if(s.step==="second"&&s.first.some(a=>a.id===h.id))return true;
    if(s.step==="second"&&s.name!=="Split"){
      if(!world||!finite(world)){p.report("info",s.name+": click the target curve near the intended side.");return true;}
      const n=s.clicks.reduce((count,c)=>count+1+c.extra.length,0);
      if(n>=256){p.report("error",s.name+": click limit reached.");return true;}
      const prior=s.clicks.find(c=>c.hit.id===h.id);
      if(prior){
        if([prior.world,...prior.extra].some(p=>p.x===world.x&&p.y===world.y&&p.z===world.z))return true;
        prior.extra.push(world);
      }else s.clicks.push({hit:h,world,extra:[]});
      if(s.name==="Extend"){void finish();return true;}
      s.trimHistory.push(h.id);pickedHover=undefined;previewPicked(s);
      return true;
    }
    const list=s.step==="first"?s.first:s.second,i=list.findIndex(v=>v.id===h.id);
    if(mode==="remove"||mode==="toggle"&&i>=0){if(i>=0)list.splice(i,1);}
    else if(i<0){if(list.length>=stageCap(s)){p.report("error",s.name+": select at most "+stageCap(s)+" objects in this step.");return true;}list.push(h);}
    if(refresh)previewSelection(s);
    if(s.name==="Offset"&&s.first.length)advance(s);
    // A batch selection collects boundaries rather than guessing its first edge is the whole set.
    if(refresh&&s.name==="Extend"&&s.step==="first"&&mode==="add"&&s.first.length===1)advance(s);
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,frame:KernelDisplayPlacementV2,authorized?:()=>boolean){
    if(!isOrderedExactEdit(name))return false;
    cancel(false);
    const lease=p.current();if(!lease||p.session()){p.report("info",name+": finish the current tool first.");return true;}
    const s:Draft={name,lease,units,frame,first:[],second:[],points:[],clicks:[],trimHistory:[],step:"first",prefix:p.mint(),authorized};
    const input=raw.trim();
    if(input){
      if(name!=="Offset"){p.report("error",name+": use standalone viewport picks.");return true;}
      const options=inlineOffsetOptions(input,units);
      if(typeof options==="string"){p.report("error","Offset: "+options);return true;}
      Object.assign(s,options);
    }
    d=s;p.setPicking?.(true);const selection=p.selected(),pre=name==="Explode"?selection.filter(h=>h.kind!=="point"):selection;
    if(pre.length>stageCap(s)){p.report("error",name+": preselection exceeds this step’s "+stageCap(s)+"-object limit. Select again.");return true;}
    if(pre.length&&pre.every(h=>h.owns()&&fits(s,h))){
      s.first=[...pre];
      if(name==="Join"||name==="Explode"){previewSelection(s);say(s);}
      else advance(s);
    }
    else say(s);
    return true;
  }
  function pickGroup(group:EditHit[],mode:"replace"|"add"|"remove"|"toggle"){
    const s=d;if(!s)return false;
    if(!live(s)||s.busy)return true;
    if(s.step!=="first"&&s.step!=="second")return true;
    if(s.step==="second"&&s.name!=="Split"){
      p.report("info",s.name+": click the curve at the intended side, not a group or marquee.");return true;
    }
    if(s.name==="Explode")group=group.filter(h=>h.kind!=="point");
    if(group.some(h=>!fits(s,h)||!h.owns())||(s.name==="Offset"&&group.length!==1)){
      p.report("info",s.name+": this selection includes an incompatible or unavailable object. No inputs added.");return true;
    }
    if(s.name==="Explode"){
      // Preserve entered order and all-or-nothing membership; avoid repeated
      // linear finds/splices for a large window selection.
      const next=new Map((mode==="replace"?[]:s.first).map(h=>[h.id,h]));
      for(const h of new Map(group.map(h=>[h.id,h])).values()){
        if(mode==="remove"||mode==="toggle"&&next.has(h.id))next.delete(h.id);
        else if(!next.has(h.id))next.set(h.id,h);
      }
      if(next.size>stageCap(s)){p.report("error","Explode: source selection exceeds native history capacity. No inputs changed.");return true;}
      s.first=[...next.values()];previewSelection(s);return true;
    }
    const current=s.step==="first"?s.first:s.second;
    const ids=new Set(mode==="replace"?[]:current.map(h=>h.id));
    const unique=Array.from(new Map(group.map(h=>[h.id,h])).values());
    for(const h of unique){
      if(mode==="remove"||mode==="toggle"&&ids.has(h.id))ids.delete(h.id);else ids.add(h.id);
    }
    if(ids.size>stageCap(s)){p.report("error",s.name+": selection exceeds this step’s "+stageCap(s)+"-object limit. No inputs changed.");return true;}
    if(mode==="replace"){
      if(s.step==="first")s.first=[];else s.second=[];
    }
    for(const h of unique)pick(h,undefined,mode==="replace"?"add":mode,false);
    previewSelection(s);
    return true;
  }
  return {start,finish,pick,pickGroup,text,hoverPicking,hoverPicked,invalidatePicked,active:()=>!!d,cancel,
    settled:()=>Promise.all([flight,selectionPreview.settled(),pickedPreview.settled(),singlePreview.settled(),offsetHandoff?.done]).then(()=>{})};
}
