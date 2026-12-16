import type { CurveData, Vec3 } from "../../types/blueprint";

type ExplodedSegment = CurveData & { id: string };
const isPolyline = (kind: CurveData["kind"]) =>
  kind === "Polyline" || kind === "Rectangle" || kind === "Polygon";
const same = (a: Vec3, b: Vec3) => a.x === b.x && a.y === b.y && a.z === b.z;

/** Stage an entire selection before assigning any line IDs or changing the document. */
export function stageExplodedCurves(
  curves: readonly CurveData[],
  usedIds: Iterable<string | undefined>,
  nextId: () => string,
  lineName: () => string,
  activeLayer: string,
): ExplodedSegment[] | null {
  if (!curves.length) return null;
  const plans = curves.map(curve => {
    if (!isPolyline(curve.kind)) return null;
    const src = curve.points;
    const points = curve.closed && src.length > 1 && same(src[0]!, src[src.length - 1]!)
      ? src.slice(0, -1) : src;
    if (points.length < (curve.closed ? 3 : 2) ||
        points.some(p => ![p.x, p.y, p.z].every(Number.isFinite)) ||
        new Set(points.map(p => JSON.stringify([p.x, p.y, p.z]))).size !== points.length) return null;
    return { curve, points };
  });
  if (!plans.every(plan => plan !== null)) return null;
  const used = new Set(usedIds);
  const segments: ExplodedSegment[] = [];
  for (const { curve, points } of plans) {
    const count = curve.closed ? points.length : points.length - 1;
    for (let i = 0; i < count; i += 1) {
      const base = nextId();
      let id = base;
      for (let suffix = 1; used.has(id); suffix += 1) id = `${base}_${suffix}`;
      used.add(id);
      segments.push({
        id, points: [{ ...points[i]! }, { ...points[(i + 1) % points.length]! }],
        closed: false, kind: "Line", name: lineName(),
        layer: curve.layer || activeLayer, color: curve.color || [61, 211, 245],
      });
    }
  }
  return segments;
}
