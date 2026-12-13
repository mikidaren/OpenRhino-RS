import type { CurveData } from "../../types/blueprint";
import type { SubDCage } from "./subd";
import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, toPt, type Pt } from "./math";

export interface RevolveSubDOptions {
  axisStart: Pt;
  axisEnd: Pt;
  /** Degrees from the input profile; defaults to 0. */
  startAngle?: number;
  /** Signed sweep in degrees, not the absolute end angle. */
  angle: number;
  segmentCount: number;
}

type Station = { radius: number; height: number };
const EPS = 1e-9;
const finite = (p: Pt) => p.length === 3 && p.every(Number.isFinite);
const distance = (a: Pt, b: Pt) => lengthPt(subPt(a,b));

function validateMeridian(points: Station[], closed: boolean) {
  const count = points.length, spans = closed ? count : count - 1;
  const at = (i:number) => points[i % count];
  // Signed perpendicular distance rather than area keeps the tolerance in model units.
  const side = (a:Station,b:Station,c:Station) => {
    const x=b.radius-a.radius, y=b.height-a.height;
    const d=(x*(c.height-a.height)-y*(c.radius-a.radius))/Math.hypot(x,y);
    return Math.abs(d) <= EPS ? 0 : Math.sign(d);
  };
  const apart = (a:number,b:number,c:number,d:number) =>
    Math.max(a,b)+EPS < Math.min(c,d) || Math.max(c,d)+EPS < Math.min(a,b);
  for (let i=0;i<spans;i++) {
    const a=at(i),b=at(i+1);
    if (Math.hypot(a.radius-b.radius,a.height-b.height) <= EPS)
      throw Error("Collapsed profile span");
    if (i+1 < spans || closed) {
      const c=at(i+2);
      if (side(a,b,c)===0 && (b.radius-a.radius)*(c.radius-b.radius)+(b.height-a.height)*(c.height-b.height)<0)
        throw Error("Overlapping profile spans");
    }
    for (let j=i+2;j<spans;j++) {
      if (closed && i===0 && j===spans-1) continue;
      const c=at(j),d=at(j+1);
      if (apart(a.radius,b.radius,c.radius,d.radius) || apart(a.height,b.height,c.height,d.height)) continue;
      if (side(a,b,c)*side(a,b,d)<=0 && side(c,d,a)*side(c,d,b)<=0)
        throw Error("Self-intersecting profile");
    }
  }
}

/** Revolve Output=SubD. The authored control polygon must be a simple meridian
 * in one half-plane of the directed axis. No implicit profiles, caps or re-fit. */
export function revolveSubD(profile:CurveData, options:RevolveSubDOptions):SubDCage {
  const { axisStart:origin, axisEnd, angle, startAngle=0, segmentCount:n }=options;
  if (!finite(origin) || !finite(axisEnd)) throw Error("Invalid revolve axis");
  const axis=subPt(axisEnd,origin), length=lengthPt(axis);
  if (!Number.isFinite(length) || length<=EPS) throw Error("Revolve axis endpoints must differ");
  if (!Number.isFinite(startAngle) || !Number.isFinite(angle) || angle===0 || Math.abs(angle)>360)
    throw Error("Expected a finite start angle and a nonzero sweep up to 360 degrees");
  if (!Number.isSafeInteger(n) || n<1 || Math.abs(angle)/n>=180)
    throw Error("Increase SegmentCount: each face must span less than 180 degrees");
  const full=Math.abs(angle)===360;
  if (!profile || profile.points.length > 513) throw Error("Select a profile with up to 512 controls");
  const controls=profile.points.map(toPt);
  if (!controls.every(finite)) throw Error("Nonfinite profile");
  if (profile.closed && controls.length>1 && distance(controls[0],controls[controls.length-1])<=EPS)
    controls.pop();
  const count=controls.length, spans=profile.closed ? count : count-1;
  if (count<(profile.closed ? 3 : 2)) throw Error("Not enough profile points");
  if (count>512 || spans*n>4096) throw Error("Revolve limit: 512 profile controls and 4096 control faces");
  const unit=scalePt(axis,1/length);
  const offsets=controls.map(point=>{
    const delta=subPt(point,origin);
    const height=dotPt(delta,unit);
    const radial=subPt(delta,scalePt(unit,height));
    return {height,radial,radius:lengthPt(radial)};
  });
  const far=offsets.reduce((a,b)=>a.radius>=b.radius?a:b);
  if (!Number.isFinite(far.radius) || far.radius<=EPS) throw Error("Profile lies on the axis");
  const x=scalePt(far.radial,1/far.radius), y=crossPt(unit,x);
  offsets.forEach(({radial,radius,height},i)=>{
    if (!Number.isFinite(radius) || !Number.isFinite(height)) throw Error("Invalid profile projection");
    if (radius<=EPS) {
      if (profile.closed || (i!==0 && i!==count-1)) throw Error("Only open profile endpoints may meet the axis");
    } else if (dotPt(radial,x)<=0 || Math.abs(dotPt(radial,y))>Math.max(EPS,radius*1e-10)) {
      throw Error("Use a planar meridian on one side of the axis");
    }
  });
  validateMeridian(offsets,profile.closed);
  const vertices:Pt[]=[], faces:number[][]=[];
  const rings:number[][]=[];
  for (let k=0;k<(full?n:n+1);k++) {
    const theta=((startAngle%360)+angle*k/n)*Math.PI/180;
    const direction=addPt(scalePt(x,Math.cos(theta)),scalePt(y,Math.sin(theta)));
    rings.push(offsets.map(({height,radius},i)=>{
      if (radius<=EPS && k>0) return rings[0][i];
      const base=addPt(origin,scalePt(unit,height));
      const point=radius<=EPS ? base : addPt(base,scalePt(direction,radius));
      if (!finite(point)) throw Error("Nonfinite revolved position");
      if (!full && k===n && radius>EPS && distance(vertices[rings[0][i]],point)<=EPS)
        throw Error("Partial-revolution ends coincide within tolerance");
      return vertices.push(point)-1;
    }));
  }
  for (let k=0;k<n;k++) {
    const row=rings[k], next=rings[(k+1)%rings.length];
    for (let i=0;i<spans;i++) {
      const j=(i+1)%count;
      // A pole belongs to every adjacent sector, but only once in a face.
      const face=[...new Set([row[i],next[i],next[j],row[j]])];
      if (angle<0) face.reverse();
      if (face.length<3) throw Error("Collapsed revolve face");
      const a=vertices[face[0]], b=vertices[face[1]], c=vertices[face[2]];
      const normal=crossPt(subPt(b,a),subPt(c,a));
      if (!finite(normal) || lengthPt(normal)<=EPS*EPS ||
          face.some((id,l)=>distance(vertices[id],vertices[face[(l+1)%face.length]])<=EPS))
        throw Error("Collapsed revolve sector");
      faces.push(face);
    }
  }
  return { name:"SubD Revolve", vertices,faces,layer:profile.layer??"Default",smooth:true,level:2,
    color:profile.color?[...profile.color]:[80,180,170] };
}
