import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "../core/geometry/math";

const TAU = 2 * Math.PI;

// DXF arbitrary-axis algorithm, matching the importer's OCS convention.
export function ocsBasis(n: Pt): [Pt, Pt] {
  if (!Array.isArray(n) || n.length < 3 || !n.every(Number.isFinite)) return [[1,0,0],[0,1,0]];
  const ref: Pt = Math.abs(n[0]) < 1/64 && Math.abs(n[1]) < 1/64 ? [0,1,0] : [0,0,1];
  const v = crossPt(ref,n);
  const len = lengthPt(v);
  if (!Number.isFinite(len) || len <= 0) return [[1,0,0],[0,1,0]];
  const x = scalePt(v,1/len);
  return [x,crossPt(n,x)];
}

// Called only for typed circles/arcs. Infer a candidate from widely separated
// samples in local coordinates, then require every sample at its expected
// angle in 3D. This is not a best fit for a deformed or reordered curve.
export function circularSamples(points: Pt[], closed: boolean, outputPoint: (p: Pt) => Pt) {
  if (!Array.isArray(points) || points.length < 5) return null;
  if (!points.every((p) => Array.isArray(p) && p.length >= 3 && p.every(Number.isFinite))) return null;
  if (typeof outputPoint !== "function") return null;
  const first = points[0], last = points[points.length-1];
  const a = subPt(points[Math.floor(points.length/3)],first);
  const b = subPt(points[Math.floor(2*points.length/3)],first);
  const normal = crossPt(a,b);
  const area = lengthPt(normal);
  if (!(area > 1e-10 * lengthPt(a) * lengthPt(b))) return null;
  const n: Pt = [normal[0]/area, normal[1]/area, normal[2]/area];
  const repeated = lengthPt(subPt(last,first)) <= lengthPt(a)*1e-9;
  const count = points.length - Number(repeated);
  if (count < 5 || (!closed && repeated)) return null;
  const offset = closed && count%2 === 0
    ? scalePt(subPt(points[count/2], first),.5)
    : scalePt(subPt(scalePt(crossPt(b,n), dotPt(a,a)), scalePt(crossPt(a,n), dotPt(b,b))), .5/area);
  const radius = lengthPt(offset);
  if (!(radius > 0 && Number.isFinite(radius))) return null;
  const u = scalePt(offset,-1), v = crossPt(n,u);
  const angle = (p: Pt, x: Pt, y: Pt) => (Math.atan2(dotPt(p,y),dotPt(p,x)) + TAU) % TAU;
  const end = subPt(subPt(last,first),offset);
  const sweep = closed ? TAU : angle(end,u,v);
  if (!closed && (sweep < 1e-7 || sweep > TAU - 1e-7)) return null;
  const step = sweep/(closed ? count : count-1);
  const tolerance = Math.min(1e-7, radius*1e-8);
  for (let i=0; i<points.length; i++) {
    const expected = addPt(scalePt(u, Math.cos(step*i)), scalePt(v, Math.sin(step*i)));
    const actual = subPt(subPt(points[i],first),offset);
    if (!(lengthPt(subPt(actual,expected)) <= tolerance)) return null;
  }
  const [x,y] = ocsBasis(n);
  const center = outputPoint(addPt(first,offset));
  const origin: Pt = [dotPt(center,x),dotPt(center,y),dotPt(center,n)];
  return { origin, radius, normal:n, start:angle(u,x,y), end:angle(end,x,y) };
}

/** A transformed pair of in-plane axes represents a circle only while
 * their norms match and they remain orthogonal. Work in normalized units. */
export function circularAxes(axes?: [Pt, Pt]): boolean {
  if (!axes) return true;
  const [u,v] = axes;
  if (!Array.isArray(u) || !Array.isArray(v) || u.length < 3 || v.length < 3) return false;
  if (![...u,...v].every(Number.isFinite)) return false;
  const a = Math.hypot(...u), b = Math.hypot(...v);
  const largest = Math.max(a,b);
  if (!Number.isFinite(largest) || a <= 0 || b <= 0) return false;
  const eps = 64 * Number.EPSILON;
  const dot = (u[0]/a)*(v[0]/b) + (u[1]/a)*(v[1]/b) + (u[2]/a)*(v[2]/b);
  return Math.abs(a-b)/largest <= eps && Math.abs(dot) <= eps;
}
