import { addPt, centroidPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";

type XY = [number, number];
const fail = (error:string) => ({ok:false as const,error});
export const EPS = 1e-12; // coordinates are normalized by the loop radius
export const PLANE_EPS = 1e-9;
export const turn = (a:XY,b:XY,c:XY) => (b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0]);
const sign = (n:number) => n>EPS ? 1 : n< -EPS ? -1 : 0;
function intersects(a:XY,b:XY,c:XY,d:XY) {
  for (const k of [0,1] as const) {
    if (Math.max(a[k],b[k])+EPS < Math.min(c[k],d[k]) ||
        Math.max(c[k],d[k])+EPS < Math.min(a[k],b[k])) return false;
  }
  return sign(turn(a,b,c))*sign(turn(a,b,d))<=0 && sign(turn(c,d,a))*sign(turn(c,d,b))<=0;
}

export function simple(p:XY[]) {
  const n=p.length;
  for (let i=0;i<n;i++) {
    const a=p[i]!, b=p[(i+1)%n]!, c=p[(i+2)%n]!;
    if (Math.hypot(a[0]-b[0],a[1]-b[1])<=EPS) return false;
    // Collinear authored knots are allowed, but reversal overlaps an edge.
    if (Math.abs(turn(a,b,c))<=EPS &&
        (b[0]-a[0])*(c[0]-b[0])+(b[1]-a[1])*(c[1]-b[1])<=0) return false;
    for (let j=i+2;j<n;j++) {
      if (i===0 && j===n-1) continue;
      if (intersects(a,b,p[j]!,p[(j+1)%n]!)) return false;
    }
  }
  return true;
}

/** Only strictly convex, empty ears can be removed. An authored vertex
 * sitting on the proposed diagonal blocks it, preventing a T-junction. */
export function triangulate(p:XY[], rim:number[]) {
  const n=p.length;
  const next=p.map((_,i)=>(i+1)%n), prev=p.map((_,i)=>(i+n-1)%n);
  const queue=p.map((_,i)=>i);
  const faces:number[][]=[];
  let twiceArea=0;
  for (let q=0;q<queue.length && faces.length<n-2;q++) {
    const i=queue[q]!, a=prev[i]!, b=next[i]!;
    if (b<0) continue;
    const left=p[a]!, tip=p[i]!, right=p[b]!;
    const area=turn(left,tip,right);
    if (!(area>EPS)) continue;
    let empty=true;
    for (let j=next[b]!;j!==a;j=next[j]!) {
      const v=p[j]!;
      if (turn(left,tip,v)>=-EPS && turn(tip,right,v)>=-EPS && turn(right,left,v)>=-EPS) {
        empty=false; break;
      }
    }
    if (!empty) continue;
    faces.push([rim[a]!,rim[i]!,rim[b]!]);
    twiceArea+=area;
    next[a]=b; prev[b]=a; next[i]=-1;
    queue.push(a,b);
  }
  const expected=p.reduce((s,a,i)=>s+turn([0,0],a,p[(i+1)%n]!),0);
  return faces.length===n-2 && Math.abs(expected-twiceArea)<=EPS*n ? faces : null;
}

/** Local, normalized, positively oriented coordinates. No world-coordinate snapping. */
export function projectPlanarRing(vertices:Pt[], rim:number[]) {
  const origin=vertices[rim[0]!]!;
  const offsets=rim.map(i=>subPt(vertices[i]!,origin));
  const scale=offsets.reduce((m,v)=>Math.max(m,lengthPt(v)),0);
  if (!(scale>0 && Number.isFinite(1/scale))) return fail("Invalid loop extent.");
  const local=offsets.map(v=>scalePt(v,1/scale));
  const normal=local.reduce<Pt>((sum,v,i)=>addPt(sum,crossPt(v,local[(i+1)%rim.length]!)),[0,0,0]);
  const area=lengthPt(normal);
  if (!(area>EPS && Number.isFinite(area))) return fail("The loop has no stable plane or signed area.");
  const z=scalePt(normal,1/area);
  if (local.some(q=>Math.abs(dotPt(q,z))>PLANE_EPS)) return fail("Planar Fill requires a planar loop.");
  const axis:Pt=Math.abs(z[0])<0.8?[1,0,0]:[0,1,0];
  const x=crossPt(axis,z), y=crossPt(z,x);
  const project=(q:Pt):XY=>[dotPt(q,x),dotPt(q,y)];
  const points=local.map(project);
  return {ok:true as const,origin,scale,x,y,z,project,points};
}

/** A strictly forward sweep around the center with one ray crossing is
 * a non-overlapping fan. Checking turns alone would accept a pentagram.
 * Keep dense convex extrusions linear; bound the quadratic fallback. */
export function extrusionCap(vertices:Pt[]) {
  const rim=vertices.map((_,i)=>i);
  const domain=projectPlanarRing(vertices,rim);
  if (!domain.ok) return null;
  const {points,origin,scale,project,z}=domain;
  const center=centroidPt(vertices);
  const c=project(scalePt(subPt(center,origin),1/scale));
  let crossings=0;
  const forward=points.every((a,i)=>{
    const b=points[(i+1)%points.length]!;
    if (a[1]<=c[1] && b[1]>c[1]) crossings++;
    return turn(c,a,b)>0;
  });
  if (forward && crossings===1) return {normal:z,center,faces:null};
  if (points.length>2048 || !simple(points)) return null;
  const faces=triangulate(points,rim);
  return faces ? {normal:z,center:null,faces} : null;
}
