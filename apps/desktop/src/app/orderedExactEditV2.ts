import {createSplitResultPreviewV2,type SplitPreviewPortV2} from "./splitResultPreviewV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2,ExactPreviewOutputsLeaseV2} from "./exactAuthoringV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
type Pt=[number,number,number];
type XYZ=KernelDisplayPlacementV2["origin"];
type Name="Join"|"Explode"|"Split"|"Trim"|"Offset"|"Extend";
export const isOrderedExactEdit=(name:string):name is Name=>["Join","Explode","Split","Trim","Offset","Extend"].includes(name);
export const isOffsetPairCurveV2=(cache:KernelCurveRenderCacheV2|undefined)=>
  cache?.representation==="line"||cache?.representation==="conic_polyline";
export type OffsetSourceV2="loose"|"bound"|"unsupported"|"unknown";
export type EditHit=Readonly<{id:string;kind:"body"|"curve"|"point";owns():boolean;offsetSource?():OffsetSourceV2}>;
export type OffsetEdit={type:"curve_edit";edits:[{operation:"offset_picked";curve:string;chart:KernelDisplayPlacementV2;distance:number|null;both_sides?:true;pick:[number,number];output_prefix:string}]};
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
  trimPreview?:SplitPreviewPortV2;
  setPicking?(active:boolean):void;
  resolveCurve?(id:string):KernelCurveRenderCacheV2|undefined;
  current():ExactAuthoringLeaseV2|undefined;selected():EditHit[];clear():void;
  session():InteractiveSessionState|null;setSession(s:InteractiveSessionState|null):void;
  execute(l:ExactAuthoringLeaseV2,cmd:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string;message?:string}>;
  peek(l:ExactAuthoringLeaseV2,cmd:OffsetEdit):Promise<import("./exactCornerToolV2").ExactCornerPreviewV2|undefined>;
  paint(p:import("./exactCornerToolV2").ExactCornerPreviewV2|undefined):void;
  mint():string;report(level:"info"|"error"|"result",msg:string):void;
};
type Draft={name:Name;frame:KernelDisplayPlacementV2;units:MeasurementUnit;lease:ExactAuthoringLeaseV2;
  first:EditHit[];second:EditHit[];points:XYZ[];clicks:{hit:EditHit;world:XYZ;extra:XYZ[]}[];step:"first"|"second"|"distance"|"side"|"points";
  trimHistory:string[];
  prefix:string;authorized?:()=>boolean;mode?:InteractiveSessionState;distance?:number|null;both?:boolean;busy?:boolean};

function inlineOffsetOptions(input:string,units:MeasurementUnit):Pick<Draft,"both"|"distance">|string{
  const clause=/\s*_?(?:(bothsides|throughpoint)(?:\s*=\s*(yes|no))?|(?:distance\s*=\s*)?([^\s=]+)(?:\s+(mm|cm|m|ft|in))?)(?=\s|$)/igy;
  let both:boolean|undefined,through:boolean|undefined,distance:number|undefined;
  while(clause.lastIndex<input.length){
    const part=clause.exec(input);
    if(!part)return "use Distance, ThroughPoint, or BothSides=Yes/No.";
    if(part[1]){
      const enabled=part[2]?.toLowerCase()!=="no";
      if(part[1].toLowerCase()==="bothsides")both=enabled;else through=enabled;
    }else{
      const length=parseModelLength(part[3]+(part[4]??""),units);
      if(length===null||length<=0)return "invalid distance.";
      distance=length;
    }
  }
  if(through&&distance!==undefined)return "choose Distance or ThroughPoint, not both.";
  return {both,distance:through?null:distance};
}
const xyz=([x,y,z]:Pt)=>({x,y,z});
const uv=(p:XYZ,frame:KernelDisplayPlacementV2):[number,number]=>{
  const x=p.x-frame.origin.x,y=p.y-frame.origin.y,z=p.z-frame.origin.z;
  const dot=(a:XYZ)=>a.x*x+a.y*y+a.z*z;
  return [dot(frame.x_axis),dot(frame.y_axis)];
};
const prompt=(d:Draft)=>d.step==="first"?
  ({Join:"Select curves or surfaces to join; Enter confirms.",Explode:"Select curves to explode into segments; press Enter.",Split:"Select objects to split; press Enter before picking cutters.",Trim:"Select cutters; press Enter.",Extend:"Click one boundary, or window-select boundaries and press Enter.",Offset:"Select the curve to offset."})[d.name]:
  d.step==="second"?({Split:"Select cutting objects, or type Point; Enter splits and keeps all pieces.",Trim:"Click pieces to remove; U undoes the last pick, Enter applies the edit.",Extend:"Click near the end of the curve to extend to the boundary:",Join:"",Explode:"",Offset:""})[d.name]:
  d.step==="points"?"Pick or enter split coordinates; U removes the last point, Enter confirms.":d.step==="distance"?"Enter a positive offset distance or choose ThroughPoint.":"Click the offset side.";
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
function buildOffsetPreview(s:Draft,cache:KernelCurveRenderCacheV2|undefined,pointer:Pt):InteractivePreview|null{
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
  const distance=s.distance!=null?Math.sign(closest.signed)*s.distance:closest.signed;
  const ghost=points.map((pt,i)=>{
    const before=points[i?i-1:closed?points.length-2:0];
    const after=points[i+1]??(closed?points[1]:pt);
    const tangent=sub(after,before);
    const dir=Math.hypot(...tangent)>EPS?unit(cross(normal,tangent)):[0,0,0] as Pt;
    return add(pt,mul(dir,distance));
  });
  const guideLines:InteractivePreview["guideLines"]=[
    ...ghost.slice(1).map((to,i)=>({from:ghost[i],to})),
    {from:closest.point,to:pointer,dashed:true},
  ];
  return {
    curves:[sourceCurve],
    meshes:[],
    markers:[],
    guideLines,
    dimensionLabel:formatMeasurement(Math.abs(distance),1,s.units),
    dimensionAnchor:pointer,
  };
}
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>a?.documentId===b.documentId&&a.revision===b.revision;
const fits=(d:Draft,h:EditHit)=>d.step==="first"?(d.name==="Split"?h.kind!=="point":d.name==="Join"?h.kind!=="point":h.kind==="curve"):
  d.name==="Split"||h.kind==="curve";
const finite=(p:XYZ)=>[p.x,p.y,p.z].every(Number.isFinite);
const stageCap=(s:Draft)=>s.name==="Offset"?1:s.name==="Split"&&s.step==="second"?64-s.points.length:64;

export function createOrderedExactEditV2(p:Ports){
  let d:Draft|undefined;
  const splitPreview=createSplitResultPreviewV2(p.splitPreview),trimPreview=createSplitResultPreviewV2(p.trimPreview);
  let trimHover:{hit:EditHit;world:XYZ}|undefined;
  const samePoint=(a:XYZ,b:XYZ)=>a.x===b.x&&a.y===b.y&&a.z===b.z;
  let ticket=0,held:OffsetPairGhostV2|undefined,flight=Promise.resolve();
  type PairClick={pick:[number,number];current():boolean};
  type Review=PairClick&{click?:PairClick;drawn?:{ghost:OffsetPairGhostV2;ids:readonly string[]}};
  let review:Review|undefined, sideTicket=0;
  const pairPort=()=>typeof p.pairPreview?.capture==="function"?p.pairPreview:undefined;
  const queue=(run:()=>Promise<void>)=>{flight=flight.then(run).catch(()=>p.report("error","Offset: could not verify the native preview state."));};
  const live=(s:Draft)=>d===s&&s.authorized?.()!==false&&same(p.current(),s.lease)&&[...s.first,...s.second,...s.clicks.map(c=>c.hit)].every(h=>h.owns());
  const say=(s:Draft)=>p.report("info",s.name+": "+prompt(s));
  function invalidate(){
    ticket++;
    review=undefined;sideTicket++;
    if(held){
      const old=held;held=undefined;
      queue(async()=>{const r=await old.cancel();if(r.kind!=="unchanged")p.report("error","Offset: preview cancellation not confirmed.");});
    }
    p.pairPreview?.clear();
  }
  function clearHover(){splitPreview.clear();trimPreview.clear();trimHover=undefined;invalidate();p.paint(undefined);}
  function block(s:Draft):string|undefined{
    if(!s.both)return;
    const source=s.first[0]?.offsetSource?.()??"unknown";
    if(source==="unknown")return "Cannot verify the selected curve's document binding. No geometry changed.";
    if(source!=="loose"&&source!=="bound")return "BothSides requires one native line, circle, or arc. No geometry changed.";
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
    curve:s.first[0].id,chart:s.frame,distance:s.distance??null,...(s.both?{both_sides:true as const}:{}),pick:uv(world,s.frame),output_prefix:s.prefix}]};}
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
  function hover(s:Draft,point:Pt,confirm=false){
    if(s.busy)return;
    if(!live(s)||s.mode!==p.session()||s.step!=="side"||!point.every(Number.isFinite)){clearHover();return;}
    const blocked=block(s);
    if(blocked){invalidate();if(confirm)p.report("error","Offset: "+blocked);return;}
    const cmd=offset(s,xyz(point)),pick=cmd.edits[0].pick,port=pairPort();
    // Capture the input event's selection/plane/document incarnation before any queued work.
    const input=s.both?port?.capture(s.lease):undefined;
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
    const stage:Review|undefined=s.both?{pick,current:valid,click}:undefined;
    review=stage;
    queue(async()=>{
      if(!valid())return;
      if(!cmd.edits[0].both_sides){
        let single;
        try{single=await p.peek(s.lease,cmd);}catch{/* no synthetic preview */}
        if(valid())p.paint(single);
        return;
      }
      if(!port||!stage)return;
      let g:OffsetPairGhostV2|undefined;
      try{g=await port.peek(s.lease,cmd,valid);}catch{/* reject, never submit a single offset */}
      if(!valid()){if(g)await g.cancel();return;}
      const ids=[s.prefix+":1",s.prefix+":2"];
      const exact=(actual:readonly string[])=>actual.length===2&&ids.every(id=>actual.includes(id));
      const curves=g?.projection.curveCaches??[];
      const expectsBound=s.first[0].offsetSource?.()==="bound";
      if(expectsBound!==!!g?.lease.boundOffset){if(g)await g.cancel();if(review===stage)review=undefined;
        p.report("error","Offset: native document binding for both output curves could not be verified. No geometry changed.");return;}
      if(!g||!same(g.lease,s.lease)||!same(g.projection,s.lease)||!exact(g.lease.outputs.map(v=>v.id))||
          !exact(curves.map(v=>v.entityId))||!curves.every(isOffsetPairCurveV2)){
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
  function previewSplit(s:Draft){
    if(s.name!=="Split"||s.step==="first")return;
    if(!s.second.length&&!s.points.length){splitPreview.clear();return;}
    if(s.first.some(h=>h.kind==="point"))return;
    splitPreview.show(s.lease,splitCommand(s),s.first.map(h=>h.kind==="body"?"body":"curve"),()=>live(s)&&!s.busy);
  }
  function pickedCommand(s:Draft,hover?:{hit:EditHit;world:XYZ}) {
    const trim=s.name==="Trim", picks=s.clicks.map(p=>({...p,extra:[...p.extra]}));
    if(hover){
      const row=picks.find(p=>p.hit.id===hover.hit.id);
      if(!row)picks.push({...hover,extra:[]});
      else if(![row.world,...row.extra].some(p=>samePoint(p,hover.world)))row.extra.push(hover.world);
    }
    return {type:"curve_edit",edits:picks.map(({hit,world,extra},i)=>{
      const kind=p.resolveCurve?.(hit.id)?.representation;
      return {
        operation:trim?"trim_picked":"extend_picked",curve:hit.id,cutters:s.first.map(h=>h.id),chart:s.frame,pick:uv(world,s.frame),
        ...(trim?{output_prefix:s.prefix+":"+i,...(extra.length?{additional_picks:extra.map(p=>uv(p,s.frame))}:{}),
          ...(kind==="conic_polyline"||kind==="nurbs_polyline"?{world_picks:[world,...extra]}:{})}:
          kind==="line"||kind==="conic_polyline"?{world_pick:world}:{}),
      };
    })};
  }
  function previewTrim(s:Draft,hover?:{hit:EditHit;world:XYZ}){
    const command=pickedCommand(s,hover);
    if(!command.edits.length){trimPreview.clear();return;}
    trimPreview.show(s.lease,command,[],()=>live(s)&&!s.busy&&(!hover||hover.hit.owns()),true);
  }
  const trimPicking=()=>d?.name==="Trim"&&d.step==="second"&&!d.busy;
  function invalidateTrim(){
    if(d&&trimPicking()&&!live(d))cancel(false);
  }
  function hoverTrim(hit?:EditHit,world?:XYZ){
    const s=d;if(!s||!trimPicking())return;
    if(!live(s)){cancel(false);return;}
    const hover=hit?.kind==="curve"&&hit.owns()&&world&&finite(world)&&!s.first.some(h=>h.id===hit.id)?{hit,world}:undefined;
    if(trimHover?.hit.id===hover?.hit.id&&(!trimHover||!hover||samePoint(trimHover.world,hover.world)))return;
    trimHover=hover;previewTrim(s,hover);
  }
  async function commit(s:Draft,cmd:Readonly<Record<string,unknown>>){
    if(s.busy)return;
    s.busy=true;clearHover();await flight;await splitPreview.settled();await trimPreview.settled();
    if(!live(s)){if(d===s){cancel(false);p.report("error",s.name+": input expired. No edit sent.");}return;}
    try{
      const r=await p.execute(s.lease,cmd);
      if(d!==s)return;
      if(s.name==="Trim"&&r.kind==="rejected"){
        s.busy=false;
        p.report("error","Trim: "+(r.message??r.code)+". Type Undo to remove the last pick, or Esc to cancel.");
        return;
      }
      if(s.step==="points"&&r.kind==="rejected"&&live(s)){
        s.busy=false;
        p.report("error","Split: "+(r.message??"Could not split at the supplied points")+". Type U to remove the last point.");
        return;
      }
      cancel(false);
      if(s.name==="Explode"&&r.kind==="unchanged")p.report("info","Explode: no selected curve has separate segments.");
      else p.report(r.kind==="published"?"result":"error",r.kind==="published"?s.name+": exact edit committed. One Undo restores the sources.":
        s.name+": "+(r.message??r.code??r.kind)+". Edit not confirmed.");
    }catch{if(d===s){cancel(false);p.report("error",s.name+": edit not confirmed.");}}
  }
  function addSplitPoint(s:Draft,point:Pt){
    if(s.points.length+s.second.length>=64){p.report("error","Split: at most 64 cutters and points combined.");return;}
    s.points.push(xyz(point));previewSplit(s);say(s);
  }
  function capture(s:Draft){
    const fn=(point:Pt)=>{
      if(!live(s)||s.mode!==p.session()||s.busy||!point.every(Number.isFinite))return;
      if(s.step==="points")addSplitPoint(s,point);
      else if(s.step==="side"){if(s.both)hover(s,point,true);else void commit(s,offset(s,xyz(point)));}
      else say(s);
    };
    s.mode={commandName:s.name,stepIndex:2,prompt:prompt(s),options:s.name==="Offset"?{Distance:s.distance==null?"":formatMeasurement(s.distance,1,s.units),ThroughPoint:s.distance===null?"Yes":"No",...(pairPort()?{BothSides:s.both?"Yes":"No"}:{})}:{},
      pickedPoints:[],selectedTargetIds:s.first.map(v=>v.id),pickConstraint:{kind:"cplane"},canFinishWithEnter:s.step==="points",
      exactCurveConstruction:{point:fn,preview:point=>s.name==="Offset"&&!s.both&&s.first[0]?buildOffsetPreview(s,p.resolveCurve?.(s.first[0].id),point):null,text:raw=>{if(raw.trim())text(raw);else void finish();},
        hover:point=>{if(s.mode===p.session())hover(s,point);},finish:()=>{void finish();}}};
    p.setSession(s.mode);say(s);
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
      trimHover=undefined;previewTrim(s);say(s);return true;
    }
    if(s.busy||!live(s))return false;
    if(s.name==="Split"&&s.step==="second"&&/^point$/i.test(arg)){s.step="points";capture(s);return true;}
    if(s.step==="points"&&arg){
      if(/^(?:u|undo)$/i.test(arg)){
        if(s.points.pop()){previewSplit(s);say(s);}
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
    if(s.name==="Offset"&&/^BothSides\b/i.test(arg)){
      const m=/^BothSides(?:\s*=\s*(Yes|No))?$/i.exec(arg);
      if(!m){p.report("error","Offset: use BothSides=Yes or No. Current settings kept.");return true;}
      clearHover();s.both=m[1]?/^yes$/i.test(m[1]):!s.both;
      if(s.step!=="first")capture(s);
      const reason=s.first.length?block(s):s.both&&!pairPort()?"BothSides preview is unavailable. No geometry changed.":undefined;
      if(reason)p.report("error","Offset: "+reason);
      return true;
    }
    if(s.name!=="Offset"||!["distance","side"].includes(s.step))return false;
    if(/^throughpoint\s*=\s*no$/i.test(arg)){s.distance=undefined;clearHover();s.step="distance";capture(s);return true;}
    if(/^throughpoint(?:\s*=\s*yes)?$/i.test(arg))s.distance=null;
    else{
      if(!/^(?:distance\s*=|[\d+.-])/i.test(arg))return false;
      const n=parseModelLength(arg.replace(/^distance\s*=\s*/i,""),s.units);
      if(n===null||!Number.isFinite(n)||n<=0){p.report("error","Offset: enter a positive length.");return true;}
      s.distance=n;
    }
    clearHover();s.step="side";capture(s);const reason=block(s);if(reason)p.report("error","Offset: "+reason);return true;
  }
  function advance(s:Draft){
    if(!s.first.length){say(s);return;}
    if(s.name==="Offset"){
      if(s.first.length!==1){p.report("info","Offset: select one exact curve.");return;}
      s.step=s.distance===undefined?"distance":"side";capture(s);const reason=block(s);if(reason)p.report("error","Offset: "+reason);
    }else if(s.name==="Explode"){
      void commit(s,{type:"replace_exact",edit:{operation:"explode_curves",sources:s.first.map(h=>h.id),output_prefix:s.prefix}});
    }else if(s.name==="Join"){
      if(s.first.length<2){say(s);return;}
      void commit(s,{type:"replace_exact",edit:{operation:"join",sources:s.first.map(v=>v.id),chart:s.frame,result:s.prefix,closed:false}});
    }else{s.step="second";p.clear();say(s);}
  }
  async function finish(){
    const s=d;if(!s)return false;
    if(s.busy)return true;
    if(!live(s)){cancel(false);p.report("error",s.name+": input expired. No edit sent.");return true;}
    if(s.step==="first"){advance(s);return true;}
    if(s.name==="Split"&&(s.second.length||s.points.length)){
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
      s.trimHistory.push(h.id);trimHover=undefined;previewTrim(s);
      return true;
    }
    const list=s.step==="first"?s.first:s.second,i=list.findIndex(v=>v.id===h.id);
    if(mode==="remove"||mode==="toggle"&&i>=0){if(i>=0)list.splice(i,1);}
    else if(i<0){if(list.length>=stageCap(s)){p.report("error",s.name+": select at most "+stageCap(s)+" objects in this step.");return true;}list.push(h);}
    if(refresh)previewSplit(s);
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
    d=s;p.setPicking?.(true);const selection=p.selected(),pre=name==="Explode"?selection.filter(h=>h.kind==="curve"):selection;
    if(pre.length>stageCap(s)){p.report("error",name+": preselection exceeds this step’s "+stageCap(s)+"-object limit. Select again.");return true;}
    if(pre.length&&pre.every(h=>h.owns()&&fits(s,h))){s.first=[...pre];advance(s);}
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
    if(s.name==="Explode")group=group.filter(h=>h.kind==="curve");
    if(group.some(h=>!fits(s,h)||!h.owns())||(s.name==="Offset"&&group.length!==1)){
      p.report("info",s.name+": this selection includes an incompatible or unavailable object. No inputs added.");return true;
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
    previewSplit(s);
    return true;
  }
  return {start,finish,pick,pickGroup,text,trimPicking,hoverTrim,invalidateTrim,active:()=>!!d,cancel,settled:()=>Promise.all([flight,trimPreview.settled()]).then(()=>{})};
}
