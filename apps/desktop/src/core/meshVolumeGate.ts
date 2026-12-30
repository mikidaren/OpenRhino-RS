import type { TriMeshData } from "../types/blueprint";
import type { SubDCage } from "./geometry/subd";
import { hasClosedSubDCage, hasClosedTopology } from "../app/subDClosure";

/** Conservative single-shell check. Match exactly coincident copies of
 * vertices in triangle soup. Never move points or bridge a near miss.
 * A topology gate does not certify absence of geometric self-intersections. */
export function hasClosedTriangleShell(mesh: unknown): boolean {
  if (!mesh || typeof mesh !== 'object') return false;
  const { positions, indices } = mesh as { positions?: unknown; indices?: unknown };
  if (!Array.isArray(positions) || !Array.isArray(indices)) return false;
  const n = indices.length ? indices.length : positions.length;
  if (n < 12 || n % 3) return false;
  const vertices: TriMeshData["positions"] = [];
  const byPoint = new Map<string, number>();
  const remap: number[] = [];
  for (const p of positions) {
    if (!Array.isArray(p) || p.length !== 3 || !p.every((v) => typeof v === 'number' && Number.isFinite(v))) return false;
    const key = p.join(",");
    let id = byPoint.get(key);
    if (id === undefined) {
      id = vertices.length;
      vertices.push(p as TriMeshData["positions"][number]);
      byPoint.set(key, id);
    }
    remap.push(id);
  }
  const faces:number[][]=[];
  for(let i=0;i<n;i+=3) {
    const face:number[]=[];
    for(let k=i;k<i+3;k++){
      const index=indices.length ? indices[k]! : k;
      if (!Number.isInteger(index) || index<0 || index>=positions.length) return false;
      face.push(remap[index]!);
    }
    const a=vertices[face[0]!]!, b=vertices[face[1]!]!, c=vertices[face[2]!]!;
    const x=b[0]-a[0],y=b[1]-a[1],z=b[2]-a[2];
    const u=c[0]-a[0],v=c[1]-a[1],w=c[2]-a[2];
    const area2=Math.hypot(y*w-z*v,z*u-x*w,x*v-y*u);
    if (!Number.isFinite(area2) || area2===0) return false;
    faces.push(face);
  }
  // Each vertex fan must be a single oriented cycle of length >=3. This
  // rejects duplicate faces, including reversed pairs, and non-manifold edges.
  return hasClosedTopology({vertices,faces});
}

export function canMeasureVolume(mesh: unknown, volume: unknown, cage?: SubDCage): boolean {
  if (typeof volume !== 'number' || !Number.isFinite(volume)) return false;
  if (volume === 0) return false;
  if (cage) return hasClosedSubDCage(cage);
  return hasClosedTriangleShell(mesh);
}
