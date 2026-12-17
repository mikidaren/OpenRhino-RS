import { hasClosedSubDCage } from "./subDClosure";
import { subdivisionEdgeKey as key, type SubDCage } from "../core/geometry/subdKey";
import { crossPt, dotPt, lengthPt, subPt, type Pt } from "../core/geometry/math";
import type { TriMeshData } from "../types/blueprint";

type Edge = readonly [number,number];
type Side = {
  cage: SubDCage;
  mesh: TriMeshData;
  /** Explicit seam edge, never inferred from sorted or unordered selection. */
  first: Edge;
  rest: readonly Edge[];
};
const EPS = 1e-9; // Model metres, same as the existing SubD boundary trace check.
const fail = (reason: string): never => { throw new Error(reason); };

function ring({cage,mesh,first,rest}: Side): number[] {
  if (!mesh.id || mesh.layer !== cage.layer || !mesh.color.every((v,i)=>v===cage.color[i]) ||
      cage.creases?.length || cage.softCreases?.length || mesh.vertexColors?.length ||
      mesh.bakeSource || mesh.heatmapMeta || Reflect.get(mesh,"vertex_colors")?.length ||
      Reflect.get(mesh,"heatmap_meta")) fail("Unsupported appearance, bake link or crease.");
  const { vertices, faces } = cage;
  if (vertices.some(p=>p.length!==3 || !p.every(Number.isFinite))) fail("Invalid point.");
  const half = new Map<string,Edge>();
  const interior = new Set<string>();
  for (const f of faces) {
    if (f.length<3 || new Set(f).size!==f.length ||
        f.some(i=>!Number.isInteger(i) || i<0 || i>=vertices.length)) fail("Invalid face.");
    f.forEach((u,i)=>{
      const v=f[(i+1)%f.length]!, k=key(u,v), prior=half.get(k);
      if (interior.has(k) || prior?.[0]===u) fail("Inconsistent face pairing.");
      if (prior) interior.add(k);
      else half.set(k,[u,v]);
    });
  }
  const next = new Map<number,number>();
  let start: number | undefined;
  for (const edge of [first,...rest]) {
    const k=key(...edge);
    const [a,b]=half.get(k) ?? fail("Unknown edge.");
    if (interior.has(k) || next.has(a)) fail("Select distinct naked edges.");
    start ??= a;
    next.set(a,b);
  }
  if (half.size-interior.size!==next.size) fail("Require the entire sole opening.");
  const path:number[]=[];
  let cursor=start!;
  while (next.has(cursor)) {
    path.push(cursor);
    const to=next.get(cursor)!;
    next.delete(cursor);
    cursor=to;
  }
  if (next.size || cursor!==start) fail("Not a simple loop.");
  const ids=new Set(path);
  for (const k of interior) {
    const [u,v]=half.get(k)!;
    if (ids.has(u) && ids.has(v)) fail("Extra interior chord.");
  }

  // Restrict this first gate to strictly convex planar apertures. All other
  // vertices must be strictly to the same side of every directed edge.
  const pts=path.map(i=>vertices[i]!);
  const normal=crossPt(subPt(pts[1]!,pts[0]!),subPt(pts[2]!,pts[0]!));
  const scale=lengthPt(normal);
  if (!(scale>0 && Number.isFinite(scale))) fail("Degenerate aperture.");
  for (const [i,p] of pts.entries()) {
    const j=(i+1)%pts.length, edge=subPt(pts[j]!,p);
    if (!(Math.abs(dotPt(normal,subPt(p,pts[0]!)))<=EPS*scale)) fail("Non-planar aperture.");
    for (const [k,q] of pts.entries()) {
      if (k!==i && k!==j && !(dotPt(normal,crossPt(edge,subPt(q,p)))>EPS*scale*lengthPt(edge)))
        fail("Require a simple strictly convex aperture.");
    }
  }
  return path;
}

/** Pure preflight, not a weld, selection handler or proof of a valid solid.
 * Requires two uncreased compatible parts and a single exposed rim on each.
 * Only checks control topology and rim coordinates, not surface continuity. */
export function pairExactSubDLoops(a: Side,b: Side): Edge[] {
  const A=a.cage, B=b.cage;
  if (A===B || a.mesh.id===b.mesh.id || a.rest.length!==b.rest.length ||
      a.rest.length<2 || a.rest.length>=64) fail("Require two parts with 3–64 edges per loop.");
  if (A.level!==B.level || A.smooth!==B.smooth || A.layer!==B.layer ||
      A.color.some((v,i)=>v!==B.color[i]) ||
      ["materialId","opacity","roughness","metalness"].some(k=>
        Reflect.get(a.mesh,k)!==Reflect.get(b.mesh,k) || Reflect.get(A,k)!==Reflect.get(B,k)))
    fail("Mismatched appearance or display settings.");
  const left=ring(a), right=ring(b);
  const near=(p:Pt,q:Pt)=>lengthPt(subPt(p,q))<=EPS;
  const pairs:Edge[]=left.map((u,i)=>{
    // Reverse face winding across the two selected first edges. Never rotate
    // to an alternative seam, even if that would give a smaller residual.
    const v=right[(1-i+right.length)%right.length]!;
    const p=A.vertices[u]!, q=B.vertices[v]!;
    if (!near(p,q)) fail("Wrong seam, winding or gap.");
    if (right.some(j=>j!==v && near(p,B.vertices[j]!)) ||
        left.some(j=>j!==u && near(q,A.vertices[j]!))) fail("Ambiguous alignment.");
    return [u,v];
  });
  // Virtual index remap only. No edits to source points, faces or attributes.
  const remap=new Map(pairs.map(([u,v])=>[v,u]));
  const vertices=A.vertices.slice();
  const indices=B.vertices.map((p,i)=>remap.get(i) ?? vertices.push(p)-1);
  const faces=A.faces.concat(B.faces.map(f=>f.map(i=>indices[i]!)));
  if (!hasClosedSubDCage({...A,vertices,faces})) fail("Result is not one closed oriented shell.");
  return pairs;
}
