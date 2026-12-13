import type { CurveData, Vec3 } from "../../types/blueprint";
import { addPt, cloneCurve, crossPt, dotPt, lengthPt, scalePt, subPt, toPt, toVec3, type Pt } from "./math";
import { filletLineCorner } from "./filletLineCorner";

const eps = 1e-9;
const fail = (error: string) => ({ ok: false as const, error });

function segment(curve: CurveData, pick: Vec3) {
  if (curve.closed || curve.kind !== "Line" || curve.points.length !== 2) return null;
  const start = toPt(curve.points[0]!), end = toPt(curve.points[1]!);
  const delta = subPt(end, start), length = lengthPt(delta);
  if (!Number.isFinite(length) || length <= eps) return null;
  const dir = scalePt(delta, 1 / length);
  const relative = subPt(toPt(pick), start);
  const t = dotPt(relative, dir);
  if (!Number.isFinite(t) || t < -eps || t > length + eps ||
      lengthPt(crossPt(relative, dir)) > eps) return null;
  return { start, end, dir, length, t };
}

function ray(curve: CurveData, corner: Pt, keep: 0 | 1): CurveData {
  return { ...curve, points: [toVec3(corner), curve.points[keep]!] };
}

/**
 * Each snapped world-space pick identifies the ray to KEEP, not a new endpoint.
 * An intersection outside a finite segment is usable only when both actual
 * tangencies lie on the original segments. No extension, join, or scene writes.
 */
export function filletPickedLines(
  first: CurveData, second: CurveData, pickA: Vec3, pickB: Vec3, radius: number, trim = true,
) {
  if (first === second || (first.id && first.id === second.id)) return fail("Select two distinct lines.");
  const a = segment(first, pickA), b = segment(second, pickB);
  if (!a || !b) return fail("Snap to a point on each finite line segment.");
  const n = crossPt(a.dir, b.dir);
  const sine = lengthPt(n);
  if (sine < 1e-8) return fail("Parallel lines do not define a unique corner.");
  const delta = subPt(b.start, a.start);
  if (Math.abs(dotPt(delta,n)) > eps * sine) return fail("Skew lines are not coplanar.");
  const at = dotPt(crossPt(delta,b.dir), n) / (sine * sine);
  const bt = dotPt(crossPt(delta,a.dir), n) / (sine * sine);
  const corner = addPt(a.start, scalePt(a.dir, at));
  if (lengthPt(subPt(corner, addPt(b.start, scalePt(b.dir, bt)))) > eps)
    return fail("Cannot resolve the intersection within tolerance.");
  if (Math.abs(a.t - at) <= eps || Math.abs(b.t - bt) <= eps)
    return fail("Pick away from the intersection to choose the retained side.");
  const keep: [0 | 1, 0 | 1] = [a.t > at ? 1 : 0, b.t > bt ? 1 : 0];
  const result = filletLineCorner(ray(first,corner,keep[0]), ray(second,corner,keep[1]), radius);
  if (!result.ok) return result;
  const lines: [CurveData, CurveData] = [cloneCurve(first), cloneCurve(second)];
  for (const i of [0,1] as const) {
    const source = i === 0 ? a : b;
    const tangent = result.tangencies[i];
    const t = dotPt(subPt(toPt(tangent),source.start),source.dir);
    if (t < -eps || t > source.length + eps) return fail("Fillet would require extending a segment.");
    if (trim) lines[i].points[1 - keep[i]] = { ...tangent };
  }
  return { ...result, lines, keep, intersection: toVec3(corner) };
}
