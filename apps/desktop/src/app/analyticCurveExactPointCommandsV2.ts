import { parseModelLength } from "../core/measurement";
import { crossPt, cplaneZAxis, dotPt, normalizePt, type CPlaneState } from "../viewport/cplane";
import type { InteractivePreview } from "../types/blueprint";
import type { ExactPointDefinitionV2, ExactPointDraftV2 } from "./exactPointCommandV2";
import { typedExactInputPointV2 } from "./pathExactPointCommandsV2";
import type { Pt } from "./types";

type NurbsControl = [number, number, number, number];
type NurbsCurveCommand = {
  type: "nurbs_curve";
  id: string;
  degree: number;
  knots: number[];
  controls: NurbsControl[];
  closed: boolean;
};

const EPS = 1e-9;
const PREVIEW_SAMPLES = 48;

const plus = (a: Pt, b: Pt): Pt => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const minus = (a: Pt, b: Pt): Pt => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scale = (a: Pt, s: number): Pt => [a[0] * s, a[1] * s, a[2] * s];
const lerp = (a: Pt, b: Pt, t: number): Pt => [
  a[0] + (b[0] - a[0]) * t,
  a[1] + (b[1] - a[1]) * t,
  a[2] + (b[2] - a[2]) * t,
];
const dist = (a: Pt, b: Pt) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const len = (a: Pt) => Math.hypot(a[0], a[1], a[2]);
const finite = (p: Pt) => p.every(Number.isFinite);
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
const withWeight = (p: Pt, w = 1): NurbsControl => [p[0], p[1], p[2], w];

function unitOrNull(v: Pt): Pt | null {
  const l = len(v);
  if (!Number.isFinite(l) || l <= EPS) return null;
  return [v[0] / l, v[1] / l, v[2] / l];
}

/** Build an orthonormal (u, v) frame in the CPlane aligned to `axisVec`. */
function planeBasis(plane: CPlaneState, axisVec: Pt): { u: Pt; v: Pt; n: Pt } | null {
  const u = unitOrNull(axisVec);
  if (!u) return null;
  const pn = cplaneZAxis(plane);
  let vRaw = crossPt(pn, u);
  if (len(vRaw) <= EPS) {
    // Axis is nearly parallel to CPlane normal; fall back to plane X/Y axis.
    vRaw = crossPt(plane.xAxis, u);
    if (len(vRaw) <= EPS) vRaw = crossPt(plane.yAxis, u);
  }
  const v = unitOrNull(vRaw);
  if (!v) return null;
  const n = normalizePt(crossPt(u, v));
  return { u, v, n };
}

/** Determine the gravity/vertical axis for Catenary curves. */
function verticalAxisForPlane(plane: CPlaneState): Pt {
  const z = cplaneZAxis(plane);
  // If the CPlane is horizontal (like World Top), world +Z is up.
  if (Math.abs(z[2]) > 0.9) return [0, 0, 1];
  // In vertical planes (Front/Right), the plane's Y axis points up.
  return normalizePt(plane.yAxis);
}

/** Evaluate a rational NURBS curve using de Boor's algorithm in homogeneous space. */
function evalRationalNurbs(degree: number, knots: readonly number[], controls: readonly NurbsControl[], t: number): Pt {
  const n = controls.length - 1;
  const tMin = knots[degree]!;
  const tMax = knots[n + 1]!;
  const u = clamp(t, tMin, tMax);

  let span = degree;
  if (u >= tMax) {
    span = n;
  } else {
    while (span < n && u >= knots[span + 1]!) span++;
  }

  const d: [number, number, number, number][] = [];
  for (let j = 0; j <= degree; j++) {
    const c = controls[span - degree + j]!;
    const w = c[3];
    d.push([c[0] * w, c[1] * w, c[2] * w, w]);
  }

  for (let r = 1; r <= degree; r++) {
    for (let j = degree; j >= r; j--) {
      const kLeft = knots[span - degree + j]!;
      const kRight = knots[span + 1 + j - r]!;
      const denom = kRight - kLeft;
      const alpha = denom > 0 ? (u - kLeft) / denom : 0;
      const prev = d[j - 1]!;
      const curr = d[j]!;
      d[j] = [
        (1 - alpha) * prev[0] + alpha * curr[0],
        (1 - alpha) * prev[1] + alpha * curr[1],
        (1 - alpha) * prev[2] + alpha * curr[2],
        (1 - alpha) * prev[3] + alpha * curr[3],
      ];
    }
  }
  const h = d[degree]!;
  const w = Math.abs(h[3]) > 1e-15 ? h[3] : 1;
  return [h[0] / w, h[1] / w, h[2] / w];
}

function sampleNurbs(cmd: NurbsCurveCommand, samples = PREVIEW_SAMPLES): Pt[] {
  const tMin = cmd.knots[cmd.degree]!;
  const tMax = cmd.knots[cmd.controls.length]!;
  const pts: Pt[] = [];
  for (let i = 0; i <= samples; i++) {
    const t = tMin + ((tMax - tMin) * i) / samples;
    pts.push(evalRationalNurbs(cmd.degree, cmd.knots, cmd.controls, t));
  }
  return pts;
}

/** Find knot span index for parameter `u` (Piegl & Tiller Algorithm A2.1). */
function findSpan(n: number, p: number, u: number, knots: readonly number[]): number {
  if (u >= knots[n + 1]!) return n;
  if (u <= knots[p]!) return p;
  let low = p;
  let high = n + 1;
  let mid = (low + high) >> 1;
  while (u < knots[mid]! || u >= knots[mid + 1]!) {
    if (u < knots[mid]!) high = mid;
    else low = mid;
    mid = (low + high) >> 1;
  }
  return mid;
}

/** Evaluate nonzero B-spline basis functions N_{span-p..span, p}(u) (Algorithm A2.2). */
function basisFuns(span: number, u: number, p: number, knots: readonly number[]): number[] {
  const N = new Array<number>(p + 1).fill(0);
  const left = new Array<number>(p + 1).fill(0);
  const right = new Array<number>(p + 1).fill(0);
  N[0] = 1;
  for (let j = 1; j <= p; j++) {
    left[j] = u - knots[span + 1 - j]!;
    right[j] = knots[span + j]! - u;
    let saved = 0;
    for (let r = 0; r < j; r++) {
      const denom = right[r + 1]! + left[j - r]!;
      const temp = denom > 0 ? N[r]! / denom : 0;
      N[r] = saved + right[r + 1]! * temp;
      saved = left[j - r]! * temp;
    }
    N[j] = saved;
  }
  return N;
}

/** Solve linear system A * X = B (multiple right-hand sides) via partial-pivoting Gaussian elimination. */
function solveLinearSystem(A: number[][], B: Pt[]): Pt[] | null {
  const n = A.length;
  const M = A.map((row, i) => [...row, B[i]![0], B[i]![1], B[i]![2]]);
  for (let col = 0; col < n; col++) {
    let pivotRow = col;
    let maxVal = Math.abs(M[col]![col]!);
    for (let r = col + 1; r < n; r++) {
      const val = Math.abs(M[r]![col]!);
      if (val > maxVal) {
        maxVal = val;
        pivotRow = r;
      }
    }
    if (maxVal <= 1e-14) return null;
    if (pivotRow !== col) {
      const tmp = M[col]!;
      M[col] = M[pivotRow]!;
      M[pivotRow] = tmp;
    }
    const diag = M[col]![col]!;
    for (let r = col + 1; r < n; r++) {
      const factor = M[r]![col]! / diag;
      if (factor === 0) continue;
      for (let c = col; c < n + 3; c++) {
        M[r]![c]! -= factor * M[col]![c]!;
      }
    }
  }
  const X: Pt[] = Array.from({ length: n }, () => [0, 0, 0]);
  for (let r = n - 1; r >= 0; r--) {
    let sx = M[r]![n]!;
    let sy = M[r]![n + 1]!;
    let sz = M[r]![n + 2]!;
    for (let c = r + 1; c < n; c++) {
      const a = M[r]![c]!;
      sx -= a * X[c]![0];
      sy -= a * X[c]![1];
      sz -= a * X[c]![2];
    }
    const diag = M[r]![r]!;
    X[r] = [sx / diag, sy / diag, sz / diag];
  }
  return X;
}

/** Exact chord-length B-spline interpolation for 2+ 3D points. */
function interpolateBSpline(id: string, pts: readonly Pt[]): NurbsCurveCommand | null {
  const m = pts.length;
  if (m < 2) return null;
  if (m === 2) {
    return {
      type: "nurbs_curve",
      id,
      degree: 1,
      knots: [0, 0, 1, 1],
      controls: [withWeight(pts[0]!), withWeight(pts[1]!)],
      closed: false,
    };
  }

  // Chord-length parameterization
  const uBar: number[] = [0];
  let total = 0;
  for (let i = 1; i < m; i++) {
    const d = dist(pts[i - 1]!, pts[i]!);
    if (!Number.isFinite(d) || d <= EPS) return null;
    total += d;
    uBar.push(total);
  }
  for (let i = 1; i < m - 1; i++) uBar[i]! /= total;
  uBar[m - 1] = 1;

  if (m === 3) {
    // Exact clamped degree-2 quadratic interpolation through Q0, Q1, Q2
    const u1 = clamp(uBar[1]!, 1e-4, 1 - 1e-4);
    const b0 = (1 - u1) * (1 - u1);
    const b1 = 2 * u1 * (1 - u1);
    const b2 = u1 * u1;
    const p1: Pt = [
      (pts[1]![0] - b0 * pts[0]![0] - b2 * pts[2]![0]) / b1,
      (pts[1]![1] - b0 * pts[0]![1] - b2 * pts[2]![1]) / b1,
      (pts[1]![2] - b0 * pts[0]![2] - b2 * pts[2]![2]) / b1,
    ];
    return {
      type: "nurbs_curve",
      id,
      degree: 2,
      knots: [0, 0, 0, 1, 1, 1],
      controls: [withWeight(pts[0]!), withWeight(p1), withWeight(pts[2]!)],
      closed: false,
    };
  }

  // Degree-3 clamped cubic B-spline interpolation (Piegl & Tiller A9.1)
  const degree = 3;
  const n = m - 1;
  const knots: number[] = [0, 0, 0, 0];
  for (let j = 1; j <= n - degree; j++) {
    let sum = 0;
    for (let i = j; i < j + degree; i++) sum += uBar[i]!;
    knots.push(sum / degree);
  }
  knots.push(1, 1, 1, 1);

  const A: number[][] = Array.from({ length: m }, () => new Array<number>(m).fill(0));
  for (let i = 0; i < m; i++) {
    const u = uBar[i]!;
    const span = findSpan(n, degree, u, knots);
    const N = basisFuns(span, u, degree, knots);
    for (let j = 0; j <= degree; j++) {
      A[i]![span - degree + j] = N[j]!;
    }
  }
  const controls = solveLinearSystem(A, [...pts]);
  if (!controls) return null;
  return {
    type: "nurbs_curve",
    id,
    degree,
    knots,
    controls: controls.map(p => withWeight(p, 1)),
    closed: false,
  };
}

/** Parse a keyed numeric option like `e=2.5`, `rho=0.6`, `sag=10`, `length=50`. */
function parseKeyedNumber(raw: string, keys: readonly string[]): number | null {
  const re = new RegExp(`^(?:${keys.join("|")})\\s*=\\s*([+-]?\\d*\\.?\\d+(?:[eE][+-]?\\d+)?)$`, "i");
  const m = re.exec(raw.trim().replace(/^_/, ""));
  if (!m) return null;
  const val = Number(m[1]);
  return Number.isFinite(val) ? val : null;
}

function previewFromCommand(cmd: NurbsCurveCommand | null, markers: Pt[], guides: InteractivePreview["guideLines"] = []): InteractivePreview | null {
  if (!cmd) return markers.length ? { meshes: [], curves: [], markers: markers.map(p => [...p]), guideLines: guides } : null;
  return {
    meshes: [],
    curves: [{ kind: "Nurbs", points: sampleNurbs(cmd).map(([x, y, z]) => ({ x, y, z })), closed: cmd.closed }],
    markers: markers.map(p => [...p]),
    guideLines: guides,
  };
}

// =====================================================================
// 1. Parabola
// =====================================================================

function buildParabolaCommand(
  id: string,
  plane: CPlaneState,
  mode: "vertex" | "focus",
  p0: Pt,
  p1: Pt,
  endPt: Pt,
): NurbsCurveCommand | null {
  if (!finite(p0) || !finite(p1) || !finite(endPt)) return null;
  if (mode === "focus") {
    const focus = p0;
    const vertex = p1;
    const f = dist(focus, vertex);
    if (f <= EPS) return null;
    const basis = planeBasis(plane, minus(focus, vertex));
    if (!basis) return null;
    const rel = minus(endPt, vertex);
    const h = Math.abs(dotPt(rel, basis.v));
    if (h <= EPS) return null;
    const xEnd = (h * h) / (4 * f);
    const pStart = plus(vertex, plus(scale(basis.u, xEnd), scale(basis.v, -h)));
    const pEnd = plus(vertex, plus(scale(basis.u, xEnd), scale(basis.v, h)));
    const pApex = plus(vertex, scale(basis.u, -xEnd));
    return {
      type: "nurbs_curve",
      id,
      degree: 2,
      knots: [0, 0, 0, 1, 1, 1],
      controls: [withWeight(pStart), withWeight(pApex), withWeight(pEnd)],
      closed: false,
    };
  }

  // Default mode: vertex -> axis/direction -> end
  const vertex = p0;
  const basis = planeBasis(plane, minus(p1, vertex));
  if (!basis) return null;
  const rel = minus(endPt, vertex);
  const dx = dotPt(rel, basis.u);
  const dy = Math.abs(dotPt(rel, basis.v));
  if (dx <= EPS || dy <= EPS) return null;
  const pStart = plus(vertex, plus(scale(basis.u, dx), scale(basis.v, -dy)));
  const pEnd = plus(vertex, plus(scale(basis.u, dx), scale(basis.v, dy)));
  const pApex = plus(vertex, scale(basis.u, -dx));
  return {
    type: "nurbs_curve",
    id,
    degree: 2,
    knots: [0, 0, 0, 1, 1, 1],
    controls: [withWeight(pStart), withWeight(pApex), withWeight(pEnd)],
    closed: false,
  };
}

const parabolaDef: ExactPointDefinitionV2 = {
  start(raw, context) {
    const cleaned = raw.trim().replace(/^_/, "");
    const initialMode: "vertex" | "focus" = /^focus$/i.test(cleaned) ? "focus" : "vertex";
    if (cleaned && !/^(focus|vertex)$/i.test(cleaned)) return;

    const make = (points: Pt[], mode: "vertex" | "focus"): ExactPointDraftV2 => {
      const prior = points[points.length - 1];
      const prompt =
        mode === "focus"
          ? points.length === 0
            ? "Parabola (Focus): Focus point"
            : points.length === 1
              ? "Parabola (Focus): Vertex point"
              : "Parabola (Focus): End point of arc"
          : points.length === 0
            ? "Parabola: Vertex point · Focus switches to focus mode"
            : points.length === 1
              ? "Parabola: Axis direction point"
              : "Parabola: End point of arc";
      const add = (pt: Pt) => {
        if (!finite(pt) || (prior && dist(prior, pt) <= EPS)) {
          return { error: "Parabola: pick a distinct finite point." };
        }
        if (points.length === 2) {
          const cmd = buildParabolaCommand(context.id, context.plane, mode, points[0]!, points[1]!, pt);
          if (!cmd) return { error: "Parabola: end point must lie off the axis on the open side of the vertex." };
          return { command: cmd };
        }
        return make([...points, [...pt]], mode);
      };
      return {
        prompt,
        points,
        planePolicy: "plane",
        options: {
          Mode: mode === "focus" ? "Focus" : "Vertex",
          ...(points.length === 0 ? { Focus: mode === "focus" ? "Yes" : "No" } : {}),
          ...(points.length ? { Undo: "" } : {}),
        },
        step(input) {
          if (input.kind === "point") return add(input.point);
          if (input.kind === "finish") return { error: "Parabola: pick all 3 defining points." };
          const text = input.text.trim().replace(/^_/, "");
          if (/^(u|undo)$/i.test(text)) {
            return points.length ? make(points.slice(0, -1), mode) : { error: "Parabola: no point to undo." };
          }
          if (/^focus$/i.test(text) && points.length === 0) return make([], "focus");
          if (/^vertex$/i.test(text) && points.length === 0) return make([], "vertex");
          const pt = typedExactInputPointV2(text, context, prior);
          if (pt) return add(pt);
          return { error: "Parabola: enter coordinates or click a point." };
        },
        preview(cursor) {
          if (!finite(cursor) || points.length === 0) return null;
          if (points.length === 1) {
            return previewFromCommand(null, points, [{ from: points[0]!, to: cursor, dashed: true }]);
          }
          const cmd = buildParabolaCommand(context.id, context.plane, mode, points[0]!, points[1]!, cursor);
          return previewFromCommand(cmd, points, [{ from: points[0]!, to: points[1]!, dashed: true }]);
        },
      };
    };
    return make([], initialMode);
  },
};

// =====================================================================
// 2. Hyperbola
// =====================================================================

function buildHyperbolaCommand(
  id: string,
  plane: CPlaneState,
  center: Pt,
  focus: Pt,
  a: number,
  halfSpanY: number,
): NurbsCurveCommand | null {
  if (!finite(center) || !finite(focus)) return null;
  const c = dist(center, focus);
  if (c <= EPS || a <= EPS || a >= c - EPS || halfSpanY <= EPS) return null;
  const basis = planeBasis(plane, minus(focus, center));
  if (!basis) return null;
  const b = Math.sqrt(c * c - a * a);
  const sinhU = halfSpanY / b;
  const coshU = Math.sqrt(1 + sinhU * sinhU); // strictly > 1
  const xEnd = a * coshU;
  const yEnd = b * sinhU;
  const pStart = plus(center, plus(scale(basis.u, xEnd), scale(basis.v, -yEnd)));
  const pEnd = plus(center, plus(scale(basis.u, xEnd), scale(basis.v, yEnd)));
  const pApex = plus(center, scale(basis.u, a / coshU));
  return {
    type: "nurbs_curve",
    id,
    degree: 2,
    knots: [0, 0, 0, 1, 1, 1],
    controls: [withWeight(pStart, 1), withWeight(pApex, coshU), withWeight(pEnd, 1)],
    closed: false,
  };
}

const hyperbolaDef: ExactPointDefinitionV2 = {
  start(raw, context) {
    if (raw.trim()) return;
    const make = (points: Pt[], semiMajor?: number): ExactPointDraftV2 => {
      const prior = points[points.length - 1];
      const hasA = semiMajor !== undefined;
      const prompt =
        points.length === 0
          ? "Hyperbola: Center point"
          : points.length === 1
            ? "Hyperbola: Focus point"
            : !hasA
              ? "Hyperbola: Vertex point (or e=<eccentricity>)"
              : "Hyperbola: End point of branch (or span=<half-height>, Enter for default)";
      const add = (pt: Pt) => {
        if (!finite(pt) || (prior && dist(prior, pt) <= EPS)) {
          return { error: "Hyperbola: pick a distinct finite point." };
        }
        if (points.length < 2) return make([...points, [...pt]], undefined);
        const center = points[0]!;
        const focus = points[1]!;
        const c = dist(center, focus);
        const basis = planeBasis(context.plane, minus(focus, center));
        if (!basis || c <= EPS) return { error: "Hyperbola: center and focus must be distinct." };
        if (!hasA) {
          const a = Math.abs(dotPt(minus(pt, center), basis.u));
          if (a <= EPS || a >= c - EPS) {
            return { error: "Hyperbola: vertex must lie strictly between center and focus (0 < a < c)." };
          }
          return make([...points, [...pt]], a);
        }
        const halfSpanY = Math.abs(dotPt(minus(pt, center), basis.v));
        const cmd = buildHyperbolaCommand(context.id, context.plane, center, focus, semiMajor, halfSpanY);
        if (!cmd) return { error: "Hyperbola: end point must lie off the transverse axis." };
        return { command: cmd };
      };
      return {
        prompt,
        points,
        canFinish: hasA,
        planePolicy: "plane",
        options: {
          ...(points.length ? { Undo: "" } : {}),
        },
        step(input) {
          if (input.kind === "point") return add(input.point);
          if (input.kind === "finish") {
            if (!hasA || points.length < 2) return { error: "Hyperbola: specify center, focus, and vertex first." };
            const c = dist(points[0]!, points[1]!);
            const b = Math.sqrt(Math.max(EPS, c * c - semiMajor * semiMajor));
            const cmd = buildHyperbolaCommand(context.id, context.plane, points[0]!, points[1]!, semiMajor, b * Math.sinh(1));
            return cmd ? { command: cmd } : { error: "Hyperbola: invalid geometry." };
          }
          const text = input.text.trim().replace(/^_/, "");
          if (/^(u|undo)$/i.test(text)) {
            if (!points.length) return { error: "Hyperbola: no point to undo." };
            if (hasA && points.length === 2) return make(points, undefined);
            return make(points.slice(0, -1), points.length <= 3 ? undefined : semiMajor);
          }
          const ecc = parseKeyedNumber(text, ["e", "ecc", "eccentricity"]);
          if (ecc !== null && points.length >= 2) {
            if (ecc <= 1) return { error: "Hyperbola: eccentricity must be strictly greater than 1." };
            const c = dist(points[0]!, points[1]!);
            return make(points, c / ecc);
          }
          const spanText = /^(?:span|h|height)\s*=\s*(.+)$/i.exec(text.replace(/^_/, ""))?.[1];
          const spanVal = spanText ? parseModelLength(spanText, context.units) : null;
          if (spanVal !== null && hasA && points.length >= 2) {
            if (spanVal <= EPS) return { error: "Hyperbola: span must be positive." };
            const cmd = buildHyperbolaCommand(context.id, context.plane, points[0]!, points[1]!, semiMajor, spanVal);
            return cmd ? { command: cmd } : { error: "Hyperbola: invalid span." };
          }
          const pt = typedExactInputPointV2(text, context, prior);
          if (pt) return add(pt);
          return { error: "Hyperbola: enter coordinates, e=<eccentricity>, or span=<length>." };
        },
        preview(cursor) {
          if (!finite(cursor) || points.length === 0) return null;
          if (points.length === 1) {
            return previewFromCommand(null, points, [{ from: points[0]!, to: cursor, dashed: true }]);
          }
          const center = points[0]!;
          const focus = points[1]!;
          const c = dist(center, focus);
          const basis = planeBasis(context.plane, minus(focus, center));
          if (!basis) return null;
          if (!hasA) {
            const a = Math.abs(dotPt(minus(cursor, center), basis.u));
            const b = a > EPS && a < c - EPS ? Math.sqrt(c * c - a * a) : 0;
            const cmd = b > EPS ? buildHyperbolaCommand(context.id, context.plane, center, focus, a, b * Math.sinh(1)) : null;
            return previewFromCommand(cmd, points, [{ from: center, to: focus, dashed: true }]);
          }
          const halfSpanY = Math.abs(dotPt(minus(cursor, center), basis.v));
          const cmd = buildHyperbolaCommand(context.id, context.plane, center, focus, semiMajor, halfSpanY);
          return previewFromCommand(cmd, points, [{ from: center, to: focus, dashed: true }]);
        },
      };
    };
    return make([]);
  },
};

// =====================================================================
// 3. Catenary
// =====================================================================

const CATENARY_CONTROL_COUNT = 13;

function solveCatenaryParameterFromLength(span: number, dy: number, arcLength: number): number | null {
  const minLen = Math.hypot(span, dy);
  if (arcLength <= minLen + 1e-9 || span <= EPS) return null;
  const target = Math.sqrt(arcLength * arcLength - dy * dy);
  // g(a) = 2a * sinh(span / (2a)) - target, strictly decreasing for a > 0
  let lo = span * 1e-4;
  let hi = Math.max(span, arcLength);
  while (2 * lo * Math.sinh(span / (2 * lo)) < target && lo > 1e-9) lo *= 0.5;
  while (2 * hi * Math.sinh(span / (2 * hi)) > target && hi < 1e9) hi *= 2;
  for (let i = 0; i < 80; i++) {
    const mid = 0.5 * (lo + hi);
    const val = 2 * mid * Math.sinh(span / (2 * mid));
    if (val > target) lo = mid;
    else hi = mid;
    if (Math.abs(hi - lo) <= 1e-12 * Math.max(1, mid)) break;
  }
  return 0.5 * (lo + hi);
}

function catenaryOffsetAndShift(span: number, dy: number, a: number): { x0: number; c: number } {
  const denom = 2 * a * Math.sinh(span / (2 * a));
  const x0 = 0.5 * span - a * Math.asinh(dy / denom);
  const c = -a * Math.cosh(-x0 / a);
  return { x0, c };
}

function solveCatenaryParameterFromSag(span: number, dy: number, targetSag: number): number | null {
  if (targetSag <= EPS || span <= EPS) return null;
  const sagForA = (a: number) => {
    const { x0, c } = catenaryOffsetAndShift(span, dy, a);
    const yMid = a * Math.cosh((0.5 * span - x0) / a) + c;
    return 0.5 * dy - yMid;
  };
  let lo = span * 1e-3;
  let hi = Math.max(span * 2, span * span / (4 * targetSag));
  while (sagForA(lo) < targetSag && lo > 1e-9) lo *= 0.5;
  while (sagForA(hi) > targetSag && hi < 1e9) hi *= 2;
  for (let i = 0; i < 80; i++) {
    const mid = 0.5 * (lo + hi);
    if (sagForA(mid) > targetSag) lo = mid;
    else hi = mid;
    if (Math.abs(hi - lo) <= 1e-12 * Math.max(1, mid)) break;
  }
  return 0.5 * (lo + hi);
}

function buildCatenaryCommand(
  id: string,
  plane: CPlaneState,
  start: Pt,
  end: Pt,
  spec: { kind: "sag"; value: number } | { kind: "length"; value: number } | { kind: "point"; point: Pt },
): NurbsCurveCommand | null {
  if (!finite(start) || !finite(end)) return null;
  const up = verticalAxisForPlane(plane);
  const delta = minus(end, start);
  const dy = dotPt(delta, up);
  const hVec = minus(delta, scale(up, dy));
  const span = len(hVec);
  if (span <= EPS) return null;
  const hUnit = scale(hVec, 1 / span);

  let targetSag: number | null = null;
  let a: number | null = null;
  if (spec.kind === "length") {
    a = solveCatenaryParameterFromLength(span, dy, spec.value);
  } else if (spec.kind === "sag") {
    targetSag = spec.value;
    a = solveCatenaryParameterFromSag(span, dy, targetSag);
  } else {
    if (!finite(spec.point)) return null;
    const rel = minus(spec.point, start);
    const px = clamp(dotPt(rel, hUnit), 0.05 * span, 0.95 * span);
    const py = dotPt(rel, up);
    const chordYAtPx = (px / span) * dy;
    const drop = chordYAtPx - py;
    if (drop <= EPS) return null;
    // Solve for a such that y(px) === py
    const dropForA = (cand: number) => {
      const { x0, c } = catenaryOffsetAndShift(span, dy, cand);
      return chordYAtPx - (cand * Math.cosh((px - x0) / cand) + c);
    };
    let lo = span * 1e-3;
    let hi = Math.max(span * 4, (span * span) / (4 * drop));
    while (dropForA(lo) < drop && lo > 1e-9) lo *= 0.5;
    while (dropForA(hi) > drop && hi < 1e9) hi *= 2;
    for (let i = 0; i < 80; i++) {
      const mid = 0.5 * (lo + hi);
      if (dropForA(mid) > drop) lo = mid;
      else hi = mid;
      if (Math.abs(hi - lo) <= 1e-12 * Math.max(1, mid)) break;
    }
    a = 0.5 * (lo + hi);
  }
  if (!a || !Number.isFinite(a) || a <= EPS) return null;

  const { x0, c } = catenaryOffsetAndShift(span, dy, a);
  const degree = 3;
  const numControls = CATENARY_CONTROL_COUNT; // 13
  const numSpans = numControls - degree; // 10
  // Clamped uniform knots of length 13 + 3 + 1 = 17
  const knots: number[] = [0, 0, 0, 0];
  for (let i = 1; i < numSpans; i++) knots.push(i / numSpans);
  knots.push(1, 1, 1, 1);

  // Sample 13 points along the exact catenary and fit via exact B-spline interpolation on the uniform knot vector.
  const uSamples: number[] = [];
  const samples: Pt[] = [];
  for (let i = 0; i < numControls; i++) {
    const u = i / (numControls - 1);
    uSamples.push(u);
    const x = u * span;
    const y = a * Math.cosh((x - x0) / a) + c;
    samples.push(plus(start, plus(scale(hUnit, x), scale(up, y))));
  }

  const A: number[][] = Array.from({ length: numControls }, () => new Array<number>(numControls).fill(0));
  for (let i = 0; i < numControls; i++) {
    const u = uSamples[i]!;
    const sp = findSpan(numControls - 1, degree, u, knots);
    const N = basisFuns(sp, u, degree, knots);
    for (let j = 0; j <= degree; j++) {
      A[i]![sp - degree + j] = N[j]!;
    }
  }
  const controls = solveLinearSystem(A, samples);
  if (!controls) return null;

  return {
    type: "nurbs_curve",
    id,
    degree,
    knots,
    controls: controls.map(p => withWeight(p, 1)),
    closed: false,
  };
}

const catenaryDef: ExactPointDefinitionV2 = {
  start(raw, context) {
    if (raw.trim()) return;
    const make = (points: Pt[]): ExactPointDraftV2 => {
      const prior = points[points.length - 1];
      const prompt =
        points.length === 0
          ? "Catenary: Start point"
          : points.length === 1
            ? "Catenary: End point"
            : "Catenary: Sag/low point (or sag=<value>, length=<value>)";
      const add = (pt: Pt) => {
        if (!finite(pt) || (prior && dist(prior, pt) <= EPS)) {
          return { error: "Catenary: pick a distinct finite point." };
        }
        if (points.length === 2) {
          const cmd = buildCatenaryCommand(context.id, context.plane, points[0]!, points[1]!, { kind: "point", point: pt });
          if (!cmd) return { error: "Catenary: low point must lie below the chord connecting start and end." };
          return { command: cmd };
        }
        return make([...points, [...pt]]);
      };
      return {
        prompt,
        points,
        planePolicy: "free",
        options: { ...(points.length ? { Undo: "" } : {}) },
        step(input) {
          if (input.kind === "point") return add(input.point);
          if (input.kind === "finish") return { error: "Catenary: specify start, end, and sag/low point." };
          const text = input.text.trim().replace(/^_/, "");
          if (/^(u|undo)$/i.test(text)) {
            return points.length ? make(points.slice(0, -1)) : { error: "Catenary: no point to undo." };
          }
          if (points.length === 2) {
            const sagRaw = /^sag\s*=\s*(.+)$/i.exec(text)?.[1];
            if (sagRaw) {
              const sag = parseModelLength(sagRaw, context.units);
              if (sag === null || sag <= EPS) return { error: "Catenary: sag must be a positive length." };
              const cmd = buildCatenaryCommand(context.id, context.plane, points[0]!, points[1]!, { kind: "sag", value: sag });
              return cmd ? { command: cmd } : { error: "Catenary: could not solve for requested sag." };
            }
            const lenRaw = /^(?:len|length)\s*=\s*(.+)$/i.exec(text)?.[1];
            if (lenRaw) {
              const arcLen = parseModelLength(lenRaw, context.units);
              if (arcLen === null || arcLen <= dist(points[0]!, points[1]!)) {
                return { error: "Catenary: length must exceed the straight-line distance between endpoints." };
              }
              const cmd = buildCatenaryCommand(context.id, context.plane, points[0]!, points[1]!, { kind: "length", value: arcLen });
              return cmd ? { command: cmd } : { error: "Catenary: could not solve for requested length." };
            }
          }
          const pt = typedExactInputPointV2(text, context, prior);
          if (pt) return add(pt);
          return { error: "Catenary: enter coordinates, sag=<length>, or length=<length>." };
        },
        preview(cursor) {
          if (!finite(cursor) || points.length === 0) return null;
          if (points.length === 1) {
            return previewFromCommand(null, points, [{ from: points[0]!, to: cursor, dashed: true }]);
          }
          const cmd = buildCatenaryCommand(context.id, context.plane, points[0]!, points[1]!, { kind: "point", point: cursor });
          return previewFromCommand(cmd, points, [{ from: points[0]!, to: points[1]!, dashed: true }]);
        },
      };
    };
    return make([]);
  },
};

// =====================================================================
// 4. Conic
// =====================================================================

function buildConicCommand(id: string, p0: Pt, p1: Pt, p2: Pt, rhoRaw: number): NurbsCurveCommand {
  const rho = clamp(Number.isFinite(rhoRaw) ? rhoRaw : 0.5, 0.01, 0.99);
  const w1 = rho / (1 - rho);
  return {
    type: "nurbs_curve",
    id,
    degree: 2,
    knots: [0, 0, 0, 1, 1, 1],
    controls: [withWeight(p0, 1), withWeight(p1, w1), withWeight(p2, 1)],
    closed: false,
  };
}

function rhoFromThroughPoint(p0: Pt, p1: Pt, p2: Pt, through: Pt): number {
  const mid = lerp(p0, p2, 0.5);
  const axis = minus(p1, mid);
  const denom = dotPt(axis, axis);
  if (denom <= EPS) return 0.5;
  const proj = dotPt(minus(through, mid), axis) / denom;
  return clamp(proj, 0.01, 0.99);
}

/** Closest-approach intersection of two 3D lines L1: p0 + s*d0 and L2: p1 + u*d1. */
function intersectLines(p0: Pt, d0: Pt, p1: Pt, d1: Pt): Pt | null {
  const u = unitOrNull(d0);
  const v = unitOrNull(d1);
  if (!u || !v) return null;
  const b = dotPt(u, v);
  const denom = 1 - b * b;
  if (denom <= 1e-6) return null; // nearly parallel
  const w0 = minus(p0, p1);
  const d = dotPt(u, w0);
  const e = dotPt(v, w0);
  const s = (b * e - d) / denom;
  const t = (e - b * d) / denom;
  const q0 = plus(p0, scale(u, s));
  const q1 = plus(p1, scale(v, t));
  return lerp(q0, q1, 0.5);
}

const conicDef: ExactPointDefinitionV2 = {
  start(raw, context) {
    const cleaned = raw.trim().replace(/^_/, "");
    const initialTangent = /^tangent$/i.test(cleaned);
    if (cleaned && !/^(tangent|default)$/i.test(cleaned)) return;

    const make = (points: Pt[], tangentMode: boolean): ExactPointDraftV2 => {
      const prior = points[points.length - 1];
      const apexIndex = tangentMode ? 4 : 3;
      const canFinish = points.length === apexIndex;
      const resolveTriangle = (): [Pt, Pt, Pt] | null => {
        if (!tangentMode) {
          if (points.length < 3) return null;
          return [points[0]!, points[2]!, points[1]!]; // [start, apex, end]
        }
        if (points.length < 4) return null;
        const apex = intersectLines(points[0]!, minus(points[1]!, points[0]!), points[2]!, minus(points[3]!, points[2]!));
        if (!apex) return null;
        return [points[0]!, apex, points[2]!];
      };
      const prompt = tangentMode
        ? [
            "Conic (Tangent): Start point",
            "Conic (Tangent): First tangent direction point",
            "Conic (Tangent): End point",
            "Conic (Tangent): Second tangent direction point",
            "Conic (Tangent): Through point or rho=<0.01..0.99> · Enter uses 0.5",
          ][Math.min(points.length, 4)]!
        : [
            "Conic: Start point · Tangent switches to tangent mode",
            "Conic: End point",
            "Conic: Apex (control) point",
            "Conic: Through point or rho=<0.01..0.99> · Enter uses 0.5",
          ][Math.min(points.length, 3)]!;
      const add = (pt: Pt) => {
        if (!finite(pt) || (prior && dist(prior, pt) <= EPS)) {
          return { error: "Conic: pick a distinct finite point." };
        }
        if (points.length === apexIndex) {
          const tri = resolveTriangle();
          if (!tri) return { error: "Conic: tangent lines are parallel or degenerate." };
          const rho = rhoFromThroughPoint(tri[0], tri[1], tri[2], pt);
          return { command: buildConicCommand(context.id, tri[0], tri[1], tri[2], rho) };
        }
        if (tangentMode && points.length === 3) {
          const apex = intersectLines(points[0]!, minus(points[1]!, points[0]!), points[2]!, minus(pt, points[2]!));
          if (!apex) return { error: "Conic: tangent lines are parallel; pick a different direction." };
        }
        return make([...points, [...pt]], tangentMode);
      };
      return {
        prompt,
        points,
        canFinish,
        planePolicy: "plane",
        options: {
          Mode: tangentMode ? "Tangent" : "Apex",
          ...(points.length === 0 ? { Tangent: tangentMode ? "Yes" : "No" } : {}),
          ...(points.length ? { Undo: "" } : {}),
        },
        step(input) {
          if (input.kind === "point") return add(input.point);
          if (input.kind === "finish") {
            const tri = resolveTriangle();
            if (!tri) return { error: "Conic: define start, end, and apex/tangents first." };
            return { command: buildConicCommand(context.id, tri[0], tri[1], tri[2], 0.5) };
          }
          const text = input.text.trim().replace(/^_/, "");
          if (/^(u|undo)$/i.test(text)) {
            return points.length ? make(points.slice(0, -1), tangentMode) : { error: "Conic: no point to undo." };
          }
          if (/^tangent$/i.test(text) && points.length === 0) return make([], true);
          if (points.length === apexIndex) {
            const rhoVal = parseKeyedNumber(text, ["rho", "r"]);
            const bare = /^[+-]?\d*\.?\d+(?:[eE][+-]?\d+)?$/.test(text) ? Number(text) : null;
            const rho = rhoVal ?? bare;
            if (rho !== null && Number.isFinite(rho)) {
              const tri = resolveTriangle();
              if (!tri) return { error: "Conic: invalid tangent intersection." };
              return { command: buildConicCommand(context.id, tri[0], tri[1], tri[2], rho) };
            }
          }
          const pt = typedExactInputPointV2(text, context, prior);
          if (pt) return add(pt);
          return { error: "Conic: enter coordinates or rho=<value>." };
        },
        preview(cursor) {
          if (!finite(cursor) || points.length === 0) return null;
          if (points.length === apexIndex) {
            const tri = resolveTriangle();
            if (!tri) return null;
            const rho = rhoFromThroughPoint(tri[0], tri[1], tri[2], cursor);
            return previewFromCommand(buildConicCommand(context.id, tri[0], tri[1], tri[2], rho), points, [
              { from: tri[0], to: tri[1], dashed: true },
              { from: tri[1], to: tri[2], dashed: true },
            ]);
          }
          return previewFromCommand(null, points, [{ from: prior!, to: cursor, dashed: true }]);
        },
      };
    };
    return make([], initialTangent);
  },
};

// =====================================================================
// 5. HandleCurve (piecewise cubic Bezier handle chain)
// =====================================================================

function buildHandleCurveCommand(id: string, points: readonly Pt[]): NurbsCurveCommand | null {
  // points layout: [A0, H0, A1, H1, A2, (optional H2), ...]
  // Need at least A0, H0, A1 (3 points => 1 cubic segment)
  if (points.length < 3) return null;
  const numAnchors = Math.ceil(points.length / 2);
  const k = numAnchors - 1; // number of cubic segments
  if (k < 1) return null;

  const controls: NurbsControl[] = [];
  for (let i = 0; i < k; i++) {
    const a0 = points[2 * i]!;
    const h0 = points[2 * i + 1]!;
    const a1 = points[2 * i + 2]!;
    const h1 = points[2 * i + 3]; // may be undefined for final anchor
    const c1 = h0;
    const c2 = h1 ? minus(scale(a1, 2), h1) : a1;
    if (i === 0) controls.push(withWeight(a0, 1));
    controls.push(withWeight(c1, 1), withWeight(c2, 1), withWeight(a1, 1));
  }

  // Clamped piecewise cubic knot vector:
  // [0,0,0,0, 1,1,1, 2,2,2, ..., k-1,k-1,k-1, k,k,k,k]
  // Interior knot multiplicity is 3 (< 4 = degree + 1).
  const knots: number[] = [0, 0, 0, 0];
  for (let i = 1; i < k; i++) knots.push(i, i, i);
  knots.push(k, k, k, k);

  return {
    type: "nurbs_curve",
    id,
    degree: 3,
    knots,
    controls,
    closed: false,
  };
}

const handleCurveDef: ExactPointDefinitionV2 = {
  start(raw, context) {
    if (raw.trim()) return;
    const make = (points: Pt[]): ExactPointDraftV2 => {
      const prior = points[points.length - 1];
      const expectTangent = points.length % 2 === 1;
      const segments = Math.max(0, Math.ceil(points.length / 2) - 1);
      const canFinish = segments >= 1;
      const prompt =
        points.length === 0
          ? "HandleCurve: First anchor point"
          : expectTangent
            ? `HandleCurve: Tangent handle for anchor ${Math.floor(points.length / 2) + 1}${canFinish ? " · Enter finishes" : ""}`
            : `HandleCurve: Anchor ${points.length / 2 + 1}${canFinish ? " · Enter finishes" : ""}`;
      const add = (pt: Pt) => {
        if (!finite(pt) || (prior && dist(prior, pt) <= EPS)) {
          return { error: "HandleCurve: pick a distinct finite point." };
        }
        return make([...points, [...pt]]);
      };
      return {
        prompt,
        points,
        canFinish,
        planePolicy: "free",
        options: { ...(points.length ? { Undo: "" } : {}) },
        step(input) {
          if (input.kind === "point") return add(input.point);
          if (input.kind === "finish") {
            const cmd = buildHandleCurveCommand(context.id, points);
            return cmd ? { command: cmd } : { error: "HandleCurve: place at least 1 segment (anchor, handle, anchor)." };
          }
          const text = input.text.trim().replace(/^_/, "");
          if (/^(u|undo)$/i.test(text)) {
            return points.length ? make(points.slice(0, -1)) : { error: "HandleCurve: no point to undo." };
          }
          const pt = typedExactInputPointV2(text, context, prior);
          if (pt) return add(pt);
          return { error: "HandleCurve: enter coordinates or press Enter to finish." };
        },
        preview(cursor) {
          if (!finite(cursor) || points.length === 0) return null;
          const cmd = buildHandleCurveCommand(context.id, [...points, cursor]);
          const guides: InteractivePreview["guideLines"] = [];
          for (let i = 0; i + 1 < points.length; i += 2) {
            guides.push({ from: points[i]!, to: points[i + 1]!, dashed: true });
          }
          if (expectTangent) guides.push({ from: points[points.length - 1]!, to: cursor, dashed: true });
          return previewFromCommand(cmd, points, guides);
        },
      };
    };
    return make([]);
  },
};

// =====================================================================
// 6. CurveThroughPt (exact chord-length B-spline interpolation)
// =====================================================================

const curveThroughPtDef: ExactPointDefinitionV2 = {
  start(raw, context) {
    if (raw.trim()) return;
    const make = (points: Pt[]): ExactPointDraftV2 => {
      const prior = points[points.length - 1];
      const canFinish = points.length >= 2;
      const prompt =
        points.length === 0
          ? "CurveThroughPt: First point to interpolate"
          : `CurveThroughPt: Next point (${points.length} picked)${canFinish ? " · Enter finishes" : ""}`;
      const add = (pt: Pt) => {
        if (!finite(pt) || (prior && dist(prior, pt) <= EPS)) {
          return { error: "CurveThroughPt: pick a distinct finite point." };
        }
        return make([...points, [...pt]]);
      };
      return {
        prompt,
        points,
        canFinish,
        planePolicy: "free",
        options: { ...(points.length ? { Undo: "" } : {}) },
        step(input) {
          if (input.kind === "point") return add(input.point);
          if (input.kind === "finish") {
            const cmd = interpolateBSpline(context.id, points);
            return cmd ? { command: cmd } : { error: "CurveThroughPt: pick at least 2 distinct points." };
          }
          const text = input.text.trim().replace(/^_/, "");
          if (/^(u|undo)$/i.test(text)) {
            return points.length ? make(points.slice(0, -1)) : { error: "CurveThroughPt: no point to undo." };
          }
          const pt = typedExactInputPointV2(text, context, prior);
          if (pt) return add(pt);
          return { error: "CurveThroughPt: enter coordinates or press Enter to finish." };
        },
        preview(cursor) {
          if (!finite(cursor) || points.length === 0) return null;
          const cmd =
            dist(prior!, cursor) > EPS
              ? interpolateBSpline(context.id, [...points, cursor])
              : interpolateBSpline(context.id, points);
          return previewFromCommand(cmd, points, [{ from: prior!, to: cursor, dashed: true }]);
        },
      };
    };
    return make([]);
  },
};

export const analyticCurveExactPointCommandsV2: Readonly<Record<string, ExactPointDefinitionV2>> = {
  Parabola: parabolaDef,
  Hyperbola: hyperbolaDef,
  Catenary: catenaryDef,
  Conic: conicDef,
  HandleCurve: handleCurveDef,
  CurveThroughPt: curveThroughPtDef,
};
