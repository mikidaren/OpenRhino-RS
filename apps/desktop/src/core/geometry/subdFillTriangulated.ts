import { EPS, PLANE_EPS, projectPlanarRing, simple, triangulate, turn } from "./planarRing";
import { addPt, dotPt, scalePt, subPt, type Pt } from "./math";
import { cloneSubDCage, subdivisionEdgeKey as key, type SubDCage } from "./subd";
import { orderedSubDBoundary } from "./subdFill";

type Edge = readonly [number, number];
type XY = [number, number];
type Result = {ok:true; cage:SubDCage; faceIds:number[]} | {ok:false; error:string};
const fail = (error:string) => ({ok:false as const,error});

/** Shared planar topology and coordinate frame for triangulation and fans. */
export function planarFillDomain(cage:SubDCage, edges:readonly Edge[]) {
  if (edges.length>2048) return fail("Planar Fill is limited to 2048 edges.");
  const loop=orderedSubDBoundary(cage,edges);
  if (!loop.ok) return loop;
  const rim=loop.face;
  const domain=projectPlanarRing(cage.vertices,rim);
  if (!domain.ok) return domain;
  const {origin,scale,x,y,z,project,points}=domain;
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
