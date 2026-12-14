import { crossPt, subPt, type Pt } from "../../core/geometry/math";
import { computeMeshStats } from "../../core/geometry/localOps";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import type { TriMeshData } from "../../types/blueprint";

// An orthogonal L has five equal quarter turns and one opposite turn.
// The reflex vertex and its opposite corner span the kernel rectangle.
// Its midpoint sees every boundary edge, even on thin asymmetric arms.
// Keep collinear Split samples in the fan, not in the corner count.
function lFan(ps:Pt[], axis:number) {
  const x=(axis+1)%3, y=(axis+2)%3;
  const corners:{p:Pt;turn:number}[]=[];
  for(let i=0;i<ps.length;i++){
    const p=ps[i], prev=ps[(i+ps.length-1)%ps.length], next=ps[(i+1)%ps.length];
    if(p[x]!==next[x] && p[y]!==next[y]) return;
    const a=subPt(p,prev), b=subPt(next,p);
    const turn=Math.sign(crossPt(a,b)[axis]);
    if(turn===0){
      if(!(a[x]*b[x]+a[y]*b[y]>0)) throw Error("Reversed boundary edge.");
    } else corners.push({p,turn});
  }
  if(corners.length!==6) return;
  const winding=corners.reduce((sum,c)=>sum+c.turn,0);
  if(Math.abs(winding)!==4) throw Error("Invalid L boundary.");
  const sign=Math.sign(winding);
  const i=corners.findIndex(c=>c.turn===-sign);
  const a=corners[i].p, b=corners[(i+3)%6].p;
  const center:Pt=[...a];
  for(const k of [x,y]) center[k]=a[k]+(b[k]-a[k])/2;
  return {center,sign};
}

// Deliberately only one convex or orthogonal L opening. Exact position keys
// support split triangle soup without moving vertices or welding nearby seams.
export function capAxis(mesh:TriMeshData):TriMeshData {
  const {positions,indices,normals}=mesh;
  if(!indices.length || indices.length%3 || indices.length>300000 || positions.length>300000 ||
    positions.length!==normals.length || mesh.vertexColors || mesh.heatmapMeta || mesh.bakeSource)
    throw Error("Requires a plain indexed mesh with normals.");
  if(normals.some(n=>n.length!==3 || !n.every(Number.isFinite))) throw Error("Invalid normals.");
  const points:Pt[]=[], ids=new Map<string,number>();
  const remap=positions.map(p=>{
    if(p.length!==3||!p.every(Number.isFinite)) throw Error("Invalid point.");
    const key=p.join(",");
    if(!ids.has(key)){ ids.set(key,points.length); points.push(p); }
    return ids.get(key)!;
  });
  const directed=new Set<string>();
  const open=new Map<string,[number,number]>();
  for(let k=0;k<indices.length;k+=3){
    for(let j=0;j<3;j++){
      const a=remap[indices[k+j]], b=remap[indices[k+(j+1)%3]];
      const key=a+":"+b;
      if(a===undefined || b===undefined || a===b || directed.has(key)) throw Error("Invalid or repeated directed edge.");
      directed.add(key);
      if(!open.delete(b+":"+a)) open.set(key,[b,a]);
    }
  }
  if(open.size<3||open.size>512) throw Error("Need one opening with 3–512 edges.");
  const next=new Map(open.values());
  if(next.size!==open.size) throw Error("Branched opening.");
  const ring:number[]=[];
  let v=next.keys().next().value!;
  const start=v;
  while(next.has(v)) {
    ring.push(v);
    const w=next.get(v)!;
    next.delete(v);
    v=w;
  }
  if(v!==start || next.size) throw Error("Need one closed boundary only.");
  const ps=ring.map(i=>points[i]);
  const axis=[0,1,2].find(k=>ps.every(p=>p[k]===ps[0][k]));
  if(axis===undefined) throw Error("Boundary must lie on a single axis plane.");
  const elbow=lFan(ps,axis);
  const center:Pt=elbow?.center ?? [0,0,0];
  if(!elbow) for(const p of ps) for(let k=0;k<3;k++) center[k]+=p[k]/ps.length;
  center[axis]=ps[0][axis];
  const sign=elbow?.sign ?? Math.sign(crossPt(subPt(ps[1],ps[0]),subPt(center,ps[0]))[axis]);
  const boundary=new Set(ring);
  if(!sign || points.some((p,i)=>!boundary.has(i)&&sign*(p[axis]-center[axis])>=-1e-9))
    throw Error("Require outward winding with the shell strictly behind the opening.");
  for(let i=0;i<indices.length;i+=3) {
    if([0,1,2].every(j=>boundary.has(remap[indices[i+j]]))) throw Error("Coplanar face.");
  }
  const normal:Pt=[0,0,0]; normal[axis]=sign;
  const out={...mesh,positions:positions.slice(),indices:indices.slice(),normals:normals.slice()};
  const base=positions.length;
  out.positions.push(center);
  out.normals.push(normal);
  for(let i=0;i<ps.length;i++){
    const a=ps[i], b=ps[(i+1)%ps.length], d=subPt(b,a);
    const side=(p:Pt)=>sign*crossPt(d,subPt(p,a))[axis];
    if(!(side(center)>1e-9*Math.hypot(...d)) || (!elbow && ps.some(p=>!(side(p)>=0))))
      throw Error("Require a convex or orthogonal L-shaped boundary with clearance.");
    out.positions.push([...a]);
    out.normals.push([...normal]);
    out.indices.push(base,base+1+i,base+1+(i+1)%ps.length);
  }
  const {volume}=computeMeshStats(out);
  if(!(volume>0) || !canMeasureVolume(out,volume)) throw Error("Did not produce one oriented closed shell.");
  return out;
}
