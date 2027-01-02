import {readNativeSubdQualityV2,type NativeSubdQualityV2} from "./nativeSubdQualityV2";
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import {exactLineCoordinateV2} from "./exactLineV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {KernelDisplayPlacementV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {EditHit} from "./orderedExactEditV2";
import type {M2ChartReaderV2,M2Command,M2Ghost,M2PickMode,M2Tool,M2ToolPorts} from "./m2ToolPortsV2";

type Pt=[number,number,number];
type Hover={point:Pt};
const primitiveNames=["SubDPlane","SubDBox","SubDSphere","SubDCylinder"] as const;
const curveNames=["SubDRevolve","SubDLoft","MultiPipe"] as const;
const bodyNames=["OffsetSubD","ExtractSrf","ToNURBS","ToggleSubDDisplay","SubDDisplayToggle","SubDTab"] as const;
const names=new Set<string>([...primitiveNames,...curveNames,...bodyNames]);
const primitives=new Set<string>(primitiveNames),curves=new Set<string>(curveNames);
export const isSubdExtractV2=(name:string,raw:string)=>name==="ExtractSrf"&&/(?:^|\s)_?SubD(?:\s|$)/i.test(raw);
export const isNativeSubdCommandV2=(name:string,raw:string)=>names.has(name)&&(name!=="ExtractSrf"||isSubdExtractV2(name,raw));
export const isSubdCreateV2=(name:string)=>primitives.has(name)||curves.has(name);
export const isSubdOutputV2=(name:string,raw:string)=>isNativeSubdCommandV2(name,raw)&&name!=="ToggleSubDDisplay"&&name!=="SubDDisplayToggle"&&name!=="SubDTab";
export const isSubdPrimitiveV2=(name:string)=>primitives.has(name);
export const nativeSubdBodyV2=(view:KernelReadProjectionV2|undefined,id:string)=>view?.caches.some(c=>c.bodyId===id&&c.bodyClass==="subd")===true;
export async function openBlankSubdLeaseV2(operation:ReturnType<typeof createExactAppSessionV2>,current:()=>boolean){
  const epoch=operation.blankEpoch();
  if(!epoch||!current())return;
  const owner=await operation.ensure(current,{epoch,claim:current}),lease=operation.current();
  if(owner&&owner===operation.active()&&lease?.documentId===owner.documentId&&lease.revision===0&&current())return lease;
}
const xyz=([x,y,z]:Pt)=>({x,y,z});
const vec=(v:{x:number;y:number;z:number}):Pt=>[v.x,v.y,v.z];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const dot=(a:Pt,b:Pt)=>a.reduce((n,v,i)=>n+v*b[i],0);
const plus=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const mul=(a:Pt,n:number):Pt=>[a[0]*n,a[1]*n,a[2]*n];
const len=(a:Pt)=>Math.hypot(...a);
const cross=(a:Pt,b:Pt):Pt=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const unit=(a:Pt):Pt=>{const n=len(a);return [a[0]/n,a[1]/n,a[2]/n];};
function cylinderDirection(text:string):Pt|undefined{
  const values=text.split(",").map(t=>t.trim());
  if(values.length!==3||!values.every(t=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(t)))return;
  const a=values.map(Number) as Pt,scale=Math.max(...a.map(Math.abs));
  if(scale>0&&Number.isFinite(scale))return unit(a.map(x=>x/scale) as Pt);
}
const same=(a:EditHit,b:EditHit,name:string)=>a.id===b.id&&(name!=="ExtractSrf"||a.component?.id===b.component?.id);
type Draft={
  name:string;lease?:ExactAuthoringLeaseV2;opening?:Promise<void>;frame:KernelDisplayPlacementV2;units:MeasurementUnit;creation?:ExactLayerCreationV2;authorized?:()=>boolean;readChart?:M2ChartReaderV2;
  prefix:string;objects:string[];selected:EditHit[];points:Pt[];selecting:boolean;sequence:number;committing:boolean;mode?:InteractiveSessionState;
  preview?:{command:M2Command;ghost?:M2Ghost;refusal?:string;quality?:string};hover?:Hover;
  width?:number;depth?:number;height?:number;radius?:number;cx:number;cy:number;cz:number;segments:number;
  profileCount:number;radialCount:number;strutDivisions:number;flat:boolean;cap:boolean;solid:boolean;deleteInput:boolean;
  startAngle:number;sweep:number;distance:number;tolerance:number;closedSections:boolean;seams:Record<string,number>;flipped:Set<string>;
  flatSpecified?:boolean;field?:string;
  cylinderAxis?:{direction:Pt;input:string}|null;
};
function appendPoint(s:Draft,point:Pt){s.points.push(point);s.hover=undefined;}
const bool=(s:string)=>/^(yes|true|1|on)$/i.test(s)?true:/^(no|false|0|off)$/i.test(s)?false:undefined;
function options(s:Draft):Record<string,string>{
  const value=(n:number|undefined)=>n===undefined?"Pick":formatMeasurement(n,1,s.units),yn=(k:boolean)=>k?"Yes":"No";
  const display={Flat:yn(s.flat)};
  switch(s.name){
    case "SubDPlane":return {Width:value(s.width),Depth:value(s.depth),UCount:String(s.cx),VCount:String(s.cy),...display};
    case "SubDBox":return {Width:value(s.width),Depth:value(s.depth),Height:value(s.height),XCount:String(s.cx),YCount:String(s.cy),ZCount:String(s.cz),...display};
    case "SubDSphere":return {Radius:value(s.radius),Segments:String(s.segments),...display};
    case "SubDCylinder":return {Radius:value(s.radius),Height:value(s.height),RadialCount:String(s.radialCount),HeightCount:String(s.cz),Cap:yn(s.cap),Axis:s.cylinderAxis===null?"Enter XYZ":s.cylinderAxis?.input??"CPlane",...display};
    case "SubDRevolve":return {StartAngle:String(s.startAngle),Sweep:String(s.sweep),ProfileCount:String(s.profileCount),RadialCount:String(s.radialCount),...display};
    case "SubDLoft":return {ProfileCount:String(s.profileCount),ClosedSections:yn(s.closedSections),Seam:String(s.seams[s.selected[s.selected.length-1]?.id]??0),Flip:yn(s.flipped.has(s.selected[s.selected.length-1]?.id)),...display};
    case "MultiPipe":return {Radius:value(s.radius),StrutDivisions:String(s.strutDivisions),RadialCount:String(s.radialCount),Cap:yn(s.cap),...display};
    case "OffsetSubD":return {Distance:value(s.distance),Solid:yn(s.solid),DeleteInput:yn(s.deleteInput)};
    case "ExtractSrf":return {Tolerance:value(s.tolerance)};
    case "ToNURBS":return {DeleteInput:yn(s.deleteInput),Tolerance:value(s.tolerance)};
    default:return display;
  }
}
function footprint(s:Draft,hover?:Pt){
  const [a,p]=s.points,b=p??hover;if(!a)return;
  const x=vec(s.frame.x_axis),y=vec(s.frame.y_axis),d=b?sub(b,a):[0,0,0] as Pt;
  const dx=dot(d,x),dy=dot(d,y),width=s.width??Math.abs(dx),depth=s.depth??Math.abs(dy);
  if(!(width>0&&depth>0))return;
  const origin=plus(a,plus(mul(x,dx<0?-width:0),mul(y,dy<0?-depth:0)));
  return {placement:{...s.frame,origin:xyz(origin)},width,depth};
}
function cylinderFrame(s:Draft):KernelDisplayPlacementV2{
  const normal=s.cylinderAxis?.direction;
  if(!normal)return s.frame;
  // Keep the CPlane's X direction projected onto the new base plane.
  let right=cross(normal,vec(s.frame.x_axis));
  if(len(right)<1e-8)right=cross(normal,vec(s.frame.y_axis));
  const y=unit(right),x=cross(y,normal);
  return {...s.frame,x_axis:xyz(x),y_axis:xyz(y),normal:xyz(normal)};
}
function cylinderRim(s:Draft){
  const [center,rim]=s.points,normal=s.cylinderAxis?.direction;
  if(!normal||!rim)return rim;
  const radial=cross(cross(normal,sub(rim,center)),normal);
  if(s.radius===undefined)return plus(center,radial);
  const dir=len(radial)>0?unit(radial):vec(cylinderFrame(s).x_axis);
  return plus(center,mul(dir,s.radius));
}
function radius(s:Draft,hover?:Pt){
  const [a,b]=s.points,point=b??hover;
  if(s.radius!==undefined||!a||!point)return s.radius;
  const d=sub(point,a);
  return s.cylinderAxis?len(cross(s.cylinderAxis.direction,d)):len(d);
}
function opFor(s:Draft,hover?:Pt):Record<string,unknown>|undefined{
  const [a,b,c]=s.points,sources=s.selected.map(h=>h.id),flat=s.flat;
  if(primitives.has(s.name)){
    if(!a)return;
    if(s.name==="SubDPlane"||s.name==="SubDBox"){
      const base=footprint(s,hover);if(!base)return;
      if(s.name==="SubDPlane")return {op:"plane",...base,u_count:s.cx,v_count:s.cy,flat};
      const height=s.height??(b&&(c??hover)?dot(sub((c??hover)!,b),vec(s.frame.normal)):undefined);
      if(height===undefined||height===0)return;
      return {op:"box",...base,placement:height<0?{...base.placement,origin:xyz(plus(vec(base.placement.origin),mul(vec(s.frame.normal),height)))}:base.placement,height:Math.abs(height),x_count:s.cx,y_count:s.cy,z_count:s.cz,flat};
    }
    if(s.cylinderAxis===null||s.field==="axis")return;
    const r=radius(s,hover);if(!r||!(r>0))return;
    const placement={...cylinderFrame(s),origin:xyz(a)};
    if(s.name==="SubDSphere")return {op:"sphere",placement,radius:r,segments:s.segments,flat};
    const rim=cylinderRim(s),top=c??hover,normal=vec(placement.normal);
    const height=s.height??(rim&&top?dot(sub(top,rim),normal):undefined);
    if(height===undefined||height===0)return;
    return {op:"cylinder",placement:height<0?{...placement,origin:xyz(plus(a,mul(normal,height)))}:placement,radius:r,height:Math.abs(height),radial_count:s.radialCount,height_count:s.cz,cap:s.cap,flat};
  }
  if(s.selecting&&hover)return;
  switch(s.name){
    case "SubDRevolve":{
      const end=b??hover;if(!sources[0]||!a||!end||len(sub(end,a))===0)return;
      return {op:"revolve",source:sources[0],axis_start:xyz(a),axis_end:xyz(end),start_angle:s.startAngle*Math.PI/180,sweep:s.sweep*Math.PI/180,profile_count:s.profileCount,radial_count:s.radialCount,flat};
    }
    case "SubDLoft":return sources.length>=2?{op:"loft",sections:sources.map(source=>({source,seam:s.seams[source]??0,flipped:s.flipped.has(source)})),profile_count:s.profileCount,closed_sections:s.closedSections,flat}:undefined;
    case "MultiPipe":return sources.length&&s.radius&&s.radius>0?{op:"multi_pipe",sources,radius:s.radius,strut_divisions:s.strutDivisions,radial_count:s.radialCount,cap:s.cap,flat}:undefined;
    case "OffsetSubD":return sources.length&&s.distance!==0?{op:"offset",sources,distance:s.distance,solid:s.solid,delete_input:s.deleteInput}:undefined;
    case "ExtractSrf":return sources.length?{op:"extract",targets:s.selected.map(h=>({body:h.id,face:h.component!.id})),tolerance:s.tolerance}:undefined;
    case "ToNURBS":return sources.length?{op:"to_nurbs",sources,tolerance:s.tolerance,delete_input:s.deleteInput}:undefined;
    case "ToggleSubDDisplay":return sources.length?{op:"display",sources,flat}:undefined;
  }
}
function ready(s:Draft){return !s.selecting&&!!opFor(s);}
function prompt(s:Draft){
  if(s.cylinderAxis===null||s.field==="axis")return s.name+": enter a nonzero XYZ axis direction or CPlane.";
  if(s.field)return s.name+": enter "+s.field+".";
  if(s.selecting)return s.name+": select "+(s.name==="ExtractSrf"?"SubD faces":curves.has(s.name)?"source curves in order":"SubD objects")+", then press Enter.";
  if(primitives.has(s.name)){
    if(!s.points.length)return s.name+": pick "+(s.name==="SubDBox"||s.name==="SubDPlane"?"the first corner.":"the centre.");
    if(!s.points[1]&&!ready(s))return s.name+": pick "+(s.name==="SubDBox"||s.name==="SubDPlane"?"the opposite corner":"the radius point")+", or enter dimensions.";
    if(!ready(s))return s.name+": pick or enter the height.";
  }
  if(s.name==="SubDRevolve"&&!s.points[1])return s.points.length?"SubDRevolve: pick the axis end (Enter for CPlane normal).":"SubDRevolve: pick the axis start.";
  return s.name+": adjust options or press Enter to accept the native preview.";
}
function textOption(s:Draft,raw:string):boolean{
  const t=raw.trim().replace(/^_+/,""),low=t.toLowerCase(),kv=/^([a-z]+)\s*=\s*(.+)$/i.exec(t);
  if(low==="subd")return true;
  if(low==="flat"||low==="smooth"){s.flat=low==="flat"?!s.flat:false;s.flatSpecified=true;return true;}
  if(low==="normal"&&s.name==="SubDRevolve"&&s.points[0]){s.points=[s.points[0],plus(s.points[0],vec(s.frame.normal))];s.hover=undefined;return true;}
  const axis=s.name==="SubDCylinder"?/^axis(?:\s*=\s*(.*))?$/i.exec(t):null;
  if(axis||s.field==="axis"&&!kv&&t){
    if(axis&&axis[1]===undefined){s.field="axis";return true;}
    const input=(axis?.[1]??t).trim();
    const direction=cylinderDirection(input);
    s.cylinderAxis=direction?{direction,input}:/^cplane$/i.test(input)?undefined:null;
    s.field=s.cylinderAxis===null?"axis":undefined;
    return true;
  }
  const coordinate=exactLineCoordinateV2(t,s.units,s.points[0]);
  if(!kv&&"point" in coordinate&&!s.selecting){appendPoint(s,coordinate.point);return true;}
  const key=kv?.[1].toLowerCase()??s.field??low,val=kv?.[2]??(s.field?t:"");
  if(s.name==="ToggleSubDDisplay"&&key==="mode"){
    const mode=val.trim().toLowerCase();
    if(mode==="toggle"){s.flatSpecified=false;return true;}
    if(mode!=="smooth"&&mode!=="box"&&mode!=="flat")return false;
    s.flat=mode!=="smooth";s.flatSpecified=true;return true;
  }
  if(key==="center"||key==="origin"||key==="axisstart"||key==="axisend"){
    const q=exactLineCoordinateV2(val,s.units);
    if(!("point" in q))return false;
    if(key==="axisend"&&s.points.length)s.points=[s.points[0],q.point];else s.points=[q.point];
    s.hover=undefined;
    return true;
  }
  const bools:Record<string,"flat"|"cap"|"solid"|"deleteInput"|"closedSections">={flat:"flat",cap:"cap",solid:"solid",deleteinput:"deleteInput",closedsections:"closedSections"};
  const b=bools[key];if(b){const x=kv?bool(val):!s[b];if(x===undefined)return false;s[b]=x;if(b==="flat")s.flatSpecified=true;return true;}
  const lengths:Record<string,"width"|"height"|"depth"|"radius"|"distance"|"tolerance">={width:"width",height:s.name==="SubDPlane"?"depth":"height",depth:"depth",radius:"radius",distance:"distance",tolerance:"tolerance"};
  const nums:Record<string,"cx"|"cy"|"cz"|"segments"|"profileCount"|"radialCount"|"strutDivisions"|"startAngle"|"sweep">={ucount:"cx",vcount:"cy",xcount:"cx",ycount:"cy",zcount:"cz",heightcount:"cz",segments:"segments",profilecount:"profileCount",radialcount:"radialCount",strutdivisions:"strutDivisions",startangle:"startAngle",sweep:"sweep"};
  if(key==="flip"||key==="seam"){
    const id=s.selected[s.selected.length-1]?.id;if(!id)return false;
    if(key==="flip"){const value=kv?bool(val):!s.flipped.has(id);if(value===undefined)return false;if(value)s.flipped.add(id);else s.flipped.delete(id);return true;}
    if(!val){s.field=key;return true;}const n=Number(val);if(!(n>=0&&n<=1))return false;s.seams[id]=n;s.field=undefined;return true;
  }
  if(lengths[key]||nums[key]){
    if(!val){s.field=key;return true;}
    if(lengths[key]){const v=parseModelLength(val,s.units);if(v===null||(key!=="distance"&&key!=="height"&&v<=0))return false;s[lengths[key]]=v;}
    else {const n=Number(val);if(!Number.isFinite(n)||(!["sweep","startangle"].includes(key)&&(!Number.isInteger(n)||n<1)))return false;s[nums[key]]=n;}
    s.field=undefined;return true;
  }
  if(s.name==="SubDRevolve"){const angle=Number(t.replace(/deg$/i,""));if(Number.isFinite(angle)&&angle!==0){s.sweep=angle;return true;}}
  const n=parseModelLength(t,s.units);
  if(n!==null){
    if(s.name==="SubDSphere"||s.name==="MultiPipe"||s.name==="SubDCylinder"&&!s.radius&&!s.points[1]){if(n<=0)return false;s.radius=n;return true;}
    if(s.name==="SubDBox"||s.name==="SubDCylinder"){s.height=n;return true;}
    if(s.name==="OffsetSubD"){s.distance=n;return true;}
  }
  return false;
}

export function formatSubdConversionQualityV2(rows:readonly NativeSubdQualityV2[],units:MeasurementUnit):string{
  const measure=(v:number)=>formatMeasurement(v,1,units);
  return rows.map(({sourceBody,quality:q})=>{
    const approximation=q.approximation_upper_m===null?"no fitted approximation":"approximation upper bound "+measure(q.approximation_upper_m);
    return sourceBody+": "+q.exact_regular_faces+" regular exact / "+q.exact_sharp_planar_faces+" sharp planar exact / "+q.exact_sharp_bilinear_faces+" sharp bilinear exact / "+q.exact_affine_grid_faces+" affine grid exact / "+q.approximated_source_faces+" fitted source faces; "+approximation+
      ", roundoff upper bound "+measure(q.roundoff_upper_m)+", requested "+measure(q.tolerance_m)+"; tolerance "+(q.tolerance_reached?"reached":"not reached")+".";
  }).join(" ");
}
export function createExactSubdToolV2(p:M2ToolPorts,read:()=>KernelReadProjectionV2|undefined,readQuality=readNativeSubdQualityV2):M2Tool{
  let d:Draft|undefined,queue:Promise<void>=Promise.resolve();
  let qualityRead:AbortController|undefined;
  const currentLease=(lease:ExactAuthoringLeaseV2)=>{
    const current=p.current();return current?.documentId===lease.documentId&&current.revision===lease.revision;
  };
  const live=(s:Draft)=>d===s&&p.session()===s.mode&&(!s.lease||currentLease(s.lease))&&s.authorized?.()!==false&&s.creation?.current()!==false&&s.selected.every(h=>h.owns());
  function cancelQuality(){qualityRead?.abort();qualityRead=undefined;}
  function stop(announce=true){if(!d)return false;const old=d;d=undefined;old.sequence++;cancelQuality();p.paint(undefined);if(p.session()===old.mode)p.setSession(null);if(announce)p.report("info",old.name+": cancelled.");return true;}
  function command(s:Draft,hover?:Pt):M2Command|undefined{
    const op=opFor(s,hover);if(!op)return;
    const output=s.creation?.surfaceOutput,graph=read()?.documentGraph?.status==="ready";
    const count=s.name==="ExtractSrf"||s.name==="ToNURBS"?256:s.name==="OffsetSubD"?Math.max(1,s.selected.length):1;
    if(graph&&s.name!=="ToggleSubDDisplay"){
      while(s.objects.length<count)s.objects.push(crypto.randomUUID());
      return {type:"extra_subd_op",op,output_prefix:s.prefix,...(output?{layer:output.layer}:{}),object_ids:s.objects.slice(0,count)};
    }
    return {type:"extra_subd_op",op,output_prefix:s.prefix};
  }
  function displayMatches(s:Draft,flat=s.flat){
    if(s.name!=="ToggleSubDDisplay"||!s.selected.length||!s.lease)return false;
    const view=read(),lease=s.lease;
    if(view?.documentId!==lease.documentId||view.revision!==lease.revision)return false;
    const matching=new Set(view.caches.filter(c=>c.bodyClass==="subd"&&c.subdFlat===flat).map(c=>c.bodyId));
    return s.selected.every(h=>matching.has(h.id));
  }
  async function reportQuality(s:Draft,cmd:M2Command,lease:ExactAuthoringLeaseV2,seq:number){
    const current=()=>{
      const preview=s.preview;
      return live(s)&&seq===s.sequence&&preview?.command===cmd?preview:undefined;
    };
    if(!current())return;
    const request=qualityRead=new AbortController(),view=read();
    let quality="Native conversion quality unavailable for this preview.";
    if(view?.documentId===lease.documentId&&view.revision===lease.revision){
      try{
        const rows=await readQuality(view,cmd,request.signal);
        const sources=new Set(s.selected.map(h=>h.id));
        if(rows?.length&&rows.every(r=>sources.has(r.sourceBody))&&new Set(rows.map(r=>r.sourceBody)).size===sources.size)
          quality=formatSubdConversionQualityV2(rows,s.units);
      }catch{}
    }
    if(qualityRead===request)qualityRead=undefined;
    const preview=current();
    if(request.signal.aborted||!preview)return;
    s.preview={...preview,quality};
    p.report("info",s.name+" quality: "+quality);
  }
  function schedule(s:Draft,hover?:Hover){
    const seq=++s.sequence,mode=s.mode,lease=s.lease;s.preview=undefined;
    cancelQuality();
    if(!lease||!live(s)||displayMatches(s)){p.paint(undefined);return;}
    const cmd=command(s,hover?.point);
    // A valid ray can still give zero dimensions. Retire the prior geometry
    // without losing the point: typing a dimension can make it usable again.
    if(!cmd&&hover)s.hover={point:hover.point};
    if(!cmd){p.paint(undefined);return;}
    queue=queue.then(async()=>{
      if(!live(s)||seq!==s.sequence)return;
      let ghost:M2Ghost|undefined,refusal:string|undefined;
      try{ghost=await p.peek(lease,cmd,message=>{refusal=message;});}catch{}
      if(!live(s)||(seq!==s.sequence&&(!hover||s.hover!==hover||mode!==s.mode)))return;
      if(ghost&&(ghost.lease.documentId!==lease.documentId||ghost.lease.revision!==lease.revision))ghost=undefined;
      if(!hover||ready(s))s.preview={command:cmd,ghost,refusal};p.paint(ghost);
      // Quality is a read-only report. It does not own the geometry queue.
      if(ghost&&!hover&&(s.name==="ToNURBS"||s.name==="ExtractSrf"))void reportQuality(s,cmd,lease,seq);
    },()=>{});
  }
  function sync(s:Draft){
    const current=()=>live(s)&&p.session()===mode;
    const heightStage=!s.selecting&&(s.name==="SubDBox"||s.name==="SubDCylinder")&&s.points.length===2;
    const mode:InteractiveSessionState={commandName:s.name,stepIndex:s.points.length+s.selected.length,prompt:prompt(s),options:{...options(s),...(s.selecting?{__selecting:"Yes"}:{})},pickedPoints:[...s.points],selectedTargetIds:s.selected.map(h=>h.id),canFinishWithEnter:ready(s)||s.selecting,
      pickConstraint:heightStage?{kind:"surface-distance",basePoint:cylinderRim(s),axis:s.cylinderAxis?.direction??vec(s.frame.normal)}:{kind:"cplane"},
      ...(s.selecting?s.name==="ExtractSrf"?{exactComponentPostSelect:current}:{exactTransformPostSelect:current}:{}),
      exactDocumentCancel:()=>{if(current())stop(false);},
      exactCurveConstruction:{point(pt,source){
          if(!current()||s.selecting||s.committing)return;
          if(!s.points.length&&source?.session===mode&&s.readChart)s.frame=s.readChart(source.pane);
          appendPoint(s,pt);refresh(s);
        },
        hover(pt){
          if(!current()||s.selecting||s.committing||ready(s)||!s.points.length)return;
          // Reuse one uninterrupted hover scope; a miss starts a new one.
          const hover=s.hover??={point:pt};hover.point=pt;schedule(s,hover);
        },
        hoverInvalid(){if(current()&&s.hover){s.hover=undefined;schedule(s);}},preview:()=>null,
        text(raw){if(current()&&!s.committing){if(textOption(s,raw))refresh(s);else if(!raw.trim())void finish(s);}},finish(){if(current())void finish(s);}}};
    s.mode=mode;p.setSession(mode);
  }
  function refresh(s:Draft){
    // Tab uses a common mode for the selection: mixed becomes Flat,
    // and a wholly Flat selection returns to Smooth on the next toggle.
    if(s.name==="ToggleSubDDisplay"&&!s.flatSpecified&&s.selected.length)s.flat=!displayMatches(s,true);
    if(s.points.length===1){
      if(s.name==="SubDBox"&&s.width!==undefined&&s.depth!==undefined)
        appendPoint(s,plus(s.points[0],plus(mul(vec(s.frame.x_axis),s.width),mul(vec(s.frame.y_axis),s.depth))));
      if(s.name==="SubDCylinder"&&s.radius!==undefined)
        appendPoint(s,plus(s.points[0],mul(vec(cylinderFrame(s).x_axis),s.radius)));
    }
    if(ready(s))s.hover=undefined;
    sync(s);schedule(s,s.hover);
  }
  async function finish(s:Draft){
    if(!live(s)||s.committing)return false;
    if(s.selecting){if(!s.selected.length||(s.name==="SubDLoft"&&s.selected.length<2)){p.report("info",prompt(s));return true;}s.selecting=false;refresh(s);return true;}
    if(s.name==="SubDRevolve"&&s.points.length===1){appendPoint(s,plus(s.points[0],vec(s.frame.normal)));refresh(s);return true;}
    if(!ready(s)){p.report("info",prompt(s));return true;}
    if(displayMatches(s)){
      stop(false);
      p.report("info",s.name+": selected SubD display is already "+(s.flat?"Flat.":"Smooth."));
      return true;
    }
    s.committing=true;
    if(s.opening)await s.opening;
    await queue;
    const lease=s.lease;
    if(!lease||!live(s)){s.committing=false;return false;}
    if(!s.preview?.ghost){s.committing=false;p.report("info",s.name+": "+(s.preview?.refusal??"adjust the input to get a native preview."));return true;}
    const r=await p.execute(lease,s.preview.command).catch(()=>({kind:"rejected",message:"Native result could not be confirmed."}));if(d===s)stop(false);
    if(r.kind==="published"||r.kind==="committed"){p.clear();p.report("result",s.name+": native result committed."+(s.preview?.quality?" "+s.preview.quality:""));}else p.report("error",s.name+": "+(r.message??r.kind));return true;
  }
  const accepts=(s:Draft,h:EditHit)=>h.owns()&&(curves.has(s.name)?h.kind==="curve":!primitives.has(s.name)&&h.kind==="body"&&nativeSubdBodyV2(read(),h.id)&&(s.name!=="ExtractSrf"||h.component?.kind==="face"));
  const add=(s:Draft,h:EditHit)=>{if(!s.selected.some(v=>same(v,h,s.name))){if(s.name==="SubDRevolve")s.selected=[h];else s.selected.push(h);}};
  function group(hits:EditHit[],mode:M2PickMode){const s=d;if(!s||!s.selecting||s.committing)return false;const valid=hits.filter(h=>accepts(s,h));
    if(mode==="replace"&&valid.length>1)s.selected=[];if(mode==="remove")s.selected=s.selected.filter(h=>!valid.some(v=>same(h,v,s.name)));
    else for(const h of valid){if(mode==="toggle"&&s.selected.some(v=>same(v,h,s.name)))s.selected=s.selected.filter(v=>!same(v,h,s.name));else add(s,h);}refresh(s);return true;}
  return {start(name,raw,units,frame,authorized,creation,readChart){
    const rawName=name==="SubDTab"||name==="SubDDisplayToggle"?"ToggleSubDDisplay":name;
    if(!isNativeSubdCommandV2(rawName,raw))return false;
    const lease=p.current(),open=!lease&&primitives.has(rawName)?p.openSubdPrimitive:undefined;
    if(!lease&&!open){p.report("info",name+": open a native document first.");return true;}stop(false);
    const s:Draft={name:rawName,lease,frame,units,creation,authorized,readChart,prefix:p.mint(),objects:creation?.surfaceOutput?[creation.surfaceOutput.objectId]:[],selected:[],points:[],selecting:!primitives.has(rawName),sequence:0,committing:false,
      cx:2,cy:2,cz:2,segments:4,profileCount:8,radialCount:12,strutDivisions:2,flat:false,cap:true,solid:false,deleteInput:false,startAngle:0,sweep:360,distance:.25,tolerance:1e-6,closedSections:false,seams:{},flipped:new Set()};
    if(rawName==="MultiPipe")s.radius=.25;for(const h of [...(rawName==="ExtractSrf"?p.selectedComponents?.()??[]:[]),...p.selected()])if(accepts(s,h))add(s,h);
    if(s.selected.length&&!(rawName==="SubDLoft"&&s.selected.length<2))s.selecting=false;
    const args=raw.trim().replace(/^_?SubD(?:\s+|$)/i,"");
    if(args)for(const token of args.includes("=")?args.split(/\s+(?=_?[a-z]+\s*=)/i):args.split(/\s+/))textOption(s,token);
    d=s;refresh(s);
    if(open)s.opening=(async()=>{
      const attached=await open(()=>live(s)).catch(()=>undefined);
      if(!live(s)){
        if(d===s){if(p.session()===s.mode)stop(false);else d=undefined;}
        return;
      }
      if(!attached||!currentLease(attached)){stop(false);p.report("info",name+": the current document could not open for native SubD.");return;}
      s.lease=attached;
      // Input stages are already live; opening must not replace the session
      // identity captured by a press that has not released yet.
      schedule(s,s.hover);
    })();
    return true;
  },active:()=>!!d,managesSelection:()=>!!d,componentPicking:()=>d?.selecting&&d.name==="ExtractSrf"?"face":undefined,cancel:stop,pick:h=>group([h],"add"),pickGroup:group,
  text(raw){if(!d||d.committing)return false;if(textOption(d,raw)){refresh(d);return true;}return false;},finish:()=>d?finish(d):false};
}
