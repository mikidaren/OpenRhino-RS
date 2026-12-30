import { cplaneZAxis, dotPt, type CPlaneState, type CPlanePt } from "../viewport/cplane";
import type { CurveData } from "../types/blueprint";

export type CenterArcDirection="CCW"|"CW";
const delta=(a:CPlanePt,b:CPlanePt):CPlanePt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const isFinitePoint=(p:CPlanePt)=>p.length===3&&p.every(Number.isFinite);

export function readCenterArcDirection(value:string|undefined):CenterArcDirection|undefined{
  const key=value?.trim().toUpperCase();
  return key==="CCW" || key==="CW"?key:undefined;
}

export function arcPointOnPlane(frame:CPlaneState,p:CPlanePt) {
  if(!frame || !Array.isArray(frame.origin) || !isFinitePoint(frame.origin) || !isFinitePoint(p))return false;
  const local=delta(p,frame.origin), scale=Math.hypot(...local);
  return Number.isFinite(scale)&&Math.abs(dotPt(local,cplaneZAxis(frame)))<=Math.max(1e-9,scale*1e-12);
}

/** Three authored inputs: a center on the captured plane, a start point
 * establishing radius, and a directional point establishing the end angle.
 * The third point chooses an angle, not a different radius. */
export function centerArcOnPlane(frame:CPlaneState,center:CPlanePt,start:CPlanePt,end:CPlanePt,direction:CenterArcDirection,pie=false):
  {curve:CurveData;radius:number;sweepRadians:number}|null {
  if(!frame || !Array.isArray(frame.origin) || !Array.isArray(frame.xAxis) || !Array.isArray(frame.yAxis)) return null;
  if(!isFinitePoint(frame.origin) || !isFinitePoint(frame.xAxis) || !isFinitePoint(frame.yAxis)) return null;
  const zAxis=cplaneZAxis(frame);
  if(!isFinitePoint(zAxis)) return null;
  if(![center,start,end].every(p=>isFinitePoint(p) && arcPointOnPlane(frame,p)))return null;
  const s=delta(start,center),e=delta(end,center);
  const sx=dotPt(s,frame.xAxis),sy=dotPt(s,frame.yAxis);
  const ex=dotPt(e,frame.xAxis),ey=dotPt(e,frame.yAxis);
  const radius=Math.hypot(sx,sy),endRadius=Math.hypot(ex,ey);
  if(!(radius>1e-9&&endRadius>1e-9&&Number.isFinite(radius)&&Number.isFinite(endRadius)))return null;
  const u=sx/radius,v=sy/radius,a=ex/endRadius,b=ey/endRadius;
  let sweep=Math.atan2(u*b-v*a,u*a+v*b);
  if(!Number.isFinite(sweep)||Math.abs(sweep)<=1e-10)return null;
  if(direction==="CW"&&sweep>0)sweep-=2*Math.PI;
  if(direction==="CCW"&&sweep<0)sweep+=2*Math.PI;
  const segments=Math.max(4,Math.ceil(Math.abs(sweep)/(Math.PI/48)));
  const points=Array.from({length:segments+1},(_,i)=>{
    if(i===0)return {x:start[0],y:start[1],z:start[2]}; // retain a true snapped endpoint
    const angle=sweep*i/segments, x=radius*(u*Math.cos(angle)-v*Math.sin(angle)),y=radius*(u*Math.sin(angle)+v*Math.cos(angle));
    const [px,py,pz]=center.map((p,k)=>p+frame.xAxis[k]!*x+frame.yAxis[k]!*y);
    return {x:px!,y:py!,z:pz!};
  });
  return points.every(p=>[p.x,p.y,p.z].every(Number.isFinite))
    ? pie
      ? {curve:{kind:"Polyline",closed:true,points:[{x:center[0],y:center[1],z:center[2]},...points]},radius,sweepRadians:sweep}
      : {curve:{kind:"Arc",closed:false,points},radius,sweepRadians:sweep}
    : null;
}
