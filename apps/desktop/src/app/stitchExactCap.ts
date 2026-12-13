import { pairExactSubDLoops } from "./subDExactLoop";
import { subdCageToMesh, subdivisionEdgeKey as key, type SubDCage } from "../core/geometry/subd";
import { crossPt, dotPt, lengthPt, subPt } from "../core/geometry/math";
import type { TriMeshData } from "../types/blueprint";

type Edge = readonly [number,number];
type Source = { cage: SubDCage; mesh: TriMeshData };

function rim({ cage, mesh }: Source, anchor: Edge) {
  const counts=new Map<string,{edge:Edge; count:number}>();
  for (const face of cage.faces) face.forEach((a,i)=>{
    const b=face[(i+1)%face.length]!, k=key(a,b);
    const value=counts.get(k);
    if (value) value.count++;
    else counts.set(k,{edge:[a,b], count:1});
  });
  const rest=Array.from(counts.values()).filter(e=>e.count===1 && key(...e.edge)!==key(...anchor)).map(e=>e.edge);
  return {cage,mesh,first:anchor,rest};
}

/** ExactLoop is intentionally limited to a planar single-face lid on B.
 * Do not snap or move A. Subdivision can change appearance after the join. */
export function stitchExactCap(raw:string, a:Source, b:Source) {
  const hit=/^Mode=ExactLoop\s+SeamA=(\d+):(\d+)\s+SeamB=(\d+):(\d+)$/i.exec(raw.trim().replace(/\s*=\s*/g,"="));
  if (!hit) throw Error("Use Stitch Mode=ExactLoop SeamA=i:j SeamB=k:l (zero-based control vertex IDs).");
  if (b.cage.faces.length!==1 || b.cage.faces[0]!.length!==b.cage.vertices.length)
    throw Error("Select the open shell first, then one planar single-face cap.");
  const A=a.cage;
  const corners=A.faces.reduce((n,f)=>n+f.length,0)+b.cage.vertices.length;
  if (!Number.isInteger(A.level) || A.level<0 || A.level>4 || A.vertices.length>65536 ||
      corners*4**Math.max(0,(A.smooth?A.level:0)-1)>65536)
    throw Error("ExactLoop: reduce control count or level.");
  const pairs=pairExactSubDLoops(rim(a,[Number(hit[1]),Number(hit[2])]),rim(b,[Number(hit[3]),Number(hit[4])]));
  const index=new Map(pairs.map(([u,v])=>[v,u]));
  const face=b.cage.faces[0]!.map(v=>index.get(v)!);
  const seam=new Set(face);
  const [p,q,r]=face.map(i=>A.vertices[i]!);
  const n=crossPt(subPt(q!,p!),subPt(r!,p!));
  // Avoid an internal lid or inverted orientation. Does not certify solids.
  if (A.vertices.some((v,i)=>!seam.has(i) && !(dotPt(subPt(v,p!),n)<-1e-9*lengthPt(n))))
    throw Error("Cap must face outwards, with all other controls strictly behind it.");
  for (const {cage,mesh} of [a,b]) {
    const live=subdCageToMesh(cage,mesh.id);
    if (live.positions.length!==mesh.positions.length || live.indices.length!==mesh.indices.length ||
        live.indices.some((v,i)=>v!==mesh.indices[i]) ||
        live.positions.some((v,i)=>!(lengthPt(subPt(v,mesh.positions[i]!))<=1e-9)))
      throw Error("Stale SubD display: RefreshSubD and inspect before stitching.");
  }
  const cage={...A,faces:[...A.faces,face]};
  return {cage,mesh:{...a.mesh,...subdCageToMesh(cage,a.mesh.id)},count:pairs.length};
}
