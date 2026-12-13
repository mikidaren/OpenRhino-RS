import { dotPt, type Pt } from "../core/geometry/math";
import type { TriMeshData } from "../types/blueprint";

/** Inverse transpose of I + (k−1) uuᵀ, for unit u. Keep authored split/smooth normals. */
export function scaledOrientation(mesh:TriMeshData, axis:Pt, k:number) {
  // A zero factor is the existing flatten operation: no inverse exists.
  if (!k || !Number.isFinite(k)) return {};
  const signed = Math.sign(k);
  // Multiply the inverse transpose by min(1,|k|) before normalization to avoid overflow.
  const perpendicular = Math.min(1,Math.abs(k));
  const parallel = signed / Math.max(1,Math.abs(k));
  const normals = (mesh.normals ?? []).map((n):Pt=>{
    const d = dotPt(n,axis);
    const x = (n[0]-d*axis[0])*perpendicular + d*axis[0]*parallel;
    const y = (n[1]-d*axis[1])*perpendicular + d*axis[1]*parallel;
    const z = (n[2]-d*axis[2])*perpendicular + d*axis[2]*parallel;
    const length = Math.hypot(x,y,z);
    return length && Number.isFinite(length) ? [x/length,y/length,z/length] : [...n];
  });
  if (k>0) return {normals};
  // Same winding policy as Mirror. Index triangle soup instead of reordering vertex attributes.
  const indices = mesh.indices?.length ? [...mesh.indices] :
    mesh.positions.length%3===0 ? mesh.positions.map((_,i)=>i) : [];
  for(let i=0;i+2<indices.length;i+=3) [indices[i+1],indices[i+2]]=[indices[i+2],indices[i+1]];
  return {normals,indices};
}
