import type { CurveData, Vec3 } from "../../types/blueprint";

// Match the native solids evaluator's strict XY test;
// never infer a seam for other shapes or reorder the source points.
function corners(c: CurveData): Vec3[] | null {
  if (!c.closed || (c.kind !== "Rectangle" && c.kind !== "Polyline")) return null;
  let p = c.points;
  if (p.some(q => ![q.x, q.y, q.z].every(Number.isFinite))) return null;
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

function rectangleOrder(sections: CurveData[]): number[] | null {
  if (sections.length !== 2) return null;
  const a = corners(sections[0]), b = corners(sections[1]);
  if (!a || !b || a[0].z === b[0].z) return null;
  const same = (p: Vec3, q: Vec3) => p.x === q.x && p.y === q.y;
  const start = b.findIndex(p => same(a[0], p));
  if (start < 0) return null;
  for (const step of [1, -1]) {
    const order = a.map((_, i) => (start + step * i + 4) % 4);
    if (order.every((j, i) => same(a[i], b[j]))) return order;
  }
  return null;
}

export function mismatchedRectangleOrder(sections: CurveData[]): boolean {
  return rectangleOrder(sections)?.some((j, i) => j !== i) ?? false;
}

export const ALIGN_REFUSAL = "Align corners requires two closed rectangles with identical XY corners at different constant Z heights, Smooth off. Turn off Align corners for other lofts. 角点对齐仅适用于两个平面角点重合、不同标高的水平矩形。请关闭平滑，或关闭角点对齐以保留原配对。";

export function alignRectangleCorners(sections: CurveData[]): CurveData[] | null {
  const order = rectangleOrder(sections);
  if (!order) return null;
  const [first, second] = sections;
  if (second.points.length === 5) order.push(order[0]);
  return [
    { ...first, points: first.points.map(p => ({ ...p })) },
    { ...second, points: order.map(i => ({ ...second.points[i] })) },
  ];
}
