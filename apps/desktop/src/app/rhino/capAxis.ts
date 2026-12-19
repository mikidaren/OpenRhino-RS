import { crossPt, dotPt, subPt, type Pt } from "../../core/geometry/math";
import { EPS, PLANE_EPS, projectPlanarRing, simple, triangulate } from "../../core/geometry/planarRing";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { axisBox } from "../../core/geometry/axisBox";
import { computeMeshStats } from "../../core/geometry/meshReadMetrics";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import type { TriMeshData } from "../../types/blueprint";

/** Certify one straight normal sweep of a simple polygon, not two unrelated
 * holes. Ring and side indices use the caller's exact-position topology;
 * distinct render vertices, normals and tessellation of the walls stay intact. */
function capStraightEnds(
  mesh: TriMeshData, points: Pt[], indices: number[], first: number[], second: number[],
): TriMeshData {
  const unsupported = () => Error("Two openings require matching axis-plane ends of one straight shell.");
  const n=first.length;
  if (n<3 || n!==second.length || points.length!==2*n || indices.length!==6*n) throw unsupported();

  const axis=[0,1,2].find(k=>points[first[0]][k]!==points[second[0]][k] &&
    first.every(i=>points[i][k]===points[first[0]][k]) &&
    second.every(i=>points[i][k]===points[second[0]][k]));
  if (axis===undefined) throw unsupported();
  // A geometric tolerance here could confuse neighboring authored knots.
  // Exact equality of both in-plane coordinates proves correspondence even
  // for arbitrarily close distinct knots; this release does not certify shear.
  const sameSample=(p:Pt,q:Pt)=>p[(axis+1)%3]===q[(axis+1)%3] && p[(axis+2)%3]===q[(axis+2)%3];
  const offset=second.findIndex(i=>sameSample(points[first[0]],points[i]));
  if (offset<0) throw unsupported();
  const opposite=first.map((_,i)=>second[(offset+n-i)%n]);
  const height=points[opposite[0]][axis]-points[first[0]][axis];
  if (first.some((id,i)=>!sameSample(points[id],points[opposite[i]]))) throw unsupported();
  const a=projectPlanarRing(points,first), b=projectPlanarRing(points,second);
  if (!a.ok || !b.ok || !(height*a.z[axis]<0) || !(height*b.z[axis]>0)) throw unsupported();

  // Every boundary segment must actually be bridged by exactly one of the two
  // possible complete wall quads. A matching pair of end shapes alone isn't proof.
  const triangle=(a:number,b:number,c:number)=>[a,b,c].sort((x,y)=>x-y).join(":");
  const walls=new Set<string>();
  for(let i=0;i<indices.length;i+=3) walls.add(triangle(indices[i],indices[i+1],indices[i+2]));
  if (walls.size!==2*n) throw unsupported();
  for(let i=0;i<n;i++){
    const j=(i+1)%n;
    const p=first[i],q=first[j],r=opposite[j],s=opposite[i];
    const throughR=[triangle(p,q,r),triangle(p,r,s)];
    const throughS=[triangle(p,q,s),triangle(q,r,s)];
    const pair=[throughR,throughS].find(candidate=>candidate.every(key=>walls.has(key)));
    if (!pair) throw unsupported();
    pair.forEach(key=>walls.delete(key));
  }
  if (walls.size || !simple(a.points) || !simple(b.points)) throw unsupported();

  const out={...mesh,positions:mesh.positions.slice(),normals:mesh.normals.slice(),indices:mesh.indices.slice()};
  let twiceArea=0;
  for (const [domain,ring] of [[a,first],[b,second]] as const){
    const base=out.positions.length;
    const faces=triangulate(domain.points,ring.map((_,i)=>base+i));
    if (!faces) throw unsupported();
    for(const id of ring){ out.positions.push([...points[id]]); out.normals.push([...domain.z]); }
    for(const face of faces) out.indices.push(...face);
    if (ring===first) {
      twiceArea=ring.reduce((sum,id,i)=>sum+dotPt(domain.z,crossPt(
        subPt(points[id],domain.origin),subPt(points[ring[(i+1)%n]],domain.origin)
      )),0);
    }
  }
  const expected=Math.abs(height)*twiceArea/2;
  const {volume}=computeMeshStats(out);
  if (!(expected>0 && Number.isFinite(expected) && Math.abs(volume-expected)<=expected*Math.max(64*EPS,8*PLANE_EPS)
      && canMeasureVolume(out,volume))) throw Error("Did not produce one outward closed shell.");
  return out;
}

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

// Keep the existing axis-box fast path. Use the final box certificate to
// prove all six complete axis rectangles and edge connectivity, not just the
// two rings' equal bounds. Do not move or weld any of the authored side mesh.
function capRectangularEnds(mesh:TriMeshData, first:Pt[], second:Pt[]):TriMeshData {
  const unsupported = () => Error("Two openings require matching opposite ends of one straight axis-aligned rectangular shell.");
  if (mesh.indices.length !== 24 || first.length !== 4 || second.length !== 4 ||
      new Set(mesh.indices).size !== mesh.positions.length) throw unsupported();
  const axis = [0,1,2].find(k=>first.every(p=>p[k]===first[0][k]) &&
    second.every(p=>p[k]===second[0][k]) && first[0][k]!==second[0][k]);
  if (axis === undefined) throw unsupported();

  const out={...mesh,positions:mesh.positions.slice(),indices:mesh.indices.slice(),normals:mesh.normals.slice()};
  for(const ring of [first,second]){
    const area = crossPt(subPt(ring[1],ring[0]),subPt(ring[2],ring[0]))[axis];
    if (!area || !Number.isFinite(area)) throw unsupported();
    const normal:Pt=[0,0,0]; normal[axis]=Math.sign(area);
    const start=out.positions.length;
    for(const p of ring){out.positions.push([...p]);out.normals.push([...normal]);}
    out.indices.push(start,start+1,start+2,start,start+2,start+3);
  }
  const box=axisBox(out);
  if(!box) throw unsupported();
  const expected=box.hi.reduce((volume,hi,i)=>volume*(hi-box.lo[i]),1);
  const {volume}=computeMeshStats(out);
  if(!(expected>0 && Number.isFinite(expected) && volume>0 && Math.abs(volume-expected)<=expected*1e-10))
    throw Error("Did not produce one outward closed rectangular shell.");
  return out;
}

export function capAxis(mesh:TriMeshData):TriMeshData {
  return stageAxisCap(mesh).mesh;
}

// Exact position keys support split triangle soup without moving side vertices.
export function stageAxisCap(mesh:TriMeshData):{mesh:TriMeshData; openings:1|2} {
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
  const readRing=()=>{
    const ring:number[]=[];
    const start=next.keys().next().value!;
    let v=start;
    while(next.has(v)) {
      ring.push(v);
      const w=next.get(v)!;
      next.delete(v);
      v=w;
    }
    if(v!==start) throw Error("Need a closed boundary.");
    return ring;
  };
  const ring=readRing(), ps=ring.map(i=>points[i]);
  if(next.size){
    const second=readRing();
    if(next.size) throw Error("Cap supports one planar opening or two matching ends of one straight shell.");
    try {
      return {mesh:capRectangularEnds(mesh,ps,second.map(i=>points[i])),openings:2};
    } catch {
      return {mesh:capStraightEnds(mesh,points,indices.map(i=>remap[i]),ring,second),openings:2};
    }
  }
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
  return {mesh:out,openings:1};
}

/** Stage ordinary Cap: an axis certificate always has priority. */
export function stageCapWithTranslatedFallback(mesh:TriMeshData) {
  try {
    return {...stageAxisCap(mesh),family:"axis" as const};
  } catch (legacyError) {
    try {
      const staged=stageTranslatedCap(mesh);
      if(!staged.tiltedEnds)throw legacyError;
      return {...staged,family:"translated" as const};
    } catch {
      // Existing unrecognised, partial and otherwise invalid meshes continue
      // to fail unchanged, with the same legacy reason as before.
      throw legacyError;
    }
  }
}

// Independent translated-ring certificate; never broadens the axis check.
const unsupported = () => Error("Requires one connected open shell with two exactly translated planar ends.");
const edgeKey=(a:number,b:number)=>a<b?`${a}:${b}`:`${b}:${a}`;
const triangleKey=(a:number,b:number,c:number)=>[a,b,c].sort((x,y)=>x-y).join(":");
const finitePoint=(p:Pt|undefined)=>p?.length===3&&p.every(Number.isFinite);

/** Recover only authored connectivity: exact duplicate render vertices can share
 * a topological ID; no coordinate is altered and a near miss stays a gap. */
function topology(mesh:TriMeshData) {
  const {positions,indices,normals}=mesh;
  if(indices.length<18 || indices.length%3 || indices.length>3072 ||
      positions.length!==normals.length || positions.length>indices.length ||
      mesh.vertexColors || mesh.heatmapMeta || mesh.bakeSource ||
      !normals.every(finitePoint)) throw unsupported();
  const points:Pt[]=[], pointIds=new Map<string,number>(), inputIds=new Set<number>();
  const remap=positions.map(p=>{
    if(!finitePoint(p))throw unsupported();
    const key=p.join(",");
    const old=pointIds.get(key);
    if(old!==undefined)return old;
    const index=points.length;
    points.push(p);pointIds.set(key,index);return index;
  });
  const edges=new Map<string,[number,number]|null>(), walls=new Set<string>();
  const welded=indices.map(index=>{
    if(!Number.isInteger(index)||index<0||index>=positions.length)throw unsupported();
    inputIds.add(index);return remap[index]!;
  });
  if(inputIds.size!==positions.length)throw unsupported();
  for(let i=0;i<welded.length;i+=3){
    const a=welded[i]!,b=welded[i+1]!,c=welded[i+2]!;
    const key=triangleKey(a,b,c);
    if(a===b||b===c||c===a||walls.has(key))throw unsupported();
    walls.add(key);
    for(const [from,to] of [[a,b],[b,c],[c,a]] as const){
      const edge=edgeKey(from,to), previous=edges.get(edge);
      if(previous===undefined)edges.set(edge,[from,to]);
      else if(previous?.[0]===to&&previous[1]===from)edges.set(edge,null);
      else throw unsupported();
    }
  }
  const next=new Map<number,number>(),incoming=new Set<number>();
  for(const edge of edges.values()){
    if(!edge)continue;
    const [to,from]=edge; // cap edges oppose the original side-wall winding
    if(next.has(from)||incoming.has(to))throw unsupported();
    next.set(from,to);incoming.add(to);
  }
  function ring(){
    const first=next.keys().next().value;
    if(first===undefined)throw unsupported();
    const out:number[]=[];
    let current=first;
    do {
      const following=next.get(current);
      if(following===undefined)throw unsupported();
      out.push(current);next.delete(current);current=following;
    } while(current!==first);
    if(out.length<3)throw unsupported();
    return out;
  }
  const a=ring(), b=ring();
  if(next.size||a.length!==b.length||points.length!==2*a.length||walls.size!==2*a.length)throw unsupported();
  return {points,a,b,walls,edges};
}

function bridges(walls:Set<string>, a:number[], b:number[]) {
  const remaining=new Set(walls);
  for(let i=0;i<a.length;i++){
    const j=(i+1)%a.length;
    const p=a[i]!,q=a[j]!,r=b[j]!,s=b[i]!;
    const alternatives=[
      [triangleKey(p,q,r),triangleKey(p,r,s)],
      [triangleKey(p,q,s),triangleKey(q,r,s)],
    ];
    const matching=alternatives.filter(pair=>pair.every(key=>remaining.has(key)));
    if(matching.length!==1)return false;
    for(const key of matching[0]!)remaining.delete(key);
  }
  return !remaining.size;
}

/** The current extruder authors each upper coordinate as p + delta (ordinary
 * IEEE-754). Replay that exact operation, not an epsilon distance or a weld.
 * Either ring may have been read first; choose one direction for all axes. */
function replayTranslation(points:Pt[], source:number[], target:number[]):Pt|undefined {
  const delta:Pt=[0,0,0];
  for(const k of [0,1,2] as const){
    const candidates=new Set(source.map((a,i)=>points[target[i]!]![k]-points[a]![k]));
    const match=[...candidates].find(value=>Number.isFinite(value)&&
      source.every((id,i)=>points[id]![k]+value===points[target[i]!]![k]));
    if(match===undefined)return;
    delta[k]=match;
  }
  return delta;
}

/** Pure staging; does not dispatch commands or write document state. Input
 * arrays and all authored side-wall normals, positions and faces stay untouched. */
export function stageTranslatedCap(mesh:TriMeshData):{mesh:TriMeshData;translation:Pt;openings:2;tiltedEnds:boolean} {
  const {points,a,b,walls,edges}=topology(mesh);
  const pa=projectPlanarRing(points,a), pb=projectPlanarRing(points,b);
  if(!pa.ok||!pb.ok||!simple(pa.points)||!simple(pb.points))throw unsupported();
  // Planarity for this narrow solver only allows arithmetic noise, not the
  // wider projectPlanarRing display tolerance. No projection overwrites a vertex.
  const planarAtRoundoff=(ring:number[],plane:typeof pa)=>
    ring.every(id=>Math.abs(dotPt(subPt(points[id]!,plane.origin),plane.z)/plane.scale)<=64*Number.EPSILON);
  if(!planarAtRoundoff(a,pa)||!planarAtRoundoff(b,pb))throw unsupported();
  let translation:Pt|undefined;
  for(let start=0;start<b.length;start++){
    if(!edges.has(edgeKey(a[0]!,b[start]!)))continue;
    const paired=a.map((_,i)=>b[(start+b.length-i)%b.length]!);
    if(!bridges(walls,a,paired))continue;
    const forward=replayTranslation(points,a,paired), reverse=replayTranslation(points,paired,a);
    const vector=forward??(reverse?.map(v=>-v) as Pt|undefined);
    if(!vector)continue;
    const clearance=Math.max(pa.scale,pb.scale)*EPS*64;
    if(!(dotPt(vector,pa.z)<-clearance&&dotPt(vector,pb.z)>clearance))continue;
    if(translation)throw unsupported(); // fail closed if topology allows competing correspondences
    translation=vector;
  }
  if(!translation)throw unsupported();
  const out={...mesh,positions:mesh.positions.slice(),indices:mesh.indices.slice(),normals:mesh.normals.slice()};
  for(const [ring,plane] of [[a,pa],[b,pb]] as const){
    const base=out.positions.length;
    const caps=triangulate(plane.points,ring.map((_,i)=>base+i));
    if(!caps)throw unsupported();
    for(const index of ring){out.positions.push([...points[index]!]);out.normals.push([...plane.z]);}
    for(const cap of caps)out.indices.push(...cap);
  }
  const area=a.reduce((sum,id,i)=>sum+dotPt(pa.z,crossPt(
    subPt(points[id]!,pa.origin),subPt(points[a[(i+1)%a.length]!]!,pa.origin)
  )),0)/2;
  const expected=area*Math.abs(dotPt(translation,pa.z));
  const {signedVolume}=triangleMetrics(out.positions,out.indices);
  if(!(expected>0&&Number.isFinite(expected)&&signedVolume>0&&
      Math.abs(signedVolume-expected)<=expected*8*PLANE_EPS&&canMeasureVolume(out,signedVolume)))
    throw Error("Cap did not certify one consistently oriented closed solid.");
  const isAxisPlane=(ring:number[])=>[0,1,2].some(k=>ring.every(id=>points[id]![k]===points[ring[0]!]![k]));
  return {mesh:out,translation,openings:2,tiltedEnds:!isAxisPlane(a)&&!isAxisPlane(b)};
}
