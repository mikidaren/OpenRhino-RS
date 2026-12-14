// Synchronous geometry shared by the Offset command and its Blueprint node.
// Keep this module independent of evaluator and plug-in registration.
import type { CurveData } from "../../types/blueprint";
import {
  addPt, cloneCurve, copyPt, finiteOr, lengthPt, normalizePt,
  scalePt, subPt, toPt, toVec3, type Pt,
} from "./math";

type Pt2 = [number, number];

export function signedArea2(pts: Pt2[]): number {
  let total = 0;
  // Translate before multiplying to preserve winding at large survey coordinates.
  const [x, y] = pts[0] ?? [0, 0];
  for (let i = 0; i < pts.length; i += 1) {
    const a = pts[i] as Pt2;
    const b = pts[(i + 1) % pts.length] as Pt2;
    total += (a[0] - x) * (b[1] - y) - (b[0] - x) * (a[1] - y);
  }
  return total / 2;
}

export function offset2DMiterCurve(curve: CurveData, distanceIn: number, miterLimitIn: number): CurveData {
  let pts = curve.points.map(toPt);
  pts = pts.filter((p, i) => i === 0 || lengthPt(subPt(p, pts[i - 1] as Pt)) > 1e-12);
  if (curve.closed && pts.length > 1 && lengthPt(subPt(pts[0] as Pt, pts[pts.length - 1] as Pt)) <= 1e-12) {
    pts = pts.slice(0, -1);
  }
  if (pts.length < 2) return cloneCurve(curve);
  const distance = finiteOr(distanceIn, 0);
  const limitRatio = Math.max(0, finiteOr(miterLimitIn, 4));
  // Closed rings offset outward for a positive distance (independent of winding).
  let effective = distance;
  if (curve.closed) {
    const signed = signedArea2(pts.map((p) => [p[0] as number, p[1] as number] as Pt2));
    if (signed > 0) effective = -distance;
  }
  const normal2 = (e: Pt): Pt => [-(e[1] as number), e[0] as number, 0];
  const out: Pt[] = [];
  const pushPt = (p: Pt): void => {
    const last = out[out.length - 1];
    if (!last || lengthPt(subPt(p, last)) > 1e-12) out.push(copyPt(p));
  };
  const n = pts.length;
  const vertexAt = (i: number): Pt => pts[(((i % n) + n) % n)] as Pt;
  // Match the open tips: grade must not shorten the horizontal setback.
  const directionXY = (a: Pt, b: Pt): Pt => {
    const [dx, dy] = subPt(b, a);
    return normalizePt([dx, dy, 0], [0, 0, 0]);
  };
  const joinAt = (i: number): void => {
    const p = vertexAt(i);
    const prev = curve.closed ? vertexAt(i - 1) : vertexAt(Math.max(0, i - 1));
    const next = curve.closed ? vertexAt(i + 1) : vertexAt(Math.min(n - 1, i + 1));
    const e1 = directionXY(prev, p);
    const e2 = directionXY(p, next);
    const n1 = normal2(e1);
    const n2 = normal2(e2);
    const p1: Pt = addPt(p, scalePt(n1, effective));
    const p2: Pt = addPt(p, scalePt(n2, effective));
    const denom = (e1[0] as number) * (e2[1] as number) - (e1[1] as number) * (e2[0] as number);
    if (Math.abs(denom) < 1e-12 || effective === 0) {
      pushPt(p1);
      return;
    }
    // Intersection of the two offset lines (2D, z held at the vertex z).
    const dx = (p2[0] as number) - (p1[0] as number);
    const dy = (p2[1] as number) - (p1[1] as number);
    const s = (dx * (e2[1] as number) - dy * (e2[0] as number)) / denom;
    const miter: Pt = [p1[0] as number + (e1[0] as number) * s, p1[1] as number + (e1[1] as number) * s, p[2] as number];
    const miterLen = Math.hypot((miter[0] as number) - (p[0] as number), (miter[1] as number) - (p[1] as number));
    if (miterLen <= limitRatio * Math.abs(effective) + 1e-12) {
      pushPt(miter);
    } else {
      // Bevel join: both edge-offset points at this vertex.
      pushPt(p1);
      pushPt(p2);
    }
  };
  if (curve.closed) {
    for (let i = 0; i < n; i += 1) joinAt(i);
  } else {
    // An open end has one incident edge, not a miter against a synthetic +X edge.
    const endAt = (i: number, edge: number): void => {
      const p = vertexAt(i);
      const [dx, dy] = subPt(vertexAt(edge + 1), vertexAt(edge));
      const length = Math.hypot(dx, dy);
      if (length <= 1e-12) { pushPt(p); return; }
      pushPt([p[0] - dy / length * effective, p[1] + dx / length * effective, p[2]]);
    };
    endAt(0, 0);
    for (let i = 1; i < n - 1; i += 1) joinAt(i);
    endAt(n - 1, n - 2);
  }
  return { points: out.map(toVec3), closed: curve.closed, kind: "Polyline" };
}
