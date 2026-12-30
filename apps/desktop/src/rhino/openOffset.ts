import { lMiter } from "./lMiter";
import { offset2DMiterCurve } from "../core/geometry/offset2DMiter";
import { parseModelLength } from "../core/measurement";
import type { CurveData, RhinoUnitSystem, Vec3 } from "../types/blueprint";

const eps = 1e-9; // metres
const length = (a: Vec3,b: Vec3) => Math.hypot(b.x-a.x,b.y-a.y);
const side = (a: Vec3,b: Vec3,p: Vec3) => {
  const len = length(a,b);
  return len > 0 && Number.isFinite(len)
    ? ((b.x-a.x)*(p.y-a.y) - (b.y-a.y)*(p.x-a.x))/len
    : NaN;
};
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

// Every non-incident vertex must lie strictly inside each supporting
// half-plane. Unlike signed turns alone, this also rules out star polygons.
function convexWinding(pts: Vec3[]) {
  const n=pts.length;
  if(n<3) throw Error("A closed polyline needs at least three corners.");
  const winding=Math.sign(side(pts[0]!,pts[1]!,pts[2]!));
  for(let i=0;i<n;i++){
    const next=(i+1)%n;
    const a=pts[i]!, b=pts[next]!, c=pts[(i+2)%n]!;
    const cosine=((b.x-a.x)*(c.x-b.x)+(b.y-a.y)*(c.y-b.y))/(length(a,b)*length(b,c));
    if(!(cosine> -0.875)) throw Error("Corner too sharp for a single miter.");
    for(let j=0;j<n;j++){
      if(j!==i && j!==next && !(winding*side(a,b,pts[j]!)>eps)){
        throw Error("Closed polylines must be strictly convex or a six-corner axis-aligned L. Other concave shapes are unsupported.");
      }
    }
  }
  return winding;
}

function checkRing(pts: Vec3[], out: Vec3[], winding: number, distance: number) {
  const inward=winding*distance>0;
  if(convexWinding(out)!==winding) throw Error("Offset collapsed or changed winding.");
  const outer=inward ? pts : out, inner=inward ? out : pts;
  for(let i=0;i<pts.length;i++){
    const j=(i+1)%pts.length;
    const a=pts[i]!, b=pts[j]!, p=out[i]!, q=out[j]!;
    if(!((b.x-a.x)*(q.x-p.x)+(b.y-a.y)*(q.y-p.y)>0 &&
         Math.abs(side(a,b,p)-distance)<=eps && Math.abs(side(a,b,q)-distance)<=eps)){
      throw Error("Offset reversed a segment or lost precision.");
    }
    if(!inner.every(point=>winding*side(outer[i]!,outer[j]!,point)>eps)){
      throw Error("Offset rings must be strictly nested.");
    }
  }
  return (winding>0 ? "CCW" : "CW") + (inward ? ", inward" : ", outward");
}

export function openOffset(curve: CurveData, raw: string) {
  if(!curve || typeof curve !== "object" || curve.closed) throw Error("Expected an open polyline.");
  return planarOffset(curve,raw);
}

/** Signed planar offset. A caller without a validated document unit must
 * provide a suffix rather than silently interpreting a bare value as metres. */
export function planarOffset(curve: CurveData, raw: string, units?: RhinoUnitSystem) {
  if (!curve || typeof curve !== "object" || !Array.isArray(curve.points) || typeof raw !== "string") {
    throw Error("Select one XY rectangle or supported polyline (open, strictly convex closed or six-corner axis-aligned L; up to 512 vertices).");
  }
  const value=raw.trim().replace(/^Distance\s*=\s*/i,"");
  const validUnit=units==="m" || units==="mm" || units==="cm" || units==="ft" || units==="in";
  if (!validUnit && !/(?:mm|cm|m|ft|in)$/i.test(value)) {
    throw Error("Specify a distance with units, e.g. Distance=250mm (left) or -250mm (right).");
  }
  const distance=parseModelLength(value, units);
  if (distance===null || Math.abs(distance)<=eps) {
    throw Error("Specify a nonzero distance with units or in document units.");
  }
  let pts=curve.points;
  if(curve.closed && pts.length>3){
    const a=pts[0]!,b=pts[pts.length-1]!;
    if(a.x===b.x && a.y===b.y && a.z===b.z) pts=pts.slice(0,-1);
  }
  // A native Rectangle is four straight closed edges. Still certify its
  // plane, winding, intersections and setback using the existing ring path.
  const rectangle=curve.kind==="Rectangle" && curve.closed && pts.length===4;
  if((curve.kind!=="Polyline" && !rectangle) || pts.length<2 || pts.length>512 ||
     length(pts[0]!,pts[pts.length-1]!)<=eps) {
    throw Error("Select one XY rectangle or supported polyline (open, strictly convex closed or six-corner axis-aligned L; up to 512 vertices).");
  }
  validate(pts);
  const x=pts.map(p=>p.x),y=pts.map(p=>p.y);
  if(Math.abs(distance)>Math.hypot(Math.max(...x)-Math.min(...x),Math.max(...y)-Math.min(...y))) {
    throw Error("Distance exceeds the curve's XY diagonal.");
  }
  // A strictly convex hexagon cannot have six axis-aligned sides.
  if(curve.closed && pts.length===6 && pts.every((a,i)=>{
    const b=pts[(i+1)%6]!;
    return a.x===b.x || a.y===b.y;
  })) {
    const {points,ring}=lMiter(pts,distance);
    const offset:CurveData={kind:"Polyline",closed:true,points};
    return {curve:offset,distance,ring};
  }
  const winding=curve.closed ? convexWinding(pts) : 0;
  // The node uses positive outward for closed rings. The CAD command
  // always uses positive left and negative right in the input direction.
  const signed=curve.closed ? -winding*distance : distance;
  const offset = offset2DMiterCurve(curve, signed, 4);
  if(offset.closed!==curve.closed || offset.points.length!==pts.length) {
    throw Error("Offset collapsed or requires a bevel.");
  }
  const out=offset.points;
  validate(out);
  if(curve.closed) return {curve:offset,distance,ring:checkRing(pts,out,winding,distance)};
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
  return {curve:offset,distance,ring:""};
}
