import type { CurveData } from "../types/blueprint";
import {
  type Pt as P3, toPt, addPt as add, subPt as sub, scalePt as mul,
  crossPt as cross, dotPt as dot, lengthPt as len, normalizePt as norm,
} from "../core/geometry/math";

const dist = (a:P3, b:P3) => len(sub(a,b));

// The Circle tag survives Scale1D and SVG ellipse imports. Fit the stored
// samples in their own plane, without assuming equal angles or XY orientation.
export function circularSamples(pts: P3[]): boolean {
  if (!Array.isArray(pts) || pts.length < 3 || !pts.every(p => Array.isArray(p) && p.length === 3 && p.every(Number.isFinite))) return false;
  const a = pts[0]!;
  const b = pts.reduce((best,p) => dist(p,a) > dist(best,a) ? p : best);
  const span = dist(b,a);
  if (!(span > 0 && Number.isFinite(span))) return false;
  // Long chord + widest third point avoids ill-conditioned adjacent samples.
  const u = mul(sub(b,a),1/span);
  const width = (p: P3) => len(cross(u,sub(p,a)));
  const c = pts.reduce((best,p) => width(p) > width(best) ? p : best);
  if (!(width(c) > span * 1e-9)) return false;
  const ac = mul(sub(c,a),1/span);
  const n = norm(cross(u,ac)), v = cross(n,u);
  const denom = 2 * dot(ac,v);
  if (!Number.isFinite(denom) || Math.abs(denom) <= 1e-12) return false;
  const y = (dot(ac,ac) - dot(ac,u)) / denom;
  if (!Number.isFinite(y)) return false;
  const center = add(mul(u,0.5),mul(v,y));
  const radius = len(center);
  if (!Number.isFinite(radius) || radius <= 1e-12) return false;
  const tol = Math.max(radius * 1e-7, 1e-12);
  return pts.every(p => {
    const q = mul(sub(p,a),1/span);
    return Number.isFinite(dot(q,n)) && Math.abs(dot(q,n)) <= tol && Number.isFinite(dist(q,center)) && Math.abs(dist(q,center)-radius) <= tol;
  });
}

/** Display only; never rewrite the source tag or fit an ellipse. */
export function whatCurveLabel(curve: CurveData, zh: boolean) {
  if (!curve || !Array.isArray(curve.points)) return { name: curve?.name || (zh ? "曲线" : "Curve"), type: (curve?.kind || "Curve") + " curve" };
  if (curve.kind === "Arc" && !curve.closed && (curve.cadNonCircularArc || !circularSamples(curve.points.map(toPt)))) {
    return { name: curve.name || (zh ? "曲线" : "Curve"),
      type: zh ? "开放采样曲线（非圆弧）" : "non-circular open sampled curve" };
  }
  if (curve.kind === "Circle" && curve.closed && !circularSamples(curve.points.map(toPt))) {
    return { name: curve.name || (zh ? "曲线" : "Curve"),
      type: zh ? "非圆闭合采样曲线" : "non-circular sampled curve" };
  }
  return { name: curve.name || curve.kind, type: curve.kind + " curve" };
}
