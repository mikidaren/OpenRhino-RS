import type {TriMeshData} from "../../types/blueprint";
import type {SubDCage} from "../../core/geometry/subd";
import {classifySubDEdges} from "../../core/geometry/subdEdgeTypes";
import {seamCurves} from "../../core/geometry/subdSeams";

type Owner={mesh:TriMeshData;cage:SubDCage};
const eps=1e-8; // model metres, not a fabrication tolerance

/** Open displayPanels has one ordered upper row, then the corresponding feet. */
function isPanelStrip({cage:c}:Owner){
  const n=c.faces.length+1;
  if(c.smooth || c.level!==0 || n<2 || n>4097 || c.vertices.length!==2*n) return false;
  if(!c.faces.every((f,i)=>f.length===4 && f[0]===i && f[1]===i+1 && f[2]===n+i+1 && f[3]===n+i)) return false;
  for(let i=0;i<n;i++){
    const [x,y,z]=c.vertices[i], [u,v,w]=c.vertices[i+n];
    if(!(Math.hypot(x-u,y-v)<=eps && z>w && Math.abs(w-c.vertices[n][2])<=eps)) return false;
    if(i && !(Math.hypot(x-c.vertices[i-1][0],y-c.vertices[i-1][1])>eps)) return false;
  }
  return true;
}

/** Geometry comparison only, never a link. Refuse ambiguous XY rather than
 * choosing the nearest elevation (which could be the very error under test). */
export function checkSubDCurtain(pair:Owner[], zh:boolean){
  const invalid=():never=>{throw Error(zh?"请只选一个屋面和一片开链 Panels 幕墙。":"Select one roof and one open Panels curtain.");};
  const mismatch=():never=>{throw Error(zh?"无法唯一匹配墙头与屋面裸边的 XY 采样，未判定高差。":"No unique XY station match on the naked boundary. Height difference unknown.");};
  if(pair.length!==2 || pair[0].mesh.id===pair[1].mesh.id) return invalid();
  const walls=pair.filter(isPanelStrip);
  if(walls.length!==1) return invalid();
  const wall=walls[0], roof=pair[0]===wall?pair[1]:pair[0];
  const {cage,mesh}=roof;
  const level=cage.smooth?cage.level:0, step=2**level;
  const count=wall.cage.faces.length;
  if(!Number.isInteger(level)||level<0||level>4||cage.vertices.length>65536||
     cage.faces.reduce((n,f)=>n+f.length,0)*4**Math.max(0,level-1)>65536)
    throw Error(zh?"超出检查规模。":"Roof exceeds check budget.");
  if(count%step) return mismatch();
  const report=classifySubDEdges([mesh.id],new Map([[mesh.id,cage]]));
  if(!report.ok) return invalid();
  const edges=report.edges.filter(e=>e.type==="Boundary").map(e=>e.vertices);
  if(edges.length*step>8192) throw Error(zh?"边界采样过多。":"Boundary exceeds sample budget.");
  const rows=seamCurves(cage,edges,{meshId:mesh.id,mesh,zh});
  // Check the independently serialized panel display before trusting its head.
  seamCurves(wall.cage,undefined,{meshId:wall.mesh.id,mesh:wall.mesh,zh});
  const head=wall.cage.vertices;
  const at=(p:{x:number;y:number},i:number)=>Math.hypot(p.x-head[i][0],p.y-head[i][1])<=eps;
  const starts=new Set<number>(), outgoing=new Map<number, {end:number;row:number;reverse:boolean}[]>();
  edges.forEach(([a,b],row)=>{
    for(const [start,end] of [[a,b],[b,a]]){
      const reverse=start===b;
      if(at(rows[row].points[reverse?step:0],0)) starts.add(start);
      const arcs=outgoing.get(start)??[];
      arcs.push({end,row,reverse});
      outgoing.set(start,arcs);
    }
  });
  // A manifold boundary has two directions at each vertex. Walk once, never
  // restart from each station or substitute a different disconnected edge.
  if(starts.size!==1) return mismatch();
  let cursor=[...starts][0];
  const seen=new Set([cursor]), gaps:number[]=[];
  for(let i=0;i<count;i+=step){
    const matches=(outgoing.get(cursor)??[]).filter(({end,row,reverse})=>
      !seen.has(end) && rows[row].points.every((p,j)=>at(p,i+(reverse?step-j:j))));
    if(matches.length!==1) return mismatch();
    const {end,row,reverse}=matches[0];
    for(let j=0;j<=step;j++) gaps[i+j]=Math.abs(rows[row].points[reverse?step-j:j].z-head[i+j][2]);
    seen.add(end); cursor=end;
  }
  const max=Math.max(...gaps);
  if(!Number.isFinite(max)) return mismatch();
  const panels:number[]=[];
  for(let i=0;i<count;i++) if(Math.max(gaps[i],gaps[i+1])>eps) panels.push(i+1);
  return {count,max,panels};
}

export function panelRanges(panels:number[]){
  const ranges:string[]=[];
  for(let i=0;i<panels.length;i++){
    const start=panels[i];
    while(panels[i+1]===panels[i]+1) i++;
    ranges.push(start===panels[i]?String(start):start+"–"+panels[i]);
  }
  return ranges.slice(0,8).join(", ")+(ranges.length>8?", …":"");
}
