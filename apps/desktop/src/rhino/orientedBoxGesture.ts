import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {exactPrimitiveV2Command,type ExactPrimitiveFrameV2,type ExactPrimitiveIntentV2} from "../app/exactPrimitiveV2";
import {cplaneZAxis,dotPt,WORLD_TOP_CPLANE,WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,type CPlanePt as Pt,type CPlaneState} from "../viewport/cplane";
import type {CameraPreset} from "../types/blueprint";

const finite=(p:readonly number[])=>p.length===3&&p.every(Number.isFinite);
const delta=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const plus=(a:Pt,b:Pt,s:number):Pt=>[a[0]+b[0]*s,a[1]+b[1]*s,a[2]+b[2]*s];
const xyz=([x,y,z]:Pt)=>({x,y,z});
export function boxPlaneEquals(a:CPlaneState,b:CPlaneState):boolean {
  return (["origin","xAxis","yAxis"] as const).every(k=>a[k].every((v,i)=>v===b[k][i]));
}
export function copyBoxPlane(p:CPlaneState):CPlaneState {
  return {name:p.name,origin:[...p.origin],xAxis:[...p.xAxis],yAxis:[...p.yAxis]};
}
export function primitiveBoxPlane(raw:CPlaneState,preset:CameraPreset|undefined,single:boolean):CPlaneState {
  if(single&&boxPlaneEquals(raw,WORLD_TOP_CPLANE)){
    if(preset==="front"||preset==="back")return WORLD_FRONT_CPLANE;
    if(preset==="right"||preset==="left")return WORLD_RIGHT_CPLANE;
  }
  return raw;
}
export function validBoxPlane(p:CPlaneState):boolean {
  return finite(p.origin)&&finite(p.xAxis)&&finite(p.yAxis)&&
    Math.abs(Math.hypot(...p.xAxis)-1)<1e-12&&Math.abs(Math.hypot(...p.yAxis)-1)<1e-12&&Math.abs(dotPt(p.xAxis,p.yAxis))<1e-12;
}
export function boxChart(p:CPlaneState,a:Pt,b:Pt){
  const d=delta(b,a),n=cplaneZAxis(p);
  return {u:dotPt(d,p.xAxis),v:dotPt(d,p.yAxis),h:dotPt(d,n),d,n};
}
export function boxOffset(p:CPlaneState,a:Pt,u:number,v:number):Pt {
  return plus(plus(a,p.xAxis,u),p.yAxis,v);
}
function coplanar(c:ReturnType<typeof boxChart>):boolean {
  const cardinal=c.n.some((x,i)=>Math.abs(x)===1&&c.n.every((v,j)=>i===j||v===0));
  return cardinal?c.h===0:Math.abs(c.h)<=32*Number.EPSILON*Math.max(1,Math.hypot(...c.d));
}
/** Local chart is only a placement request, never a TS B-Rep or mesh. */
export function orientedBoxBase(p:CPlaneState,a:Pt,b:Pt,center:boolean) {
  if(!validBoxPlane(p)||!finite(a)||!finite(b))return;
  const c=boxChart(p,a,b);
  if(!coplanar(c)||!(Math.abs(c.u)>1e-12&&Math.abs(c.v)>1e-12))return;
  const width=Math.abs(c.u)*(center?2:1),depth=Math.abs(c.v)*(center?2:1);
  const base=center?[...a] as Pt:boxOffset(p,a,c.u/2,c.v/2);
  return {base,width,depth,n:c.n,u:c.u,v:c.v};
}
export function orientedBoxPick(p:CPlaneState,a:Pt,b:Pt,heightPoint:Pt,center:boolean) {
  const base=orientedBoxBase(p,a,b,center);
  if(!base||!finite(heightPoint))return;
  const signed=dotPt(delta(heightPoint,b),base.n);
  if(!Number.isFinite(signed)||Math.abs(signed)<=1e-12)return;
  const origin=plus(base.base,base.n,Math.min(0,signed));
  const intent:ExactPrimitiveIntentV2={kind:"Box",anchor:"bottomCenter",width:base.width,depth:base.depth,height:Math.abs(signed)};
  const frame:ExactPrimitiveFrameV2={origin:xyz(origin),x_axis:xyz(p.xAxis),y_axis:xyz(p.yAxis),normal:xyz(base.n)};
  return {intent,frame,signed};
}
export function orientedBoxCommand(p:CPlaneState,a:Pt,b:Pt,h:Pt,center:boolean,id:string) {
  const pick=orientedBoxPick(p,a,b,h,center);
  if(!pick)return;
  return exactPrimitiveV2Command(pick.intent,id,pick.frame)??undefined;
}
export function boxHeightPoint(p:CPlaneState,b:Pt,height:number):Pt {
  return plus(b,cplaneZAxis(p),height);
}
export function boxTypedPoint(p:CPlaneState,base:Pt|undefined,text:string,units:MeasurementUnit):Pt|undefined {
  const fields=text.trim().replace(/^w\s*/i,"").split(/\s*,\s*|\s+/);
  const values=fields.map(x=>parseModelLength(x,units));
  if(values.some(x=>x===null))return;
  if(values.length===3)return values as Pt;
  if(values.length===2)return boxOffset(p,base??p.origin,values[0]!,values[1]!);
}
