import {createSplitResultPreviewV2,type SplitPreviewPortV2} from "./splitResultPreviewV2";
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
type Pt=[number,number,number];
type XYZ=KernelDisplayPlacementV2["origin"];
type Name="Join"|"Split"|"Trim"|"Offset"|"Extend";
export const isOrderedExactEdit=(name:string):name is Name=>["Join","Split","Trim","Offset","Extend"].includes(name);
export type EditHit=Readonly<{id:string;kind:"body"|"curve"|"point";owns():boolean}>;
export type OffsetEdit={type:"curve_edit";edits:[{operation:"offset_picked";curve:string;chart:KernelDisplayPlacementV2;distance:number|null;pick:[number,number];output_prefix:string}]};
type Ports={
  splitPreview?:SplitPreviewPortV2;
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
  prefix:string;authorized?:()=>boolean;mode?:InteractiveSessionState;distance?:number|null;busy?:boolean};
const xyz=([x,y,z]:Pt)=>({x,y,z});
const uv=(p:XYZ,frame:KernelDisplayPlacementV2):[number,number]=>{
  const x=p.x-frame.origin.x,y=p.y-frame.origin.y,z=p.z-frame.origin.z;
  const dot=(a:XYZ)=>a.x*x+a.y*y+a.z*z;
  return [dot(frame.x_axis),dot(frame.y_axis)];
};
const prompt=(d:Draft)=>d.step==="first"?
  ({Join:"Select curves or surfaces to join; Enter confirms.",Split:"Select objects to split; press Enter before picking cutters.",Trim:"Select cutters; press Enter.",Extend:"Select target boundary curve (or preselect multiple):",Offset:"Select the curve to offset."})[d.name]:
  d.step==="second"?({Split:"Select cutting objects, or type Point; Enter splits and keeps all pieces.",Trim:"Click the pieces to remove; Enter applies all picks in one edit.",Extend:"Click near the end of the curve to extend to the boundary:",Join:"",Offset:""})[d.name]:
  d.step==="points"?"Click split points; Enter confirms.":d.step==="distance"?"Enter a positive offset distance or choose ThroughPoint.":"Click the offset side.";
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
  let d:Draft|undefined;const splitPreview=createSplitResultPreviewV2(p.splitPreview);
  let wanted:{draft:Draft;cmd:OffsetEdit}|undefined,flight:Promise<void>|undefined;
  const live=(s:Draft)=>d===s&&s.authorized?.()!==false&&same(p.current(),s.lease)&&[...s.first,...s.second,...s.clicks.map(c=>c.hit)].every(h=>h.owns());
  const say=(s:Draft)=>p.report("info",s.name+": "+prompt(s));
  function clearHover(){splitPreview.clear();wanted=undefined;p.paint(undefined);}
  function cancel(announce=true){
    if(!d)return false;
    const s=d;d=undefined;p.setPicking?.(false);clearHover();
    if(s.mode&&s.mode===p.session())p.setSession(null);
    if(announce)p.report("info",s.name+": cancelled.");
    return true;
  }
  function offset(s:Draft,world:XYZ):OffsetEdit{return {type:"curve_edit",edits:[{operation:"offset_picked",
    curve:s.first[0].id,chart:s.frame,distance:s.distance??null,pick:uv(world,s.frame),output_prefix:s.prefix}]};}
  function hover(s:Draft,point:Pt){
    if(s.step!=="side"||s.busy||!live(s)||!point.every(Number.isFinite)){clearHover();return;}
    wanted={draft:s,cmd:offset(s,xyz(point))};
    if(flight)return;
    flight=(async()=>{
      while(wanted){
        const job:{draft:Draft;cmd:OffsetEdit}=wanted;let result;
        try{result=await p.peek(job.draft.lease,job.cmd);}catch{/* a failed preview never changes the model */}
        if(wanted===job){wanted=undefined;if(live(job.draft)&&!job.draft.busy)p.paint(result);break;}
      }
    })().finally(()=>{flight=undefined;});
  }
  const splitCommand=(s:Draft)=>({type:"replace_exact",edit:{operation:"split_batch",targets:s.first.map(h=>h.id),cutters:s.second.map(h=>h.id),points:s.points.map(q=>({...q})),chart:s.frame,output_prefix:s.prefix}});
  function previewSplit(s:Draft){
    if(s.name!=="Split"||s.step==="first")return;
    if(!s.second.length&&!s.points.length){splitPreview.clear();return;}
    if(s.first.some(h=>h.kind==="point"))return;
    splitPreview.show(s.lease,splitCommand(s),s.first.map(h=>h.kind==="body"?"body":"curve"),()=>live(s)&&!s.busy);
  }
  async function commit(s:Draft,cmd:Readonly<Record<string,unknown>>){
    if(s.busy)return;
    s.busy=true;clearHover();await flight;await splitPreview.settled();
    if(!live(s)){if(d===s){cancel(false);p.report("error",s.name+": input expired. No edit sent.");}return;}
    try{
      const r=await p.execute(s.lease,cmd);
      if(d!==s)return;
      cancel(false);
      p.report(r.kind==="published"?"result":"error",r.kind==="published"?s.name+": exact edit committed. One Undo restores the sources.":
        s.name+": "+(r.message??r.code??r.kind)+". Edit not confirmed.");
    }catch{if(d===s){cancel(false);p.report("error",s.name+": edit not confirmed.");}}
  }
  function capture(s:Draft){
    const fn=(point:Pt)=>{
      if(!live(s)||s.mode!==p.session()||s.busy||!point.every(Number.isFinite))return;
      if(s.step==="points"){
        if(s.points.length+s.second.length>=64){p.report("error","Split: at most 64 cutters and points combined.");return;}
        s.points.push(xyz(point));previewSplit(s);say(s);
      }
      else if(s.step==="side")void commit(s,offset(s,xyz(point)));
      else say(s);
    };
    s.mode={commandName:s.name,stepIndex:2,prompt:prompt(s),options:s.name==="Offset"?{Distance:s.distance==null?"":formatMeasurement(s.distance,1,s.units),ThroughPoint:s.distance===null?"Yes":"No"}:{},
      pickedPoints:[],selectedTargetIds:s.first.map(v=>v.id),pickConstraint:{kind:"cplane"},canFinishWithEnter:s.step==="points",
      exactCurveConstruction:{point:fn,preview:point=>s.name==="Offset"&&s.first[0]?buildOffsetPreview(s,p.resolveCurve?.(s.first[0].id),point):null,text:raw=>{if(raw.trim())text(raw);else void finish();},
        hover:point=>{if(s.mode===p.session())hover(s,point);},finish:()=>{void finish();}}};
    p.setSession(s.mode);say(s);
  }
  function text(raw:string){
    const s=d;if(!s||s.busy||!live(s))return false;
    const arg=raw.trim().replace(/^_/,"");
    if(s.name==="Split"&&s.step==="second"&&/^point$/i.test(arg)){s.step="points";capture(s);return true;}
    if(s.name!=="Offset"||!["distance","side"].includes(s.step))return false;
    if(/^throughpoint\s*=\s*no$/i.test(arg)){s.distance=undefined;clearHover();s.step="distance";capture(s);return true;}
    if(/^throughpoint(?:\s*=\s*yes)?$/i.test(arg))s.distance=null;
    else{
      if(!/^(?:distance\s*=|[\d+.-])/i.test(arg))return false;
      const n=parseModelLength(arg.replace(/^distance\s*=\s*/i,""),s.units);
      if(n===null||!Number.isFinite(n)||n<=0){p.report("error","Offset: enter a positive length.");return true;}
      s.distance=n;
    }
    clearHover();s.step="side";capture(s);return true;
  }
  function advance(s:Draft){
    if(!s.first.length){say(s);return;}
    if(s.name==="Offset"){
      if(s.first.length!==1){p.report("info","Offset: select one exact curve.");return;}
      s.step=s.distance===undefined?"distance":"side";capture(s);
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
      const op=s.name==="Trim"?"trim_picked":"extend_picked";
      await commit(s,{type:"curve_edit",edits:s.clicks.map(({hit,world,extra},i)=>({operation:op,curve:hit.id,cutters:s.first.map(h=>h.id),chart:s.frame,pick:uv(world,s.frame),
        ...(s.name==="Trim"?{output_prefix:s.prefix+":"+i,...(extra.length?{additional_picks:extra.map(point=>uv(point,s.frame))}:{})}:{})}))});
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
      p.report("info",s.name+": "+(n+1)+" pick(s) queued. Enter commits, Esc cancels.");return true;
    }
    const list=s.step==="first"?s.first:s.second,i=list.findIndex(v=>v.id===h.id);
    if(mode==="remove"||mode==="toggle"&&i>=0){if(i>=0)list.splice(i,1);}
    else if(i<0){if(list.length>=stageCap(s)){p.report("error",s.name+": select at most "+stageCap(s)+" objects in this step.");return true;}list.push(h);}
    if(refresh)previewSplit(s);
    if(s.name==="Offset"&&s.first.length)advance(s);
    if(s.name==="Extend"&&s.step==="first"&&mode==="add"&&s.first.length===1)advance(s);
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit,frame:KernelDisplayPlacementV2,authorized?:()=>boolean){
    if(!isOrderedExactEdit(name))return false;
    cancel(false);
    const lease=p.current();if(!lease||p.session()){p.report("info",name+": finish the current tool first.");return true;}
    const s:Draft={name,lease,units,frame,first:[],second:[],points:[],clicks:[],step:"first",prefix:p.mint(),authorized};
    if(raw.trim()){
      const input=raw.trim().replace(/^_/,"");
      if(name==="Offset"&&/^ThroughPoint$/i.test(input))s.distance=null;
      else if(name==="Offset"&&/^Distance\s*=/i.test(input)){
        const value=input.replace(/^Distance\s*=\s*/i,"");
        const n=parseModelLength(value,units);if(n!==null&&Number.isFinite(n)&&n>0)s.distance=n;
        else{p.report("error","Offset: invalid distance.");return true;}
      }else{p.report("error",name+": use standalone viewport picks.");return true;}
    }
    d=s;p.setPicking?.(true);const pre=p.selected();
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
  return {start,finish,pick,pickGroup,text,active:()=>!!d,cancel};
}
