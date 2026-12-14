import type { CurveData } from "../types/blueprint";
import { cleanSiteRing } from "../core/geometry/siteGrading";
import { signedArea2 } from "../core/geometry/offset2DMiter";

/** One horizontal linear ring in model metres. Bound quadratic crossing checks. */
export function measureOutline(curve: CurveData) {
  if (!curve.closed || !["Rectangle", "Polygon", "Polyline"].includes(curve.kind)
      || curve.points.length > 512) return null;
  const z = curve.points[0]?.z;
  if (curve.points.some(p => p.z !== z)) return null;
  try {
    const ring = cleanSiteRing(curve.points.map(p => [p.x, p.y, p.z]), "Outline");
    const area = signedArea2(ring.map(([x,y]) => [x,y]));
    return Number.isFinite(area) && area > 0 ? { area, z } : null;
  } catch {
    return null;
  }
}
