import { proveFacadeThroughOpening } from "./facadeThroughEvidence";
import type { TriMeshData } from "../types/blueprint";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { addEdge,addQuad } from "../core/geometry/meshBuilders";
import { triangleMetrics } from "../core/geometry/triangleMetrics";
import type { Pt } from "./types";

export const facadeLayer = /^TOMO_FACADE_V1_([A-Z0-9]{1,20})_(PLAN_X|PLAN_Y|ELEV|DATUM|AP_PLAN|AP_ELEV)$/;
const EPS=1e-5; // 0.01 mm maximum mismatch between registered sources.
const MAX_OPENINGS=12;
type Pair=[number,number];
type Rect=[number,number,number,number]; // longitudinal min, datum min, longitudinal max, datum max
type FacadeBandSpec={axis:"X"|"Y";u:Pair;depth:Pair;z:Pair;holes:Rect[]};
type Source = {world:readonly Pt[];evidence:{entityId:string;layer:string;originOffsetMetres:readonly number[]}};
type Invalid = "source" | "wall-span" | "datums" | "openings";
const fail=(reason:Invalid)=>({ok:false as const,reason});
const near=(a:number,b:number)=>Math.abs(a-b)<=EPS;
const span=(a:number,b:number)=>b-a>EPS && Math.fround(a)<Math.fround(b);
const rect=(world:readonly Pt[])=>{
  if(world.length!==5 || world[4]!.some((v,i)=>v!==world[0]![i])) return null;
  const ring=world.slice(0,4);
  if(ring.some(p=>!p.every(Number.isFinite) || p[2]!==ring[0]![2])) return null;
  const xs=[...new Set(ring.map(p=>p[0]))].sort((a,b)=>a-b);
  const ys=[...new Set(ring.map(p=>p[1]))].sort((a,b)=>a-b);
  if(xs.length!==2 || ys.length!==2 || !span(xs[0]!,xs[1]!) || !span(ys[0]!,ys[1]!) ||
     new Set(ring.map(p=>p.join(","))).size!==4 ||
     ring.some((a,i)=>{ const b=ring[(i+1)%4]!;return (a[0]===b[0])===(a[1]===b[1]); })) return null;
  return {x:xs as Pair,y:ys as Pair,z:ring[0]![2]};
};

/** Registered DXF bridge contract, not arbitrary sheet recognition. Layer
 * names only declare roles. Source geometry must match in registered metres.
 * ELEV and AP_ELEV use drawing XY = (longitudinal, world Z), at (0) source Z.
 * DATUM is a rectangle whose Y edges reference a reviewed section band.
 * A valid band clips geometry to shown datums; it says nothing about hidden
 * wall extents or local structure behind a facade line. */
export function facadeBandFromDrawing<S extends Source>(sources:readonly S[],selectedId:string){
  const target=sources.find(source=>source.evidence.entityId===selectedId);
  const tag=target && facadeLayer.exec(target.evidence.layer);
  if(!tag || !(tag[2]==="PLAN_X" || tag[2]==="PLAN_Y")) return fail("source");
  const axis=tag[2]==="PLAN_X" ? "X" : "Y";
  const byRole=(role:string)=>sources.filter(s=>s.evidence.layer===`TOMO_FACADE_V1_${tag[1]}_${role}`);
  const supporting=sources.filter(s=>facadeLayer.exec(s.evidence.layer)?.[1]===tag[1]);
  if(supporting.some(s=>s.evidence.originOffsetMetres.some(v=>v!==0)) ||
    byRole("PLAN_X").length+byRole("PLAN_Y").length!==1) return fail("source");
  const e=byRole("ELEV"), d=byRole("DATUM"), aPlan=byRole("AP_PLAN"), aElev=byRole("AP_ELEV");
  if(e.length!==1 || d.length!==1) return fail("source");
  const plan=rect(target!.world), elevation=rect(e[0]!.world), datum=rect(d[0]!.world);
  if(!plan || !elevation || !datum || elevation.z!==0 || datum.z!==0) return fail("source");
  const {x,y}=plan, u=axis==="X"?x:y,depth=axis==="X"?y:x,z=datum.y;
  const thickness=depth[1]-depth[0];
  if(!u.every((v,i)=>near(v,elevation.x[i]!)) || thickness>=u[1]-u[0]) return fail("wall-span");
  if(!near(plan.z,z[0]) || !z.every((v,i)=>near(v,elevation.y[i]!)) || thickness>=z[1]-z[0]) return fail("datums");
  if(!aPlan.length || aPlan.length!==aElev.length || aPlan.length>MAX_OPENINGS) return fail("openings");
  const planWindows=aPlan.map(s=>rect(s.world));
  if(planWindows.some(s=>{
    if(!s || !near(s.z,z[0])) return true;
    const dp=axis==="X" ? s.y : s.x;
    return dp[0]<depth[0]-EPS || dp[1]>depth[1]+EPS;
  })) return fail("openings");
  const used=new Set<number>(),holes:Rect[]=[];
  for(const src of aElev){
    const ap=rect(src.world);
    if(!ap || ap.z!==0 || !span(u[0],ap.x[0]) || !span(ap.x[1],u[1]) ||
        !span(z[0],ap.y[0]) || !span(ap.y[1],z[1])) return fail("openings");
    const hits=planWindows.map((w,i)=>({p:axis==="X"?w!.x:w!.y,i}))
      .filter(({p})=>p.every((v,i)=>near(v,ap.x[i]!)));
    if(hits.length!==1 || used.has(hits[0]!.i)) return fail("openings");
    const [left,right]=ap.x,[sill,head]=ap.y;
    // At this point the plan and elevation already identify this opening.
    // A matching projected width alone cannot justify cutting through the host.
    const cover=planWindows[hits[0]!.i]!;
    const registration={axis,reference:tag[1]!,units:"m",unitsDeclared:true} as const;
    const proof=proveFacadeThroughOpening(
      {...registration,wallDepth:depth,openingRun:ap.x,openingZ:ap.y},
      {...registration,kind:"plan-void",depth:axis==="X"?cover.y:cover.x,openingRun:axis==="X"?cover.x:cover.y},
    );
    if(!proof.ok) return fail("openings");

    if(holes.some(([l,s,r,h])=>right>=l-EPS && left<=r+EPS && head>=s-EPS && sill<=h+EPS))
      return fail("openings");
    used.add(hits[0]!.i);
    holes.push([left,sill,right,head]);
  }
  const spec:FacadeBandSpec={axis,u,depth,z,holes};
  return {ok:true as const,spec,supporting};
}

/** Tessellate one watertight CSG-free wall band with true through-openings.
 * Emit the boundary of a 2D cell grid extruded along the plan depth axis,
 * sharing all jamb/sill/head subdivisions so no T-junctions can survive. */
export function facadeBandMesh(spec:FacadeBandSpec,layer:string):TriMeshData|null {
  const {axis,u,depth,z,holes}=spec;
  const cuts=(values:number[])=>[...new Set(values)].sort((a,b)=>a-b);
  const uu=cuts([...u,...holes.flatMap(h=>[h[0],h[2]])]);
  const zz=cuts([...z,...holes.flatMap(h=>[h[1],h[3]])]);
  if(![uu,zz,depth].every(a=>a.every((v,i)=>Number.isFinite(v) && (i===0 || span(a[i-1]!,v))))) return null;
  const keep=(i:number,j:number)=>i>=0 && i<uu.length-1 && j>=0 && j<zz.length-1 &&
    !holes.some(([l,b,r,t])=>
      uu[i]!>=l && uu[i+1]!<=r && zz[j]!>=b && zz[j+1]!<=t);
  const v=(t:number,s:number,h:number):Pt=>axis==="Y"?[t,s,h]:[s,t,h];
  const mesh:TriMeshData={id:"",layer,name:"Registered DXF band study - origins not authenticated",
    color:[199,191,175],positions:[],normals:[],indices:[],edges:[]};
  const quad=(a:Pt,b:Pt,c:Pt,d:Pt)=>axis==="Y" ? addQuad(mesh,a,b,c,d) : addQuad(mesh,a,d,c,b);
  const [l,r]=depth;
  for(let i=0;i<uu.length-1;i++) for(let j=0;j<zz.length-1;j++) {
    if(!keep(i,j)) continue;
    const y=uu[i]!,Y=uu[i+1]!,z=zz[j]!,Z=zz[j+1]!;
    const a=v(l,y,z),b=v(l,y,Z),c=v(l,Y,Z),d=v(l,Y,z);
    const A=v(r,y,z),B=v(r,y,Z),C=v(r,Y,Z),D=v(r,Y,z);
    quad(a,b,c,d); quad(A,D,C,B);
    if(!keep(i-1,j)) quad(a,A,B,b);
    if(!keep(i+1,j)) quad(d,c,C,D);
    if(!keep(i,j-1)) quad(a,d,D,A);
    if(!keep(i,j+1)) quad(b,B,C,c);
  }
  // Show only physical boundary/jamb/sill edges, not construction grid lines.
  for(const [left,lower,right,upper] of [[u[0],z[0],u[1],z[1]],...holes] as Rect[]){
    const ring=[[left,lower],[right,lower],[right,upper],[left,upper]] as Pair[];
    for(const t of depth) for(let i=0;i<4;i++){
      addEdge(mesh,v(t,...ring[i]!),v(t,...ring[(i+1)%4]!));
    }
    for(const p of ring) addEdge(mesh,v(l,...p),v(r,...p));
  }
  const expected=((u[1]-u[0])*(z[1]-z[0])-holes.reduce((s,[l,b,r,t])=>s+(r-l)*(t-b),0))*(r-l);
  const actual=triangleMetrics(mesh.positions,mesh.indices).signedVolume;
  return expected>0 && Math.abs(actual-expected)<=expected*1e-9 && hasClosedTriangleShell(mesh) ? mesh : null;
}
