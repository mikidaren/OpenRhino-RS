import type { Vec3 } from "../../types/blueprint";
import { addPt, lengthPt, scalePt, subPt, toVec3, type Pt } from "./math";
import { rectangularCorners } from "./rectangleSurface";

/** Two planar regions with a shared four-edge seam. Ring tiles have the
 * input orientation; tile boundaries other than the two loops are not edges
 * an editor should expose. This is not a document or rendering owner. */
export function partitionRectangleInset(points: readonly Vec3[], distance: number) {
  const outer = rectangularCorners(points);
  if (!outer || !(distance > 0 && Number.isFinite(distance))) return null;
  const [a,b,c,d] = outer;
  const u = subPt(b,a), v = subPt(d,a);
  const w = lengthPt(u), h = lengthPt(v);
  if (!(distance < Math.min(w,h) / 2)) return null;
  const x = scalePt(u,distance / w), y = scalePt(v,distance / h);
  const inner: [Pt, Pt, Pt, Pt] = [
    addPt(a,addPt(x,y)), addPt(b,subPt(y,x)),
    subPt(c,addPt(x,y)), addPt(d,subPt(x,y)),
  ];
  // Reject near-collapse or offsets that round away at this placement.
  const eps = 64 * Number.EPSILON * Math.max(1,...outer.flat().map(Math.abs));
  if (!(Math.min(distance,w-2*distance,h-2*distance)>Math.max(1e-9,4*eps)) ||
      !rectangularCorners(inner.map(toVec3))) return null;
  const ring = outer.map((p,i): [Pt,Pt,Pt,Pt] => {
    const next=(i+1)%4;
    return [p,outer[next],inner[next],inner[i]];
  });
  return { outer, inner, ring };
}
