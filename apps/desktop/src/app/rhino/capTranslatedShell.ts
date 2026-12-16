import { crossPt, dotPt, subPt, type Pt } from "../../core/geometry/math";
import { EPS, PLANE_EPS, projectPlanarRing, simple, triangulate } from "../../core/geometry/planarRing";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import type { TriMeshData } from "../../types/blueprint";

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
