import type { CurveData, Vec3 } from "../../types/blueprint";
import { addPt, cloneCurve, crossPt, dotPt, lengthPt, scalePt, subPt, toPt, toVec3 } from "./math";

type Result = { ok: false; error: string } | {
  ok: true;
  lines: [CurveData, CurveData];
  arc: CurveData;
  tangencies: [Vec3, Vec3];
  center: Vec3;
  radius: number;
  sweepRadians: number;
};
const fail = (error: string): Result => ({ ok: false, error });

/** Join=No. The shared endpoint identifies the two sides to trim unambiguously.
 * Return analytic arc data alongside TOMO's sampled Arc. No scene writes or IDs allocated.
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/fillet.htm */
export function filletLineCorner(first: CurveData, second: CurveData, radius: number, trim = true): Result {
  if (first === second || (first.id && first.id === second.id)) return fail("Select two different lines.");
  if ([first,second].some(c => c.kind !== "Line" || c.closed || c.points.length !== 2 ||
    c.points.some(p => !toPt(p).every(Number.isFinite)))) return fail("Select two finite Line segments.");
  const eps = 1e-9;
  if (!Number.isFinite(radius) || radius <= eps) return fail("Enter a positive radius.");
  const a = first.points.map(toPt), b = second.points.map(toPt);
  let i = -1, j = -1;
  for (let x = 0; x < 2; x++) for (let y = 0; y < 2; y++) {
    if (lengthPt(subPt(a[x]!,b[y]!)) > eps) continue;
    if (i !== -1) return fail("Lines must share only one endpoint.");
    i = x; j = y;
  }
  if (i === -1) return fail("Pick two lines meeting at a corner.");
  const corner = a[i]!;
  const da = subPt(a[1-i]!,corner), db = subPt(b[1-j]!,corner);
  const la = lengthPt(da), lb = lengthPt(db);
  if (!Number.isFinite(la + lb) || Math.min(la,lb) <= eps) return fail("Line length is too small or invalid.");
  const u = scalePt(da,1/la), v = scalePt(db,1/lb);
  const normal = crossPt(u,v);
  const sine = lengthPt(normal);
  if (sine < 1e-8) return fail("Collinear lines do not define a fillet.");
  const angle = Math.atan2(sine, dotPt(u,v));
  const setback = radius / Math.tan(angle/2);
  if (setback <= eps || setback >= Math.min(la,lb) - eps) return fail("Radius does not fit the corner.");
  const start = addPt(corner,scalePt(u,setback)), end = addPt(corner,scalePt(v,setback));
  const inward = crossPt(scalePt(normal,1/sine),u);
  const center = addPt(start,scalePt(inward,radius));
  const sweepRadians = Math.PI - angle;
  // Travel from the first tangent toward the corner, then out along the second line.
  const segments = Math.max(2,Math.ceil(sweepRadians / (Math.PI / 90)));
  const points = [toVec3(start)];
  for (let k = 1; k < segments; k++) {
    const t = sweepRadians * k / segments;
    const radial = addPt(scalePt(inward,-Math.cos(t)),scalePt(u,-Math.sin(t)));
    points.push(toVec3(addPt(center,scalePt(radial,radius))));
  }
  points.push(toVec3(end));
  if (!center.every(Number.isFinite) || points.some(p => !toPt(p).every(Number.isFinite))) return fail("Fillet is outside numeric range.");
  const lines: [CurveData,CurveData] = [cloneCurve(first),cloneCurve(second)];
  if (trim) {
    lines[0].points[i] = toVec3(start);
    lines[1].points[j] = toVec3(end);
  }
  return { ok: true, lines, arc: { kind: "Arc", closed: false, points }, center: toVec3(center),
    tangencies: [toVec3(start),toVec3(end)], radius, sweepRadians };
}
