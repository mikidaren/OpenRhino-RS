import { loftPlanCrossing } from "../core/geometry/loftPlanCrossing";
import type { CurveData } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import type { LoftDraft } from "./loftSubDWorkflow";
type P = SubDCage["vertices"][number];
const distance = (a: P, b: P) => Math.hypot(a[0]-b[0], a[1]-b[1], a[2]-b[2]);
const lerp = (a: P, b: P, t: number): P => [0,1,2].map(i => a[i]+t*(b[i]-a[i])) as P;

const POINT_EPS = 1e-9; // absolute XYZ distance, model metres
export function loftPoints(c: CurveData): P[] {
  const points = c.points.map(p => [p.x,p.y,p.z] as P);
  if (c.closed && points.length > 1 && distance(points[0],points[points.length-1]) <= POINT_EPS) points.pop();
  return points;
}

// A closed loft already creates the last-to-first span. Do not bridge a
// second copy of its starting station, even with a different authored seam.
// Compare in world coordinates, not shape space. Direct comparison avoids
// treating proximity as a transitive equality in a string matching algorithm.
export function closingProfileIssue({sections,options}:LoftDraft, curves:readonly CurveData[]) {
  if (!options.closed || sections.length<3) return null;
  const a=curves.find(c=>c.id===sections[0].id);
  const b=curves.find(c=>c.id===sections[sections.length-1].id);
  if (!a || !b || a.closed!==b.closed) return null;
  const x=loftPoints(a), y=loftPoints(b), n=x.length;
  if (n!==y.length || n<2) return null;
  // Natural mode is already bounded to <=1365 points by MAX_LOFT_FACES.
  // Bound pathological repeated source knots even with explicit resampling.
  let budget=Math.max(4*n,4_000_000);
  for(let start=0;start<n;start++){
    if(!(distance(x[0],y[start])<=POINT_EPS)) continue;
    for(const dir of [1,-1]){
      if(!a.closed && start!==(dir===1?0:n-1)) continue;
      let i=1;
      for(;i<n;i++){
        if(--budget<0) return "complex";
        if(!(distance(x[i],y[(start+dir*i+n)%n])<=POINT_EPS)) break;
      }
      if(i===n) return "duplicate";
    }
  }
  return null;
}

// A level-two smooth preview expands each control quad into 16 faces.
export const MAX_LOFT_FACES = 4096;
export function loftFaceCount({ sections, options }: LoftDraft, curves: readonly CurveData[]) {
  const first = sections[0];
  const source = first && curves.find(c => c.id === first.id);
  const segments = options.shapeSegments ?? (source ? loftPoints(source).length - (source.closed ? 0 : 1) : 0);
  return segments * options.divisions * (sections.length - (options.closed ? 0 : 1));
}

// Section parameter is normalized control-polygon index. Natural mode only
// rotates/reverses authored vertices. Explicit segment counts allow resampling.
export function loftCage(draft: LoftDraft, curves: readonly CurveData[]): SubDCage | null {
  const { sections, options: o } = draft;
  if (sections.length < 2 || o.corners || o.creases || (o.closed && sections.length < 3)
    || !Number.isSafeInteger(o.divisions) || o.divisions < 1) return null;
  if (loftFaceCount(draft, curves) > MAX_LOFT_FACES || closingProfileIssue(draft,curves)) return null;
  const ring = sections[0].closed;
  const lookup = new Map(curves.map(c => [c.id,c]));
  const rows: P[][] = [];
  const spans = sections.length - (o.closed ? 0 : 1);
  const count = spans * o.divisions + (o.closed ? 0 : 1);
  for (const s of sections) {
    const curve = lookup.get(s.id);
    if (!curve || curve.closed !== ring || s.closed !== ring) return null;
    const p = loftPoints(curve);
    const n = p.length;
    const cols = o.shapeSegments === null ? n : o.shapeSegments + (ring ? 0 : 1);
    if (!Number.isSafeInteger(cols) || Math.min(n,cols) < (ring ? 3 : 2)
      || count * cols > 16384 || (rows.length && cols !== rows[0].length)
      || p.some((a,i) => !a.every(Number.isFinite) || ((i || ring) && distance(a,p[(i+n-1)%n]) <= POINT_EPS))) return null;
    const offset = ring ? s.seam*n : s.flipped ? n-1 : 0;
    if (o.shapeSegments === null && Math.abs(offset - Math.round(offset)) > 1e-8) return null;
    const row: P[] = [];
    for (let i=0; i<cols; i++) {
      const u = offset + (s.flipped ? -1 : 1) * i * (ring ? n/cols : (n-1)/(cols-1));
      const k = Math.floor(u);
      const a = ((k%n)+n)%n;
      row.push(o.shapeSegments === null ? p[((Math.round(u)%n)+n)%n] : lerp(p[a], p[(a+1)%n], u-k));
    }
    rows.push(row);
  }
  const vertices: P[] = [], faces: number[][] = [];
  const cols = rows[0].length;
  // Check each authored span before subdivisions can hide the crossing
  // on a new row. Keep profile direction explicit and let the user Flip.
  for (let r=0; r<spans; r++) {
    const first=rows[r], second=rows[(r+1)%rows.length];
    for (let i=0; i<cols-(ring ? 0 : 1); i++) {
      const j=(i+1)%cols;
      const a=first[i], b=first[j], c=second[j], d=second[i];
      if (loftPlanCrossing(a,b,c,d)) return null;
    }
  }
  for (let r=0; r<count; r++) {
    const j = Math.floor(r/o.divisions), t = (r%o.divisions)/o.divisions;
    rows[j].forEach((v,i) => vertices.push(t ? lerp(v,rows[(j+1)%rows.length][i],t) : v));
  }
  for (let r=0; r<spans*o.divisions; r++) {
    const start = r*cols, end = ((r+1)%count)*cols;
    for (let i=0; i<cols-(ring ? 0 : 1); i++) {
      const next = (i+1)%cols;
      const face = [start+i,start+next,end+next,end+i];
      // Reject collapsed quads, including the last-to-first wrap.
      const [a,b,c,d] = face.map(index => vertices[index]);
      const u = a.map((v,k) => v-c[k]), v = b.map((w,k) => w-d[k]);
      const area2 = Math.hypot(u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]);
      if (!Number.isFinite(area2) || area2 <= 1e-12 || Math.min(distance(a,b),distance(b,c),distance(c,d),distance(d,a)) <= POINT_EPS) return null;
      faces.push(face);
    }
  }
  return { vertices, faces, smooth:true, level:2, color:[80,180,170], layer:"Default", name:"SubD Loft" };
}
