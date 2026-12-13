import type { TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";

/** Diagnostic repair for a small indexed axis-box CSG shell only.
 * Split long boundary edges opposite two reversed short edges. Never weld,
 * fill or move points. Not a proof that an arbitrary CSG operation is correct. */
export function conformBoxShell(mesh: TriMeshData): TriMeshData | null {
  const {positions:p,indices:t}=mesh;
  if (!p.length || p.length>64 || t.length>384 || t.length%3 || !t.length ||
      t.some(i=>!Number.isInteger(i)||!p[i]) || new Set(t).size!==p.length ||
      new Set(p.map(v=>v.join(","))).size!==p.length) return null;
  // Accept only a bounded exact dyadic lattice (no rounding). Cross products
  // and the sum over <=128 triangles are exact integers below 2^53.
  const q=p.map(v=>v.map(x=>x*1024));
  if(q.some(v=>v.length!==3||v.some(x=>!Number.isInteger(x)||Math.abs(x)>2**20))) return null;
  const axes=[0,1,2];
  const lo=axes.map(k=>Math.min(...q.map(v=>v[k]!)));
  const hi=axes.map(k=>Math.max(...q.map(v=>v[k]!)));
  if(lo.some((x,k)=>x===hi[k])) return null;
  const areas=[0,0,0,0,0,0];
  const directed=new Set<number>();
  const edge=(a:number,b:number)=>64*a+b;
  for(let i=0;i<t.length;i+=3){
    const face=t.slice(i,i+3);
    const [a,b,c]=face.map(j=>q[j]!) as [number[],number[],number[]];
    const k=axes.find(j=>a[j]===b[j] && a[j]===c[j] && (a[j]===lo[j]||a[j]===hi[j]));
    if(k===undefined) return null;
    const u=(k+1)%3,v=(k+2)%3,high=a[k]===hi[k];
    const twiceArea=((b[u]!-a[u]!)*(c[v]!-a[v]!)-(b[v]!-a[v]!)*(c[u]!-a[u]!))*(high?1:-1);
    if(twiceArea<=0) return null;
    const side=k*2+Number(high);
    areas[side]=areas[side]!+twiceArea;
    for(let n=0;n<3;n++){
      const key=edge(face[n]!,face[(n+1)%3]!);
      if(directed.has(key)) return null;
      directed.add(key);
    }
  }
  // Every triangle lies on a supporting plane and faces out. Once closed,
  // multiplicity on each face is constant (internal edges cancel). Area
  // equality forces multiplicity one: no overlap or missing patch.
  if(areas.some((area,s)=>{
    const u=(Math.floor(s/2)+1)%3,v=(u+1)%3;
    return area!==2*(hi[u]!-lo[u]!)*(hi[v]!-lo[v]!);
  })) return null;

  const indices=t.slice();
  for(const key of directed){
    const a=Math.floor(key/64),b=key%64;
    if(directed.has(edge(b,a))) continue;
    const diff=axes.filter(k=>q[a]![k]!==q[b]![k]);
    if(diff.length!==1) continue;
    const k=diff[0]!;
    const mids=q.flatMap((v,m)=>directed.has(edge(b,m)) && directed.has(edge(m,a))
      && !directed.has(edge(m,b)) && !directed.has(edge(a,m))
      && axes.every(j=>j===k || v[j]===q[a]![j])
      && (v[k]!-q[a]![k]!)*(v[k]!-q[b]![k]!)<0 ? [m]:[]);
    if(!mids.length) continue;
    if(mids.length!==1) return null;
    const i=indices.findIndex((x,j)=>x===a && indices[j-j%3+(j+1)%3]===b);
    if(i<0) return null;
    const start=i-i%3,c=indices[start+(i+2)%3]!,m=mids[0]!;
    indices.splice(start,3,a,m,c,m,b,c);
  }
  if(indices.length===t.length) return null;
  const out={...mesh,indices};
  return hasClosedTriangleShell(out)?out:null;
}
