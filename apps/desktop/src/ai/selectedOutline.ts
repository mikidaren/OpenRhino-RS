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
    let perimeter = 0;
    let [minX, minY] = ring[0];
    let maxX = minX, maxY = minY;
    for (const [i, [x, y]] of ring.entries()) {
      const [nx, ny] = ring[(i + 1) % ring.length];
      perimeter += Math.hypot(nx - x, ny - y);
      minX = Math.min(minX, x);
      maxX = Math.max(maxX, x);
      minY = Math.min(minY, y);
      maxY = Math.max(maxY, y);
    }
    if (!Number.isFinite(area) || area <= 0 || !Number.isFinite(perimeter)) return null;
    return { area, z, perimeter, spanX: maxX - minX, spanY: maxY - minY };
  } catch {
    return null;
  }
}
