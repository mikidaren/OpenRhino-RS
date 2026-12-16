import type { CurveData } from "../../types/blueprint";
import { projectPlanarRing, simple } from "../../core/geometry/planarRing";
import { twiceAreaVector } from "../../core/geometry/ringArea";

/** Read-only area in squared model metres. Generic imported Polyline/Polygon
 * records may be sampled curved sources, so do not claim their exact area. */
export function rectangleBoundaryArea(curve: CurveData): number | null {
  if (curve.kind !== "Rectangle" || !curve.closed || (curve.points.length !== 4 && curve.points.length !== 5)) return null;
  const ring = curve.points.map(({x,y,z}): [number,number,number] => [x,y,z]);
  if (!ring.every(p => p.every(Number.isFinite))) return null;
  if (ring.length === 5) {
    if (!ring[4]!.every((v,i) => v === ring[0]![i])) return null;
    ring.pop();
  }
  const plane = projectPlanarRing(ring, [0,1,2,3]);
  if (!plane.ok || !simple(plane.points)) return null;
  // The projected basis is not necessarily orthonormal. Measure the actual
  // world-space loop after testing planarity and self-intersection.
  const area = Math.hypot(...twiceAreaVector(ring)) / 2;
  return area > 0 && Number.isFinite(area) ? area : null;
}
