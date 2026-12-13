import type { CurveData, Vec3 } from "../../types/blueprint";

// Advisory only. Match the native solids evaluator's strict XY test;
// never infer a seam for other shapes or reorder the source points.
function corners(c: CurveData): Vec3[] | null {
  if (!c.closed || (c.kind !== "Rectangle" && c.kind !== "Polyline")) return null;
  let p = c.points;
  if (p.length === 5 && p[4].x === p[0].x && p[4].y === p[0].y && p[4].z === p[0].z) p = p.slice(0, 4);
  if (p.length !== 4 || p.some(q => q.z !== p[0].z)) return null;
  const x = p[1].x - p[0].x, y = p[1].y - p[0].y;
  const u = p[2].x - p[1].x, v = p[2].y - p[1].y;
  const w = Math.hypot(x, y), h = Math.hypot(u, v);
  if (!Number.isFinite(w + h) || Math.min(w, h) <= 1e-9
    || Math.abs(x * u + y * v) > 1e-9 * w * h
    || Math.hypot(x + (p[3].x - p[2].x), y + (p[3].y - p[2].y)) > 1e-9 * Math.min(w, h)) return null;
  return p;
}

export function mismatchedRectangleOrder(sections: CurveData[]): boolean {
  if (sections.length !== 2) return false;
  const a = corners(sections[0]), b = corners(sections[1]);
  if (!a || !b || a[0].z === b[0].z) return false;
  const same = (p: Vec3, q: Vec3) => p.x === q.x && p.y === q.y;
  return a.every(p => b.some(q => same(p, q))) && a.some((p, i) => !same(p, b[i]));
}
