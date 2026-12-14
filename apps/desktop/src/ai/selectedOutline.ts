import type { CurveData } from "../types/blueprint";
import { cleanSiteRing } from "../core/geometry/siteGrading";
import { signedArea2 } from "../core/geometry/offset2DMiter";

/** One horizontal linear ring in model metres. Bound quadratic crossing checks. */
function checkedOutline(curve: CurveData) {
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
    return { ring, metrics: { area, z, perimeter, spanX: maxX - minX, spanY: maxY - minY } };
  } catch {
    return null;
  }
}

export function measureOutline(curve: CurveData) {
  return checkedOutline(curve)?.metrics ?? null;
}

/** One hypothetical opening. All points strictly left of each CCW outer
 * edge proves strict convexity and containment of every inner segment. */
export function measureCourtyard(curves: readonly CurveData[]) {
  if (curves.length !== 2) return null;
  const a = checkedOutline(curves[0]), b = checkedOutline(curves[1]);
  if (!a || !b || a.metrics.z !== b.metrics.z) return null;
  const [outer, hole] = a.metrics.area > b.metrics.area ? [a,b] : [b,a];
  const net = outer.metrics.area - hole.metrics.area;
  if (net <= 0) return null;
  const points = [...outer.ring, ...hole.ring];
  for (const [i, [x,y]] of outer.ring.entries()) {
    const next = (i + 1) % outer.ring.length;
    const [nx,ny] = outer.ring[next];
    for (let j = 0; j < points.length; j++) {
      if (j === i || j === next) continue;
      const [px,py] = points[j];
      const left = (nx-x)*(py-y), right = (ny-y)*(px-x);
      const tolerance = Math.max(1e-9, 16 * Number.EPSILON * (Math.abs(left) + Math.abs(right)));
      if (!(left - right > tolerance)) return null;
    }
  }
  return { outer: outer.metrics.area, hole: hole.metrics.area, net, z: outer.metrics.z };
}
