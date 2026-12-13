import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";
import { cloneSubDCage, subdivisionEdgeKey as key, type SubDCage } from "./subd";
import { orderedSubDBoundary } from "./subdFill";

type Edge = readonly [number, number];
type XY = [number, number];
type Result = {ok:true; cage:SubDCage; faceIds:number[]} | {ok:false; error:string};
const fail = (error:string) => ({ok:false as const,error});
const EPS = 1e-12; // coordinates are normalized by the loop radius
const PLANE_EPS = 1e-9;
const turn = (a:XY,b:XY,c:XY) => (b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0]);
const sign = (n:number) => n>EPS ? 1 : n< -EPS ? -1 : 0;
function intersects(a:XY,b:XY,c:XY,d:XY) {
  for (const k of [0,1] as const) {
    if (Math.max(a[k],b[k])+EPS < Math.min(c[k],d[k]) ||
        Math.max(c[k],d[k])+EPS < Math.min(a[k],b[k])) return false;
  }
  return sign(turn(a,b,c))*sign(turn(a,b,d))<=0 && sign(turn(c,d,a))*sign(turn(c,d,b))<=0;
}

function simple(p:XY[]) {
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
function triangulate(p:XY[], rim:number[]) {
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

/** Shared planar topology and coordinate frame for triangulation and fans. */
export function planarFillDomain(cage:SubDCage, edges:readonly Edge[]) {
  if (edges.length>2048) return fail("Planar Fill is limited to 2048 edges.");
  const loop=orderedSubDBoundary(cage,edges);
  if (!loop.ok) return loop;
  const rim=loop.face, origin=cage.vertices[rim[0]!]!;
  const offsets=rim.map(i=>subPt(cage.vertices[i]!,origin));
  const scale=Math.max(...offsets.map(lengthPt));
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
  if (!simple(points)) return fail("The boundary crosses, touches, doubles back or collapses.");
  const ids=new Map(rim.map((v,i)=>[v,i]));
  const boundary=new Set(edges.map(([a,b])=>key(a,b)));
  for (const f of cage.faces) {
    let checked=false;
    for (let j=0;j<f.length;j++) {
      const a=f[j]!, b=f[(j+1)%f.length]!;
      if (!ids.has(a) || !ids.has(b)) continue;
      if (!boundary.has(key(a,b))) return fail("The rim already has a control chord.");
      if (checked) continue;
      checked=true;
      // If the attached face is coplanar, it must lie on the outside of
      // the cap. Reject filling an outer perimeter over an existing patch.
      const face=f.map(v=>scalePt(subPt(cage.vertices[v]!,origin),1/scale));
      if (face.every(q=>Math.abs(dotPt(q,z))<=PLANE_EPS)) {
        const projected=face.map(project);
        const signed=projected.reduce((sum,v,k)=>sum+turn([0,0],v,projected[(k+1)%f.length]!),0);
        if (!(signed>EPS)) return fail("Fill would overlap an incident coplanar face.");
      }
    }
  }
  const lift = ([u,v]:XY):Pt => addPt(origin,
    addPt(scalePt(x,scale*u/dotPt(x,x)),scalePt(y,scale*v/dotPt(y,y))));
  const flatten = (p:Pt):XY => project(scalePt(subPt(p,origin),1/scale));
  return {ok:true as const,rim,points,lift,flatten};
}

/** Rhino 9 Fill / Triangulated subset: one explicitly selected simple
 * planar naked loop, no center point or changes to other boundary loops.
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/fill.htm */
export function fillSubDTriangulated(cage:SubDCage, edges:readonly Edge[]):Result {
  const domain=planarFillDomain(cage,edges);
  if (!domain.ok) return domain;
  const {points,rim}=domain;
  const faces=triangulate(points,rim);
  if (!faces) return fail("Cannot triangulate without collapsed faces or missing boundary vertices.");
  const out=cloneSubDCage(cage);
  const faceIds=faces.map(f=>out.faces.push(f)-1);
  return {ok:true,cage:out,faceIds};
}
