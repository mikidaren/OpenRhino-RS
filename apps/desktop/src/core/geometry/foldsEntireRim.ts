import type { TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { addPt, lengthPt, crossPt, scalePt, subPt, type Pt } from "./math";

const key = (a:Pt,b:Pt) => a.join() + "/" + b.join();

/** A triangle on AB and its neighbour on BA overlap over positive area
 * iff they are coplanar, nondegenerate and both tips lie on the same side.
 * Require that witness for every wall, not just one corner or one pair. */
export function foldsEntireRim(
  mesh: TriMeshData, tris: [number, number, number][], selected: Set<number>,
  boundary: { a: Pt; b: Pt }[], offset: Pt,
): boolean {
  if (!boundary.length) return false;
  // Boundary generation hashes near points. Check it against the exact rim
  // before using any adjacency as a reason to block a command.
  const rim = new Set<string>();
  const p = mesh.positions;
  for (const i of selected) {
    const t = tris[i]!;
    for (let j=0; j<3; j++) {
      const a=p[t[j]!]!, b=p[t[(j+1)%3]!]!;
      if (!rim.delete(key(b,a))) rim.add(key(a,b));
    }
  }
  if (rim.size !== boundary.length || boundary.some(({a,b}) => !rim.has(key(a,b)))) return false;
  for (let i=0; i<tris.length && rim.size; i++) {
    if (selected.has(i)) continue;
    const t=tris[i]!;
    for (let j=0; j<3; j++) {
      const b=p[t[j]!]!, a=p[t[(j+1)%3]!]!;
      if (!rim.delete(key(a,b))) continue;
      const ab=subPt(b,a);
      const old=crossPt(ab,subPt(p[t[(j+2)%3]!]!,a));
      // appendQuad's first new triangle is (a,b,b+offset).
      const wall=crossPt(ab,subPt(addPt(b,offset),b));
      const diff=subPt(scalePt(old,1/lengthPt(old)),scalePt(wall,1/lengthPt(wall)));
      if (!(lengthPt(diff) <= 64*Number.EPSILON)) return false;
    }
  }
  return rim.size === 0 && hasClosedTriangleShell(mesh);
}
