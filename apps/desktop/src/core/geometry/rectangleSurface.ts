import type { TriMeshData, Vec3 } from "../../types/blueprint";
import { addPt, dotPt, emptyMeshData, lengthPt, scalePt, subPt, toPt, type Pt } from "./math";
import { addEdge, addQuad } from "./meshBuilders";

/** The four confirmed corners, in boundary order. Allow only roundoff in
 * orthogonality and closure, and never snap/repair the original vertices. */
export function rectangularCorners(points: readonly Vec3[]): [Pt, Pt, Pt, Pt] | null {
  if (points.length !== 4) return null;
  const corners = points.map(toPt) as [Pt, Pt, Pt, Pt];
  if (corners.some(p=>!p.every(Number.isFinite))) return null;
  const [a,b,c,d] = corners;
  const u = subPt(b,a), v = subPt(d,a);
  const w = lengthPt(u), h = lengthPt(v);
  const eps = 64 * Number.EPSILON * Math.max(1,...corners.flat().map(Math.abs));
  if (!Number.isFinite(w) || !Number.isFinite(h) || !(Math.min(w,h)>Math.max(1e-9,4*eps)) ||
      !(Math.abs(dotPt(scalePt(u,1/w),scalePt(v,1/h)))<=eps/Math.min(w,h)) ||
      !(lengthPt(subPt(subPt(c,a),addPt(u,v)))<=eps)) return null;
  return corners;
}

/** Creates the authored, pickable open face, not a preview or a zero-height solid. */
export function makeRectangleSurface(points: readonly Vec3[]): TriMeshData | null {
  const corners = rectangularCorners(points);
  if (!corners) return null;
  const mesh = emptyMeshData("Rectangle Face");
  addQuad(mesh,...corners);
  for (let i=0;i<4;i++) addEdge(mesh,corners[i],corners[(i+1)%4]);
  return mesh;
}
