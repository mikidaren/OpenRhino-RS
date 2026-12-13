import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { parseModelLength } from "../core/measurement";
import type { CurveData, Vec3 } from "../types/blueprint";

const eps = 1e-9; // metres
const length = (a: Vec3,b: Vec3) => Math.hypot(b.x-a.x,b.y-a.y);
const side = (a: Vec3,b: Vec3,p: Vec3) =>
  ((b.x-a.x)*(p.y-a.y) - (b.y-a.y)*(p.x-a.x))/length(a,b);
function crosses(a: Vec3,b: Vec3,c: Vec3,d: Vec3) {
  for (const k of ["x","y"] as const) {
    if (Math.max(a[k],b[k])+eps < Math.min(c[k],d[k]) ||
        Math.max(c[k],d[k])+eps < Math.min(a[k],b[k])) return false;
  }
  const same = (u:number,v:number) => (u>eps && v>eps) || (u< -eps && v< -eps);
  return !same(side(a,b,c),side(a,b,d)) && !same(side(c,d,a),side(c,d,b));
}
function validate(pts: Vec3[]) {
  const first=pts[0]!;
  if (pts.some(p=>![p.x,p.y,p.z].every(Number.isFinite) || p.z!==first.z)) {
    throw Error("Use a horizontal XY polyline with one constant Z.");
  }
  for (let i=1;i<pts.length;i++) {
    const a=pts[i-1]!, b=pts[i]!;
    if (length(a,b)<=eps) throw Error("Zero or collapsed segment.");
    if (i>1) {
      const c=pts[i-2]!;
      const cosine=((a.x-c.x)*(b.x-a.x)+(a.y-c.y)*(b.y-a.y))/(length(c,a)*length(a,b));
      // A miter longer than 4x the distance would split into a bevel.
      if (!(cosine> -0.875)) throw Error("Corner too sharp for a single miter.");
    }
    for(let j=1;j<i-1;j++) {
      if(crosses(a,b,pts[j-1]!,pts[j]!)) throw Error("Self-intersection or non-adjacent contact.");
    }
  }
}

/** Signed planar offset; R610 does not expose document units. Never interpret
 * a unitless value as metres. Retain only one-to-one, non-folding miters. */
export function openOffset(curve: CurveData, raw: string) {
  const value=/^(?:Distance\s*=\s*)?(.+(?:mm|cm|m|ft|in))$/i.exec(raw.trim())?.[1];
  const distance=value ? parseModelLength(value) : null;
  if (distance===null || Math.abs(distance)<=eps) {
    throw Error("Specify a nonzero distance with units, e.g. Distance=250mm (left) or -250mm (right).");
  }
  const pts=curve.points;
  if(curve.kind!=="Polyline" || curve.closed || pts.length<2 || pts.length>512 ||
     length(pts[0]!,pts[pts.length-1]!)<=eps) {
    throw Error("Select one open polyline (2–512 vertices).");
  }
  validate(pts);
  const x=pts.map(p=>p.x),y=pts.map(p=>p.y);
  if(Math.abs(distance)>Math.hypot(Math.max(...x)-Math.min(...x),Math.max(...y)-Math.min(...y))) {
    throw Error("Distance exceeds the curve's XY diagonal.");
  }
  const pin=evaluateV9Node("curve.offset_2d_miter",{
    curve:{kind:"Curve",value:curve},distance:{kind:"Float",value:distance},miter_limit:{kind:"Float",value:4},
  })?.curve;
  if(pin?.kind!=="Curve" || pin.value.closed || pin.value.points.length!==pts.length) {
    throw Error("Offset collapsed or requires a bevel.");
  }
  const out=pin.value.points;
  validate(out);
  for(let i=1;i<pts.length;i++){
    const a=pts[i-1]!,b=pts[i]!,p=out[i-1]!,q=out[i]!;
    if((b.x-a.x)*(q.x-p.x)+(b.y-a.y)*(q.y-p.y)<=0 ||
       Math.abs(side(a,b,p)-distance)>eps || Math.abs(side(a,b,q)-distance)>eps) {
      throw Error("Offset reversed a segment or lost precision.");
    }
    for(let j=1;j<pts.length;j++){
      if(crosses(p,q,pts[j-1]!,pts[j]!)) throw Error("Offset crosses or touches the source.");
    }
  }
  return {curve:pin.value,distance};
}
