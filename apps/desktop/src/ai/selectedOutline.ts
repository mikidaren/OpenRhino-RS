import type { Pt } from "../core/geometry/math";
import type { CurveData } from "../types/blueprint";
import { cleanSiteRing } from "../core/geometry/siteGrading";
import { signedAreaXY } from "../core/geometry/ringArea";

/** One horizontal linear ring in model metres. Bound quadratic crossing checks. */
function checkedOutline(curve: CurveData) {
  if (!curve.closed || !["Rectangle", "Polygon", "Polyline"].includes(curve.kind)
      || curve.points.length > 512) return null;
  const z = curve.points[0]?.z;
  if (curve.points.some(p => p.z !== z)) return null;
  try {
    const ring = cleanSiteRing(curve.points.map(p => [p.x, p.y, p.z]), "Outline");
    const area = signedAreaXY(ring);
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

// Only trust a side when the determinant clears the roundoff bound.
function side(a: Pt, b: Pt, p: Pt) {
  const left = (b[0]-a[0])*(p[1]-a[1]), right = (b[1]-a[1])*(p[0]-a[0]);
  const tolerance = Math.max(1e-9, 16 * Number.EPSILON * (Math.abs(left) + Math.abs(right)));
  return Math.abs(left - right) > tolerance ? Math.sign(left - right) : 0;
}

function separated(a: Pt, b: Pt, c: Pt, d: Pt) {
  for (let k = 0; k < 2; k++) {
    if (Math.max(a[k], b[k]) + 1e-9 < Math.min(c[k], d[k]) ||
        Math.max(c[k], d[k]) + 1e-9 < Math.min(a[k], b[k])) return true;
  }
  return side(a,b,c) * side(a,b,d) > 0 || side(c,d,a) * side(c,d,b) > 0;
}

/** For two simple rings, prove one hole vertex is inside by ray parity
 * and every pair of edges is disjoint. Corners alone miss concave notches. */
export function courtyardReading(curves: readonly CurveData[]) {
  if (curves.length !== 2) return null;
  const a = checkedOutline(curves[0]), b = checkedOutline(curves[1]);
  if (!a || !b || a.metrics.z !== b.metrics.z) return null;
  const [outer, hole] = a.metrics.area > b.metrics.area ? [a,b] : [b,a];
  const net = outer.metrics.area - hole.metrics.area;
  if (net <= 0) return null;
  const seed = hole.ring[0];
  let inside = false;
  for (const [i, p] of outer.ring.entries()) {
    const q = outer.ring[(i + 1) % outer.ring.length];
    if ((p[1] > seed[1]) !== (q[1] > seed[1])) {
      const direction = side(p,q,seed);
      if (!direction) return null;
      if ((direction > 0) === (q[1] > p[1])) inside = !inside;
    }
    for (let j = 0; j < hole.ring.length; j++) {
      if (!separated(p,q,hole.ring[j],hole.ring[(j + 1) % hole.ring.length])) return null;
    }
  }
  if (!inside) return null;
  return {
    metrics: { outer: outer.metrics.area, hole: hole.metrics.area, net, z: outer.metrics.z },
    sources: outer === a ? [curves[0], curves[1]] : [curves[1], curves[0]],
  };
}

export function measureCourtyard(curves: readonly CurveData[]) {
  return courtyardReading(curves)?.metrics ?? null;
}
