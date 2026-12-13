import type { CurveData, Vec3 } from "../../types/blueprint";
import { addPt, cloneCurve, crossPt, dotPt, lengthPt, scalePt, subPt, toPt, toVec3 } from "./math";

const eps = 1e-9;
const fail = (error: string) => ({ ok: false as const, error });

function pickedSegment(line: CurveData, pick: Vec3) {
  if (line.kind !== "Line" || line.closed || line.points.length !== 2) return null;
  const start = toPt(line.points[0]!);
  const d = subPt(toPt(line.points[1]!), start);
  const length = lengthPt(d);
  if (!Number.isFinite(length) || length <= eps) return null;
  const unit = scalePt(d, 1 / length);
  const offset = subPt(toPt(pick), start);
  const along = dotPt(offset, unit);
  if (!Number.isFinite(along) || along < -eps || along > length + eps ||
      lengthPt(crossPt(offset, unit)) > eps) return null;
  return { start, unit, length, along };
}

type Segment = NonNullable<ReturnType<typeof pickedSegment>>;

function cut(s: Segment, intersectionT: number, distance: number) {
  if (Math.abs(s.along - intersectionT) <= eps) return fail("Pick a side away from the intersection.");
  const positive = s.along > intersectionT;
  const t = intersectionT + (positive ? distance : -distance);
  if (t < -eps || t > s.length + eps) return fail("Distance would require extending a line.");
  if ((positive ? s.length - t : t) <= eps) return fail("Distance would consume the retained segment.");
  const point = addPt(s.start, scalePt(s.unit, Math.max(0, Math.min(t, s.length))));
  return { ok: true as const, point, keep: positive ? 1 as const : 0 as const };
}

/**
 * Rhino 9 Distances measured along each retained ray from the intersection:
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/chamfer.htm
 * Picks are snapped world points. Two finite lines only, Join=No, no extension.
 */
export function chamferLines(
  first: CurveData, second: CurveData, pickA: Vec3, pickB: Vec3,
  distances: readonly [number, number], trim = true,
) {
  if (first === second || (first.id && first.id === second.id)) return fail("Select distinct lines.");
  if (distances.some(v => !Number.isFinite(v) || v <= eps)) return fail("Enter two positive distances.");
  const a = pickedSegment(first, pickA), b = pickedSegment(second, pickB);
  if (!a || !b) return fail("Snap to a point on each finite line.");
  const normal = crossPt(a.unit,b.unit);
  const sine = lengthPt(normal);
  if (sine <= 1e-8) return fail("Parallel lines have no unique intersection.");
  const delta = subPt(b.start,a.start);
  if (Math.abs(dotPt(normal,delta)) > eps * sine) return fail("Chamfer requires coplanar lines.");
  const tA = dotPt(crossPt(delta,b.unit),normal) / (sine * sine);
  const tB = dotPt(crossPt(delta,a.unit),normal) / (sine * sine);
  const corner = addPt(a.start, scalePt(a.unit,tA));
  const error = lengthPt(subPt(corner,addPt(b.start,scalePt(b.unit,tB))));
  if (!Number.isFinite(error) || error > eps) return fail("Cannot resolve a stable intersection.");
  const ca = cut(a,tA,distances[0]), cb = cut(b,tB,distances[1]);
  if (!ca.ok) return ca;
  if (!cb.ok) return cb;
  const length = lengthPt(subPt(ca.point,cb.point));
  if (!Number.isFinite(length) || length <= eps) return fail("Degenerate chamfer.");
  const lines: [CurveData,CurveData] = [cloneCurve(first),cloneCurve(second)];
  if (trim) {
    lines[0].points[1-ca.keep] = toVec3(ca.point);
    lines[1].points[1-cb.keep] = toVec3(cb.point);
  }
  const chamfer: CurveData = { kind: "Line", closed: false, points: [toVec3(ca.point),toVec3(cb.point)] };
  return { ok: true as const, lines, chamfer, intersection: toVec3(corner), keep: [ca.keep,cb.keep] as const };
}
