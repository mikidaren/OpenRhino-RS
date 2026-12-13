import { addPt, dotPt, scalePt, subPt, toPt, type Pt } from "../core/geometry/math";
import type { CurveData } from "../types/blueprint";

/** Both corner commands need the authored ray, not a CPlane snap or renderer approximation. */
export function projectCornerPick(line: CurveData | undefined, hit: Pt, first?: CurveData) {
  if (!line?.id || line.bakeSource || line.kind !== "Line" || line.closed ||
      line.points.length !== 2 || line.id === first?.id) return null;
  const start = toPt(line.points[0]!), dir = subPt(toPt(line.points[1]!), start);
  const t = dotPt(subPt(hit,start),dir) / dotPt(dir,dir);
  if (!Number.isFinite(t)) return null;
  return {line, id:line.id, point:addPt(start,scalePt(dir,Math.max(0,Math.min(1,t))))};
}
