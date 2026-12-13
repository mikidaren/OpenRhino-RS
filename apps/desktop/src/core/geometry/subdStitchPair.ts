import { cloneSubDCage, subdivisionEdgeKey as key, type SubDCage } from "./subd";
import { readSoftCreases } from "./subdSoftCrease";
import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";
import type { TriMeshData } from "../../types/blueprint";

type Edge = [number,number];
type Side = { cage: SubDCage; edge: Edge; mesh?:TriMeshData };

function checkAppearance(a:Side,b:Side) {
  const x=a.mesh, y=b.mesh;
  const match=(p:SubDCage|TriMeshData,q:SubDCage|TriMeshData)=>
    p.layer===q.layer && p.color.every((v,i)=>v===q.color[i]) &&
    ["materialId","opacity","roughness","metalness"].every(k=>Reflect.get(p,k)===Reflect.get(q,k));
  if (!match(a.cage,b.cage) || a.cage.smooth!==b.cage.smooth || a.cage.level!==b.cage.level ||
      (x || y) && (!x || !y || !match(x,y) || [x,y].some(m=>m.vertexColors?.length || m.heatmapMeta ||
          m.bakeSource || m.layer!==a.cage.layer || m.color.some((v,i)=>v!==a.cage.color[i]))))
    throw Error("Use matching layers, materials and display settings without vertex data or bake links.");
}

/** Validate a single, coherent face fan at each stitch endpoint, not only edge incidence. */
function orientedBoundary(c:SubDCage,[u,v]:Edge):Edge {
  const oriented = new Map<string,Edge>();
  const doubles = new Set<string>();
  const valid=(i:number)=>Number.isInteger(i) && i>=0 && i<c.vertices.length;
  if (!valid(u)||!valid(v)||u===v||c.vertices.some(p=>p.length!==3||!p.every(Number.isFinite)))
    throw Error("Invalid control geometry.");
  for(const f of c.faces) {
    if(f.length<3 || !f.every(valid) || new Set(f).size!==f.length) throw Error("Invalid control face.");
    f.forEach((a,i)=>{
      const b=f[(i+1)%f.length]!, k=key(a,b), prior=oriented.get(k);
      if (!prior) oriented.set(k,[a,b]);
      else if (prior[0]===a || doubles.has(k)) throw Error("Non-manifold or inconsistently oriented edge.");
      else doubles.add(k);
    });
  }
  if(c.creases?.some(([a,b])=>!oriented.has(key(a,b))) ||
     (c.softCreases && !readSoftCreases(c.softCreases,c.faces,c.creases??[]))) throw Error("Invalid crease data.");
  const k=key(u,v), pair=oriented.get(k);
  if(!pair || doubles.has(k)) throw Error("Pick a naked edge on each SubD.");
  for (const vertex of pair) {
    const links=new Map<number,number>();
    for(const f of c.faces) {
      const i=f.indexOf(vertex);
      if(i>=0)links.set(f[(i+f.length-1)%f.length]!,f[(i+1)%f.length]!);
    }
    const incoming=new Set(links.values());
    const starts=[...links.keys()].filter(x=>!incoming.has(x));
    let cursor=starts[0]!;
    while(links.has(cursor)){const next=links.get(cursor)!;links.delete(cursor);cursor=next;}
    if(starts.length!==1 || links.size)throw Error("Non-manifold boundary vertex.");
  }
  return pair;
}

function checkCorners(src:SubDCage, mapped:Pt[], seam:Edge) {
  for(const f of src.faces) if(f.some(i=>seam.includes(i))) {
    for(let i=0;i<f.length;i++){
      const corner=(v:Pt[])=>{
        const p=v[f[i]!]!;
        return crossPt(subPt(v[f[(i+1)%f.length]!]!,p),subPt(v[f[(i+f.length-1)%f.length]!]!,p));
      };
      const n=corner(src.vertices), next=corner(mapped);
      if(!next.every(Number.isFinite)||!(dotPt(n,next)>1e-10*dotPt(n,n))) throw Error("Stitch would collapse or invert a face.");
    }
  }
}

/** One naked pair between distinct objects. No proximity weld of unrelated vertices. */
export function stitchSubDPair(a:Side,b:Side,location:string) {
  if(a.cage===b.cage || !["first","average","second"].includes(location))throw Error("Use Average, First or Second on two SubDs.");
  checkAppearance(a,b);
  const A=a.cage,B=b.cage,[i,j]=orientedBoundary(A,a.edge),[l,k]=orientedBoundary(B,b.edge);
  const gap=(x:number,y:number)=>lengthPt(subPt(A.vertices[x]!,B.vertices[y]!));
  if(!(gap(i,k)+gap(j,l)<gap(i,l)+gap(j,k))) throw Error("Ambiguous or incompatible edge directions. Check face winding.");
  const out={...A,...cloneSubDCage(A)};
  const join=(p:Pt,q:Pt):Pt=>location==="first"?[...p]:location==="second"?[...q]:addPt(scalePt(p,.5),scalePt(q,.5));
  out.vertices[i]=join(A.vertices[i]!,B.vertices[k]!);
  out.vertices[j]=join(A.vertices[j]!,B.vertices[l]!);
  const ids=B.vertices.map((p,x)=>x===k?i:x===l?j:out.vertices.push([...p])-1);
  checkCorners(A,out.vertices,[i,j]);
  checkCorners(B,ids.map(id=>out.vertices[id]!),[k,l]);
  for(const face of B.faces)out.faces.push(face.map(x=>ids[x]!));
  const hard=new Map<string,Edge>();
  for(const edge of out.creases??[])hard.set(key(...edge),edge);
  for(const [x,y] of B.creases??[])hard.set(key(ids[x]!,ids[y]!),[ids[x]!,ids[y]!]);
  if(hard.size)out.creases=[...hard.values()];
  for(const [x,y,p,q] of B.softCreases??[]) (out.softCreases??=[]).push([ids[x]!,ids[y]!,p,q]);
  return out;
}
