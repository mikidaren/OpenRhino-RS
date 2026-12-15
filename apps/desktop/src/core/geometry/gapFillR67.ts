/*
 * Wave R6-7B: Rhino 6.0 Curves, Surfaces & Holes (~90 commands).
 *
 * Clean, self-contained geometry/analysis handlers for the browser-preview
 * fallback, behind a single dispatcher:
 *
 *   executeGapFillR67Command(cmdLower, rawArgs, ctx): boolean
 *
 * App.tsx stays minimal: it builds the ctx from its scene refs/helpers and
 * returns early when the dispatcher claims the command. Pure kernels
 * (Catmull-Rom sampling, catenary/parabola/hyperbola generators, closest
 * point queries, plane clipping, round-hole cutting, ...) are exported so
 * they can be unit-checked without the React shell.
 */
import type { CurveData, DisplayMode, TriMeshData, Vec3 } from "../../types/blueprint";
import type { AnalysisOverlayState } from "../../viewport/analysisModes";
import {
  addPt,
  centroidPt,
  cloneCurve,
  cloneMesh,
  copyPt,
  crossPt,
  dotPt,
  emptyMeshData,
  lengthPt,
  normalizePt,
  scalePt,
  subPt,
  toPt,
  toVec3,
} from "./math";
import type { Pt } from "./math";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { extrudePlanarSurface } from "./extrudePlanarSurface";
import { addEdge, addQuad, addTri, meshTriangles, pipeCurveMesh } from "./meshBuilders";

/* ===================================================================== */
/* Context (supplied by App.tsx)                                          */
/* ===================================================================== */

export type GapFillLogKind = "command" | "info" | "result" | "error";

type MeshSource = TriMeshData[] | (() => TriMeshData[]);
type CurveSource = CurveData[] | (() => CurveData[]);

export interface GapFillR67Ctx {
  /** Parsed command options (catalog defaults already merged by the parser). */
  options?: Record<string, string>;
  /** All candidate meshes (scene + blueprint result), or a getter. */
  meshes?: MeshSource;
  /** Scene meshes backing store (array form is also mutated by fallbacks). */
  sceneMeshes?: MeshSource;
  selectedMeshes?: MeshSource;
  curves?: CurveSource;
  sceneCurves?: CurveSource;
  selectedCurves?: CurveSource;
  selectedCurve?: CurveData | null | (() => CurveData | null);
  cursor?: Pt;
  addMesh?: (mesh: TriMeshData, label: string) => void;
  addMeshes?: (meshes: TriMeshData[], label: string) => void;
  addCurve?: (curve: CurveData, label: string) => void;
  addCurves?: (curves: CurveData[], label: string) => void;
  updateMesh?: (mesh: TriMeshData) => void;
  updateMeshes?: (meshes: TriMeshData[]) => void;
  updateCurve?: (curve: CurveData) => void;
  updateCurves?: (curves: CurveData[]) => void;
  removeCurves?: (ids: string[]) => void;
  removeMeshes?: (ids: string[]) => void;
  setDisplayMode?: (mode: DisplayMode) => void;
  setOverlays?: (patch: Partial<AnalysisOverlayState>) => void;
  log?: (kind: GapFillLogKind, text: string) => void;
}

interface NormCtx {
  options: Record<string, string>;
  meshes(): TriMeshData[];
  selectedMeshes(): TriMeshData[];
  curves(): CurveData[];
  selectedCurves(): CurveData[];
  selectedCurve(): CurveData | null;
  cursor: Pt;
  addMesh(mesh: TriMeshData, label: string): void;
  addCurve(curve: CurveData, label: string): void;
  addCurves(curves: CurveData[], label: string): void;
  updateMesh(mesh: TriMeshData): void;
  updateCurve(curve: CurveData): void;
  removeCurves(ids: string[]): void;
  removeMeshes(ids: string[]): void;
  setDisplayMode(mode: DisplayMode): void;
  setOverlays(patch: Partial<AnalysisOverlayState>): void;
  log(kind: GapFillLogKind, text: string): void;
}

function asArray<T>(source: T[] | (() => T[]) | undefined): T[] {
  if (!source) return [];
  return typeof source === "function" ? (source as () => T[])() : source;
}

function genId(prefix: string): string {
  return `${prefix}_${Math.random().toString(36).slice(2, 10)}`;
}

function normalizeCtx(ctx: GapFillR67Ctx): NormCtx {
  const bag = ctx as unknown as Record<string, unknown>;
  const pickFn = (keys: string[]): ((...args: never[]) => unknown) | undefined => {
    for (const key of keys) {
      const v = bag[key];
      if (typeof v === "function") return v as (...args: never[]) => unknown;
    }
    return undefined;
  };
  const meshesSrc = (ctx.meshes ?? ctx.sceneMeshes) as MeshSource | undefined;
  const curvesSrc = (ctx.curves ?? ctx.sceneCurves) as CurveSource | undefined;
  const sceneMeshArr: TriMeshData[] = Array.isArray(ctx.sceneMeshes) ? ctx.sceneMeshes : [];
  const sceneCurveArr: CurveData[] = Array.isArray(ctx.sceneCurves) ? ctx.sceneCurves : [];
  const logFn = pickFn(["log", "addLog"]);
  const addMeshFn = pickFn(["addMesh", "pushMesh", "createMesh", "finishCreatedMesh"]);
  const addCurveFn = pickFn(["addCurve", "pushCurve", "createCurve", "finishCreatedCurve"]);
  const addCurvesFn = pickFn(["addCurves", "pushCurves"]);
  const cursorRaw = bag["cursor"] ?? bag["cursorPoint"] ?? bag["hoverPoint"];

  const norm: NormCtx = {
    options: ctx.options ?? {},
    cursor: Array.isArray(cursorRaw) && cursorRaw.length >= 3 ? (cursorRaw as Pt) : [0, 0, 0],
    meshes: () => asArray(meshesSrc),
    selectedMeshes: () => asArray(ctx.selectedMeshes),
    curves: () => asArray(curvesSrc),
    selectedCurves: () => asArray(ctx.selectedCurves),
    selectedCurve: () => {
      const sc = ctx.selectedCurve;
      if (typeof sc === "function") return (sc as () => CurveData | null)();
      if (sc) return sc;
      const sel = asArray(ctx.selectedCurves);
      if (sel[0]) return sel[0];
      const all = asArray(curvesSrc);
      return all.length > 0 ? (all[all.length - 1] as CurveData) : null;
    },
    addMesh(mesh, label) {
      if (addMeshFn) {
        addMeshFn(mesh as never, label as never);
        return;
      }
      if (!mesh.id) mesh.id = genId("mesh");
      if (!mesh.name) mesh.name = label;
      sceneMeshArr.push(mesh);
    },
    addCurve(curve, _label) {
      if (addCurveFn) {
        addCurveFn(curve as never, _label as never);
        return;
      }
      if (!curve.id) curve.id = genId("crv");
      sceneCurveArr.push(curve);
    },
    addCurves(curves, label) {
      if (addCurvesFn) {
        addCurvesFn(curves as never, label as never);
        return;
      }
      curves.forEach((c) => norm.addCurve(c, label));
    },
    updateMesh(mesh) {
      const fn = pickFn(["updateMesh", "replaceMesh", "updateMeshes"]);
      if (fn) {
        fn(mesh as never);
        return;
      }
      const i = sceneMeshArr.findIndex((m) => m.id === mesh.id);
      if (i >= 0) sceneMeshArr[i] = mesh;
      else sceneMeshArr.push(mesh);
    },
    updateCurve(curve) {
      const fn = pickFn(["updateCurve", "replaceCurve", "updateCurves"]);
      if (fn) {
        fn(curve as never);
        return;
      }
      const i = sceneCurveArr.findIndex((c) => c.id === curve.id);
      if (i >= 0) sceneCurveArr[i] = curve;
      else sceneCurveArr.push(curve);
    },
    removeCurves(ids) {
      const fn = pickFn(["removeCurves", "deleteCurves"]);
      if (fn) {
        fn(ids as never);
        return;
      }
      for (let i = sceneCurveArr.length - 1; i >= 0; i -= 1) {
        if (ids.includes(sceneCurveArr[i]?.id ?? "")) sceneCurveArr.splice(i, 1);
      }
    },
    removeMeshes(ids) {
      const fn = pickFn(["removeMeshes", "deleteMeshes"]);
      if (fn) {
        fn(ids as never);
        return;
      }
      for (let i = sceneMeshArr.length - 1; i >= 0; i -= 1) {
        if (ids.includes(sceneMeshArr[i]?.id ?? "")) sceneMeshArr.splice(i, 1);
      }
    },
    setDisplayMode(mode) {
      const fn = pickFn(["setDisplayMode"]);
      if (fn) fn(mode as never);
    },
    setOverlays(patch) {
      const fn = pickFn(["setOverlays", "setAnalysisOverlays"]);
      if (fn) fn(patch as never);
    },
    log(kind, text) {
      if (logFn) logFn(kind as never, text as never);
    },
  };
  return norm;
}

/* ===================================================================== */
/* Option parsing                                                         */
/* ===================================================================== */

class Opts {
  constructor(
    private readonly ctx: NormCtx,
    private readonly rawArgs: string,
  ) {}

  private raw(keys: string[]): string | undefined {
    const entries = Object.entries(this.ctx.options);
    for (const key of keys) {
      const needle = key.toLowerCase();
      const hit = entries.find(([k]) => k.toLowerCase() === needle);
      if (hit) return hit[1];
    }
    return undefined;
  }

  num(keys: string[], fallback: number): number {
    const v = this.raw(keys);
    if (v === undefined) return fallback;
    const n = Number.parseFloat(v);
    return Number.isFinite(n) ? n : fallback;
  }

  vec(keys: string[], fallback: Pt): Pt {
    const v = this.raw(keys);
    if (v === undefined) return [...fallback] as Pt;
    const parts = v.split(",").map((s) => Number.parseFloat(s.trim()));
    if (parts.length >= 3 && parts.every(Number.isFinite)) {
      return [parts[0] as number, parts[1] as number, parts[2] as number];
    }
    const single = Number.parseFloat(v);
    if (Number.isFinite(single)) return [single, fallback[1], fallback[2]];
    return [...fallback] as Pt;
  }

  /** Vector option, but `fallback` when the value still equals the catalog default. */
  vecUnlessDefault(keys: string[], defaultVec: Pt, fallback: Pt): Pt {
    const v = this.vec(keys, defaultVec);
    const same =
      Math.abs(v[0] - defaultVec[0]) < 1e-12 &&
      Math.abs(v[1] - defaultVec[1]) < 1e-12 &&
      Math.abs(v[2] - defaultVec[2]) < 1e-12;
    return same ? [...fallback] as Pt : v;
  }

  str(keys: string[], fallback: string): string {
    const v = this.raw(keys);
    return v === undefined || v.trim() === "" ? fallback : v.trim();
  }

  bool(keys: string[], fallback: boolean): boolean {
    const v = this.raw(keys);
    if (v === undefined) return fallback;
    const t = v.trim().toLowerCase();
    if (t === "true" || t === "1" || t === "yes" || t === "on") return true;
    if (t === "false" || t === "0" || t === "no" || t === "off") return false;
    return fallback;
  }

  has(key: string): boolean {
    return new RegExp(`(^|\\s)\\(?${key}\\s*=`, "i").test(this.rawArgs);
  }

  /** Explicit `Points=x,y,z;x,y,z` (or positional ArgN vec3 tokens) from the command line. */
  points(): Pt[] {
    if (this.has("Points")) {
      const parsed = parsePointList(this.raw(["Points"]) ?? "");
      if (parsed.length > 0) return parsed;
    }
    const positional: Pt[] = [];
    const entries = Object.entries(this.ctx.options)
      .filter(([k]) => /^Arg\d+$/i.test(k))
      .sort((a, b) => Number(a[0].slice(3)) - Number(b[0].slice(3)));
    for (const [, v] of entries) {
      const parts = v.split(",").map((s) => Number.parseFloat(s.trim()));
      if (parts.length >= 3 && parts.every(Number.isFinite)) {
        positional.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    }
    if (positional.length >= 2) return positional;
    const fromOpt = parsePointList(this.raw(["Points", "ControlPoints", "Pts"]) ?? "");
    return fromOpt;
  }
}

export function parsePointList(text: string): Pt[] {
  const out: Pt[] = [];
  for (const chunk of text.split(";")) {
    const parts = chunk.split(",").map((s) => Number.parseFloat(s.trim()));
    if (parts.length >= 3 && parts.slice(0, 3).every(Number.isFinite)) {
      out.push([parts[0] as number, parts[1] as number, parts[2] as number]);
    }
  }
  return out;
}

/* ===================================================================== */
/* Small numeric / formatting helpers                                     */
/* ===================================================================== */

const fmt = (n: number): string => (Number.isFinite(n) ? n.toFixed(2) : "0.00");
const fmtP = (p: Pt): string => `${fmt(p[0])}, ${fmt(p[1])}, ${fmt(p[2])}`;
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const clampInt = (v: number, lo: number, hi: number): number =>
  Math.min(hi, Math.max(lo, Math.round(Number.isFinite(v) ? v : lo)));

function dist(a: Pt, b: Pt): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

function quantKey(p: Pt, tol = 1e-4): string {
  return `${Math.round(p[0] / tol)},${Math.round(p[1] / tol)},${Math.round(p[2] / tol)}`;
}

function samePoint(a: Pt, b: Pt, tol = 1e-3): boolean {
  return dist(a, b) <= tol;
}

function curvePts(curve: CurveData): Pt[] {
  return curve.points.map(toPt);
}

function makeCurve(pts: Pt[], name: string, kind: CurveData["kind"], closed = false): CurveData {
  return { name, points: pts.map(toVec3), closed, kind };
}

function cloneCurvePts(curve: CurveData, pts: Pt[], closed?: boolean, name?: string): CurveData {
  const out = cloneCurve(curve);
  out.points = pts.map(toVec3);
  if (closed !== undefined) out.closed = closed;
  if (name) out.name = name;
  return out;
}

/** Frame (normal, binormal) for a tangent, stable against a preferred up. */
function frameFor(tangent: Pt, upHint: Pt = [0, 0, 1]): { n: Pt; b: Pt } {
  const t = normalizePt(tangent, [1, 0, 0]);
  let up = upHint;
  if (Math.abs(dotPt(t, normalizePt(up, [0, 0, 1]))) > 0.92) up = [0, 1, 0];
  const n = normalizePt(crossPt(up, t), [0, 1, 0]);
  const b = normalizePt(crossPt(t, n), [0, 0, 1]);
  return { n, b };
}

/* ===================================================================== */
/* Curve kernels                                                          */
/* ===================================================================== */

export function polylineLength(pts: Pt[], closed = false): number {
  let total = 0;
  const n = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i += 1) {
    total += dist(pts[i] as Pt, pts[(i + 1) % pts.length] as Pt);
  }
  return total;
}

export function resamplePolyline(pts: Pt[], count: number, closed = false): Pt[] {
  if (pts.length === 0) return [];
  if (pts.length === 1) return [pts[0] as Pt];
  const want = Math.max(2, Math.round(count));
  const total = polylineLength(pts, closed);
  if (total <= 1e-12) return Array.from({ length: want }, () => pts[0] as Pt);
  const segLens: number[] = [];
  const segCount = closed ? pts.length : pts.length - 1;
  let acc = 0;
  const cum: number[] = [0];
  for (let i = 0; i < segCount; i += 1) {
    const len = dist(pts[i] as Pt, pts[(i + 1) % pts.length] as Pt);
    segLens.push(len);
    acc += len;
    cum.push(acc);
  }
  const out: Pt[] = [];
  let seg = 0;
  for (let k = 0; k < want; k += 1) {
    if (!closed && k === want - 1) {
      out.push(pts[pts.length - 1] as Pt);
      break;
    }
    const target = (total * k) / (closed ? want : want - 1);
    while (seg < segLens.length - 1 && (cum[seg + 1] as number) < target) seg += 1;
    const segLen = segLens[seg] as number;
    const t = segLen <= 1e-12 ? 0 : clamp((target - (cum[seg] as number)) / segLen, 0, 1);
    const a = pts[seg] as Pt;
    const b = pts[(seg + 1) % pts.length] as Pt;
    out.push(addPt(a, scalePt(subPt(b, a), t)));
  }
  return out;
}

/** Catmull-Rom sampling; preserves endpoints (open) or wraps (closed). */
export function catmullRomSample(pts: Pt[], perSeg: number, closed = false, includeLast = true): Pt[] {
  if (pts.length === 0) return [];
  if (pts.length === 1) return [pts[0] as Pt];
  if (pts.length === 2) {
    const out: Pt[] = [];
    const steps = Math.max(2, perSeg);
    for (let i = 0; i <= steps; i += 1) out.push(addPt(pts[0], scalePt(subPt(pts[1], pts[0]), i / steps)));
    return out;
  }
  const get = (i: number): Pt => {
    if (closed) return pts[((i % pts.length) + pts.length) % pts.length] as Pt;
    return pts[clampInt(i, 0, pts.length - 1)] as Pt;
  };
  const segTotal = closed ? pts.length : pts.length - 1;
  const steps = Math.max(1, Math.round(perSeg));
  const out: Pt[] = [];
  for (let s = 0; s < segTotal; s += 1) {
    const p0 = get(s - 1);
    const p1 = get(s);
    const p2 = get(s + 1);
    const p3 = get(s + 2);
    for (let i = 0; i < steps; i += 1) {
      const t = i / steps;
      const t2 = t * t;
      const t3 = t2 * t;
      out.push([
        0.5 * (2 * p1[0] + (-p0[0] + p2[0]) * t + (2 * p0[0] - 5 * p1[0] + 4 * p2[0] - p3[0]) * t2 + (-p0[0] + 3 * p1[0] - 3 * p2[0] + p3[0]) * t3),
        0.5 * (2 * p1[1] + (-p0[1] + p2[1]) * t + (2 * p0[1] - 5 * p1[1] + 4 * p2[1] - p3[1]) * t2 + (-p0[1] + 3 * p1[1] - 3 * p2[1] + p3[1]) * t3),
        0.5 * (2 * p1[2] + (-p0[2] + p2[2]) * t + (2 * p0[2] - 5 * p1[2] + 4 * p2[2] - p3[2]) * t2 + (-p0[2] + 3 * p1[2] - 3 * p2[2] + p3[2]) * t3),
      ]);
    }
  }
  if (includeLast && !closed) out.push(pts[pts.length - 1] as Pt);
  if (closed) out.push(pts[0] as Pt);
  return out;
}

export function pointAtParam(pts: Pt[], param: number, closed = false): Pt {
  if (pts.length === 0) return [0, 0, 0];
  if (pts.length === 1) return pts[0] as Pt;
  const total = polylineLength(pts, closed);
  if (total <= 1e-12) return pts[0] as Pt;
  const target = clamp(param, 0, 1) * total;
  const segCount = closed ? pts.length : pts.length - 1;
  let acc = 0;
  for (let i = 0; i < segCount; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % pts.length] as Pt;
    const len = dist(a, b);
    if (acc + len >= target && len > 1e-12) {
      return addPt(a, scalePt(subPt(b, a), (target - acc) / len));
    }
    acc += len;
  }
  return pts[pts.length - 1] as Pt;
}

export function tangentAtParam(pts: Pt[], param: number, closed = false): Pt {
  const e = 0.01;
  const a = pointAtParam(pts, clamp(param - e, 0, 1), closed);
  const b = pointAtParam(pts, clamp(param + e, 0, 1), closed);
  return normalizePt(subPt(b, a), [1, 0, 0]);
}

export function closestPointOnSegment(p: Pt, a: Pt, b: Pt): { point: Pt; t: number; distance: number } {
  const ab = subPt(b, a);
  const len2 = dotPt(ab, ab);
  const t = len2 <= 1e-24 ? 0 : clamp(dotPt(subPt(p, a), ab) / len2, 0, 1);
  const point = addPt(a, scalePt(ab, t));
  return { point, t, distance: dist(p, point) };
}

export function closestPointOnPolyline(
  p: Pt,
  pts: Pt[],
  closed = false,
): { point: Pt; distance: number; segmentIndex: number; param: number } {
  if (pts.length === 0) return { point: [0, 0, 0], distance: Infinity, segmentIndex: 0, param: 0 };
  if (pts.length === 1) return { point: pts[0] as Pt, distance: dist(p, pts[0] as Pt), segmentIndex: 0, param: 0 };
  const segCount = closed ? pts.length : pts.length - 1;
  let best = { point: pts[0] as Pt, distance: Infinity, segmentIndex: 0, t: 0 };
  let bestCum = 0;
  let cum = 0;
  const cumAt: number[] = [0];
  for (let i = 0; i < segCount; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % pts.length] as Pt;
    cumAt.push(cum + dist(a, b));
    cum += dist(a, b);
  }
  for (let i = 0; i < segCount; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % pts.length] as Pt;
    const hit = closestPointOnSegment(p, a, b);
    if (hit.distance < best.distance) best = { ...hit, segmentIndex: i };
    void cumAt;
    void bestCum;
  }
  const total = cum > 1e-12 ? cum : 1;
  const before = cumAt.slice(0, best.segmentIndex + 1).reduce((s, v) => Math.max(s, v - (cumAt[best.segmentIndex] as number) + (cumAt[best.segmentIndex] as number)), 0);
  void before;
  let prefix = 0;
  for (let i = 0; i < best.segmentIndex; i += 1) prefix += dist(pts[i] as Pt, pts[(i + 1) % pts.length] as Pt);
  const segLen = dist(pts[best.segmentIndex] as Pt, pts[(best.segmentIndex + 1) % pts.length] as Pt);
  return {
    point: best.point,
    distance: best.distance,
    segmentIndex: best.segmentIndex,
    param: clamp((prefix + best.t * segLen) / total, 0, 1),
  };
}

/** Chaikin corner-cutting fairing; endpoints preserved unless closed. */
export function fairPolyline(pts: Pt[], iterations: number, closed = false): Pt[] {
  let cur = pts.map(copyPt);
  const rounds = clampInt(iterations, 0, 12);
  for (let r = 0; r < rounds; r += 1) {
    if (cur.length < 3) break;
    const next: Pt[] = [];
    const segCount = closed ? cur.length : cur.length - 1;
    if (!closed) next.push(cur[0] as Pt);
    for (let i = 0; i < segCount; i += 1) {
      const a = cur[i] as Pt;
      const b = cur[(i + 1) % cur.length] as Pt;
      next.push(addPt(scalePt(a, 0.75), scalePt(b, 0.25)));
      next.push(addPt(scalePt(a, 0.25), scalePt(b, 0.75)));
    }
    if (!closed) next.push(cur[cur.length - 1] as Pt);
    cur = next;
    if (cur.length > 4000) break;
  }
  return cur;
}

/** Catenary between two points with the given sag (perpendicular drop at midspan). */
export function catenaryPoints(from: Pt, to: Pt, sagInput: number, samples = 33): Pt[] {
  const chord = subPt(to, from);
  const chordLen = lengthPt(chord);
  if (chordLen <= 1e-9) return [from, to];
  const sag = Math.max(0.001, Math.abs(sagInput));
  const dir = scalePt(chord, 1 / chordLen);
  // Down-perpendicular: component of world -Z orthogonal to the chord.
  let drop: Pt = subPt([0, 0, -1], scalePt(dir, dotPt([0, 0, -1], dir)));
  if (lengthPt(drop) < 1e-6) drop = subPt([0, 1, 0], scalePt(dir, dotPt([0, 1, 0], dir)));
  drop = normalizePt(drop, [0, 0, -1]);
  // Solve a*(cosh(half/a)-1) = sag for a by bisection.
  const half = chordLen / 2;
  let lo = 1e-4;
  let hi = 1e7;
  const f = (a: number): number => a * (Math.cosh(half / a) - 1) - sag;
  for (let i = 0; i < 80; i += 1) {
    const mid = (lo + hi) / 2;
    if (f(mid) > 0) lo = mid;
    else hi = mid;
  }
  const a = (lo + hi) / 2;
  const endVal = a * Math.cosh(half / a);
  const out: Pt[] = [];
  const steps = Math.max(4, Math.round(samples));
  for (let i = 0; i <= steps; i += 1) {
    const t = i / steps;
    const x = (t - 0.5) * chordLen;
    const dropAmt = endVal - a * Math.cosh(x / a); // >= 0, max = sag at centre
    const base = addPt(from, scalePt(chord, t));
    out.push(addPt(base, scalePt(drop, dropAmt)));
  }
  return out;
}

export function parabolaPoints(center: Pt, axis: Pt, up: Pt, span: number, height: number, samples = 33): Pt[] {
  const u = normalizePt(axis, [1, 0, 0]);
  const vRaw = subPt(up, scalePt(u, dotPt(up, u)));
  const v = normalizePt(vRaw, [0, 0, 1]);
  const out: Pt[] = [];
  const steps = Math.max(4, Math.round(samples));
  for (let i = 0; i <= steps; i += 1) {
    const t = i / steps;
    const along = (t - 0.5) * span;
    const lift = height * (1 - Math.pow(2 * t - 1, 2));
    out.push(addPt(addPt(center, scalePt(u, along)), scalePt(v, lift)));
  }
  return out;
}

export function hyperbolaPoints(center: Pt, axis: Pt, up: Pt, aLen: number, bLen: number, samples = 33): Pt[] {
  const u = normalizePt(axis, [1, 0, 0]);
  const vRaw = subPt(up, scalePt(u, dotPt(up, u)));
  const v = normalizePt(vRaw, [0, 0, 1]);
  const a = Math.max(0.01, Math.abs(aLen));
  const b = Math.max(0.01, Math.abs(bLen));
  const out: Pt[] = [];
  const steps = Math.max(4, Math.round(samples));
  for (let i = 0; i <= steps; i += 1) {
    const s = -1.6 + (3.2 * i) / steps;
    out.push(addPt(addPt(center, scalePt(u, a * Math.cosh(s))), scalePt(v, b * Math.sinh(s))));
  }
  return out;
}

/** Circle through three points sampled as the minor/major arc from p1 to p3 via p2. */
export function arcThrough3Points(p1: Pt, p2: Pt, p3: Pt, samples = 25): Pt[] {
  const c = circleThrough3(p1, p2, p3);
  if (!c) return [p1, p2, p3];
  const { center, radius } = c;
  const n = normalizePt(crossPt(subPt(p2, p1), subPt(p3, p1)), [0, 0, 1]);
  const u = normalizePt(subPt(p1, center), [1, 0, 0]);
  const v = crossPt(n, u);
  const ang = (p: Pt): number => Math.atan2(dotPt(subPt(p, center), v), dotPt(subPt(p, center), u));
  const a1 = ang(p1);
  let a2 = ang(p2);
  let a3 = ang(p3);
  // Unwrap so a1 -> a2 -> a3 is monotonic.
  while (a2 < a1) a2 += Math.PI * 2;
  while (a3 < a2) a3 += Math.PI * 2;
  const out: Pt[] = [];
  const steps = Math.max(3, Math.round(samples));
  for (let i = 0; i <= steps; i += 1) {
    // Keep shared endpoints exact rather than reconstructing them with trig.
    if (i === 0 || i === steps) {
      out.push(i === 0 ? [...p1] : [...p3]);
      continue;
    }
    const t = i / steps;
    const a = a1 + (a3 - a1) * t;
    out.push(addPt(center, addPt(scalePt(u, radius * Math.cos(a)), scalePt(v, radius * Math.sin(a)))));
  }
  void a2;
  return out;
}

export interface FittedCircle {
  center: Pt;
  radius: number;
  normal: Pt;
  u: Pt;
  v: Pt;
}

/** Algebraic (Kasa) circle fit in the point set's best-fit plane. */
export function fitCircle(pts: Pt[]): FittedCircle | null {
  if (pts.length < 3) return null;
  const centroid = centroidPt(pts);
  // Newell normal.
  let n: Pt = [0, 0, 0];
  for (let i = 0; i < pts.length; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % pts.length] as Pt;
    n = addPt(n, crossPt(subPt(a, centroid), subPt(b, centroid)));
  }
  const normal = normalizePt(n, [0, 0, 1]);
  const { n: u, b: v } = frameFor(normal);
  const coords = pts.map((p) => [dotPt(subPt(p, centroid), u), dotPt(subPt(p, centroid), v)] as [number, number]);
  // Solve x^2+y^2 = 2cx*x + 2cy*y + c0 via normal equations.
  let sxx = 0, sxy = 0, syy = 0, sx = 0, sy = 0, sz = 0, sxz = 0, syz = 0;
  for (const [x, y] of coords) {
    const z = x * x + y * y;
    sxx += x * x; sxy += x * y; syy += y * y; sx += x; sy += y; sz += z; sxz += x * z; syz += y * z;
  }
  const sol = solve3(
    [
      [2 * sxx, 2 * sxy, 2 * sx],
      [2 * sxy, 2 * syy, 2 * sy],
      [2 * sx, 2 * sy, coords.length],
    ],
    [sxz, syz, sz],
  );
  if (!sol) return null;
  const [cx, cy, c0] = sol;
  const r2 = (c0 as number) + (cx as number) * (cx as number) + (cy as number) * (cy as number);
  if (!(r2 > 0)) return null;
  const center = addPt(centroid, addPt(scalePt(u, cx as number), scalePt(v, cy as number)));
  return { center, radius: Math.sqrt(r2), normal, u, v };
}

export function circleThrough3(p1: Pt, p2: Pt, p3: Pt): { center: Pt; radius: number } | null {
  const fit = fitCircle([p1, p2, p3]);
  if (!fit) return null;
  return { center: fit.center, radius: fit.radius };
}

function solve3(a: number[][], b: number[]): number[] | null {
  const m = a.map((row, i) => [...row, b[i] as number]);
  for (let col = 0; col < 3; col += 1) {
    let piv = col;
    for (let r = col + 1; r < 3; r += 1) {
      if (Math.abs(m[r][col] as number) > Math.abs(m[piv][col] as number)) piv = r;
    }
    if (Math.abs(m[piv][col] as number) < 1e-14) return null;
    if (piv !== col) {
      const tmp = m[col] as number[];
      m[col] = m[piv] as number[];
      m[piv] = tmp;
    }
    const div = m[col][col] as number;
    for (let j = col; j < 4; j += 1) m[col][j] = (m[col][j] as number) / div;
    for (let r = 0; r < 3; r += 1) {
      if (r === col) continue;
      const factor = m[r][col] as number;
      for (let j = col; j < 4; j += 1) m[r][j] = (m[r][j] as number) - factor * (m[col][j] as number);
    }
  }
  return [m[0][3] as number, m[1][3] as number, m[2][3] as number];
}

/* ===================================================================== */
/* Mesh kernels                                                           */
/* ===================================================================== */

export type TriPts = [Pt, Pt, Pt];

export function meshTriPts(mesh: TriMeshData): TriPts[] {
  return meshTriangles(mesh)
    .map((tri) => {
      const a = mesh.positions[tri[0]];
      const b = mesh.positions[tri[1]];
      const c = mesh.positions[tri[2]];
      return a && b && c ? ([copyPt(a), copyPt(b), copyPt(c)] as TriPts) : null;
    })
    .filter((t): t is TriPts => t !== null);
}

export function soupMesh(name: string, tris: TriPts[]): TriMeshData {
  const mesh = emptyMeshData(name);
  for (const [a, b, c] of tris) addTri(mesh, a, b, c);
  return mesh;
}

function rebuildLike(source: TriMeshData, tris: TriPts[], name?: string): TriMeshData {
  const mesh = soupMesh(name ?? source.name, tris);
  mesh.id = source.id;
  mesh.layer = source.layer;
  mesh.color = [...source.color] as [number, number, number];
  if (source.opacity !== undefined) mesh.opacity = source.opacity;
  if (source.roughness !== undefined) mesh.roughness = source.roughness;
  if (source.metalness !== undefined) mesh.metalness = source.metalness;
  return mesh;
}

/** Grid surface from rows of points (row-major); wraps when requested. */
export function gridSurfaceMesh(
  rows: Pt[][],
  name: string,
  opts: { wrapRows?: boolean; wrapCols?: boolean } = {},
): TriMeshData {
  const mesh = emptyMeshData(name);
  const rCount = rows.length;
  if (rCount < 2) return mesh;
  const cCount = (rows[0] as Pt[]).length;
  if (cCount < 2) return mesh;
  const rowCells = opts.wrapRows ? rCount : rCount - 1;
  const colCells = opts.wrapCols ? cCount : cCount - 1;
  const at = (r: number, c: number): Pt =>
    rows[((r % rCount) + rCount) % rCount][((c % cCount) + cCount) % cCount] as Pt;
  for (let r = 0; r < rowCells; r += 1) {
    for (let c = 0; c < colCells; c += 1) {
      addQuad(mesh, at(r, c), at(r + 1, c), at(r + 1, c + 1), at(r, c + 1));
    }
  }
  // Border edges.
  const border: Pt[] = [];
  for (let c = 0; c < cCount; c += 1) border.push(at(0, c));
  if (!opts.wrapCols) border.push(at(0, cCount - 1));
  for (let r = 1; r < rCount; r += 1) border.push(at(r, opts.wrapCols ? 0 : cCount - 1));
  if (!opts.wrapRows) for (let c = cCount - 2; c >= 0; c -= 1) border.push(at(rCount - 1, c));
  if (!opts.wrapRows) for (let r = rCount - 2; r >= 1; r -= 1) border.push(at(r, 0));
  const n = border.length;
  const closed = opts.wrapRows || opts.wrapCols || n > 2;
  const edgeCount = closed ? n : n - 1;
  for (let i = 0; i < edgeCount; i += 1) {
    addEdge(mesh, border[i] as Pt, border[(i + 1) % n] as Pt);
  }
  return mesh;
}

export function meshBounds(mesh: TriMeshData): { min: Pt; max: Pt; center: Pt; size: Pt } | null {
  if (mesh.positions.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let i = 0; i < 3; i += 1) {
      if (p[i] < (min[i] as number)) min[i] = p[i] as number;
      if (p[i] > (max[i] as number)) max[i] = p[i] as number;
    }
  }
  return {
    min,
    max,
    center: scalePt(addPt(min, max), 0.5),
    size: subPt(max, min),
  };
}

/** Boundary segments (edges used by exactly one triangle). */
export function boundarySegments(tris: TriPts[]): Array<[Pt, Pt]> {
  const counts = new Map<string, number>();
  const rep = new Map<string, [Pt, Pt]>();
  const order: string[] = [];
  for (const [a, b, c] of tris) {
    const pts: Pt[] = [a, b, c];
    const keys = pts.map((p) => quantKey(p));
    for (let i = 0; i < 3; i += 1) {
      const u = keys[i] as string;
      const v = keys[(i + 1) % 3] as string;
      const key = u <= v ? `${u}|${v}` : `${v}|${u}`;
      if (!counts.has(key)) {
        order.push(key);
        rep.set(key, [pts[i] as Pt, pts[(i + 1) % 3] as Pt]);
      }
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  return order
    .filter((k) => counts.get(k) === 1)
    .map((k) => rep.get(k) as [Pt, Pt]);
}

/** Greedily chain segments into open paths / closed loops. */
export function chainSegments(segments: Array<[Pt, Pt]>): Pt[][] {
  const remaining = segments.map((s) => [...s] as [Pt, Pt]);
  const chains: Pt[][] = [];
  const tol = 1e-3;
  while (remaining.length > 0) {
    const first = remaining.shift() as [Pt, Pt];
    const chain: Pt[] = [first[0], first[1]];
    let grew = true;
    while (grew) {
      grew = false;
      const tail = chain[chain.length - 1] as Pt;
      for (let i = 0; i < remaining.length; i += 1) {
        const seg = remaining[i] as [Pt, Pt];
        if (samePoint(seg[0], tail, tol)) {
          chain.push(seg[1]);
          remaining.splice(i, 1);
          grew = true;
          break;
        }
        if (samePoint(seg[1], tail, tol)) {
          chain.push(seg[0]);
          remaining.splice(i, 1);
          grew = true;
          break;
        }
      }
    }
    // Try to extend backwards from the head for open paths.
    grew = true;
    while (grew) {
      grew = false;
      const head = chain[0] as Pt;
      for (let i = 0; i < remaining.length; i += 1) {
        const seg = remaining[i] as [Pt, Pt];
        if (samePoint(seg[1], head, tol)) {
          chain.unshift(seg[0]);
          remaining.splice(i, 1);
          grew = true;
          break;
        }
        if (samePoint(seg[0], head, tol)) {
          chain.unshift(seg[1]);
          remaining.splice(i, 1);
          grew = true;
          break;
        }
      }
    }
    chains.push(chain);
  }
  return chains;
}

export function isClosedChain(chain: Pt[]): boolean {
  return chain.length >= 3 && samePoint(chain[0] as Pt, chain[chain.length - 1] as Pt, 1e-3);
}

export function capChains(tris: TriPts[], chains: Pt[][]): TriPts[] {
  const out = [...tris];
  for (const chain of chains) {
    const loop = isClosedChain(chain) ? chain.slice(0, -1) : chain;
    if (loop.length < 3) continue;
    const center = centroidPt(loop);
    for (let i = 0; i < loop.length; i += 1) {
      out.push([center, loop[i] as Pt, loop[(i + 1) % loop.length] as Pt]);
    }
  }
  return out;
}

export function closestPointOnTriangle(p: Pt, a: Pt, b: Pt, c: Pt): { point: Pt; distance: number } {
  // Ericson closest-point-on-triangle.
  const ab = subPt(b, a);
  const ac = subPt(c, a);
  const ap = subPt(p, a);
  const d1 = dotPt(ab, ap);
  const d2 = dotPt(ac, ap);
  if (d1 <= 0 && d2 <= 0) return { point: a, distance: dist(p, a) };
  const bp = subPt(p, b);
  const d3 = dotPt(ab, bp);
  const d4 = dotPt(ac, bp);
  if (d3 >= 0 && d4 <= d3) return { point: b, distance: dist(p, b) };
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) {
    const t = d1 / (d1 - d3);
    const pt = addPt(a, scalePt(ab, t));
    return { point: pt, distance: dist(p, pt) };
  }
  const cp = subPt(p, c);
  const d5 = dotPt(ab, cp);
  const d6 = dotPt(ac, cp);
  if (d6 >= 0 && d5 <= d6) return { point: c, distance: dist(p, c) };
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) {
    const t = d2 / (d2 - d6);
    const pt = addPt(a, scalePt(ac, t));
    return { point: pt, distance: dist(p, pt) };
  }
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) {
    const t = (d4 - d3) / (d4 - d3 + (d5 - d6));
    const pt = addPt(b, scalePt(subPt(c, b), t));
    return { point: pt, distance: dist(p, pt) };
  }
  const denom = 1 / (va + vb + vc);
  const v = vb * denom;
  const w = vc * denom;
  const pt = addPt(a, addPt(scalePt(ab, v), scalePt(ac, w)));
  return { point: pt, distance: dist(p, pt) };
}

export function closestPointOnMesh(mesh: TriMeshData, p: Pt): { point: Pt; distance: number; normal: Pt } {
  let best: { point: Pt; distance: number; normal: Pt } = {
    point: p,
    distance: Infinity,
    normal: [0, 0, 1],
  };
  for (const [a, b, c] of meshTriPts(mesh)) {
    const hit = closestPointOnTriangle(p, a, b, c);
    if (hit.distance < best.distance) {
      best = {
        point: hit.point,
        distance: hit.distance,
        normal: normalizePt(crossPt(subPt(b, a), subPt(c, a)), [0, 0, 1]),
      };
    }
  }
  return best;
}

/** Welded Laplacian smoothing (soup-safe: groups coincident vertices). */
export function smoothMeshTris(tris: TriPts[], iterations: number, strength: number): TriPts[] {
  let cur = tris;
  const rounds = clampInt(iterations, 1, 20);
  const k = clamp(strength, 0, 1);
  for (let round = 0; round < rounds; round += 1) {
    const neighbors = new Map<string, Set<string>>();
    const posOf = new Map<string, Pt>();
    const note = (p: Pt): string => {
      const key = quantKey(p);
      if (!posOf.has(key)) {
        posOf.set(key, copyPt(p));
        neighbors.set(key, new Set());
      }
      return key;
    };
    for (const [a, b, c] of cur) {
      const ka = note(a);
      const kb = note(b);
      const kc = note(c);
      (neighbors.get(ka) as Set<string>).add(kb);
      (neighbors.get(ka) as Set<string>).add(kc);
      (neighbors.get(kb) as Set<string>).add(ka);
      (neighbors.get(kb) as Set<string>).add(kc);
      (neighbors.get(kc) as Set<string>).add(ka);
      (neighbors.get(kc) as Set<string>).add(kb);
    }
    const moved = new Map<string, Pt>();
    for (const [key, set] of neighbors) {
      const p = posOf.get(key) as Pt;
      if (set.size === 0) {
        moved.set(key, p);
        continue;
      }
      let avg: Pt = [0, 0, 0];
      set.forEach((nk) => {
        avg = addPt(avg, posOf.get(nk) as Pt);
      });
      avg = scalePt(avg, 1 / set.size);
      moved.set(key, addPt(p, scalePt(subPt(avg, p), k)));
    }
    cur = cur.map(([a, b, c]) => [
      moved.get(quantKey(a)) ?? a,
      moved.get(quantKey(b)) ?? b,
      moved.get(quantKey(c)) ?? c,
    ] as TriPts);
  }
  return cur;
}

function subdivideTri([a, b, c]: TriPts): TriPts[] {
  const ab = scalePt(addPt(a, b), 0.5);
  const bc = scalePt(addPt(b, c), 0.5);
  const ca = scalePt(addPt(c, a), 0.5);
  return [
    [a, ab, ca],
    [ab, b, bc],
    [ca, bc, c],
    [ab, bc, ca],
  ];
}

/* ---------- round-hole cutting ---------- */

export interface PlaneBasis {
  u: Pt;
  v: Pt;
  w: Pt;
}

export function planeBasis(axis: Pt): PlaneBasis {
  const w = normalizePt(axis, [0, 0, 1]);
  const { n: u, b: v } = frameFor(w);
  return { u, v, w };
}

function toBasis(p: Pt, origin: Pt, basis: PlaneBasis): Pt {
  const rel = subPt(p, origin);
  return [dotPt(rel, basis.u), dotPt(rel, basis.v), dotPt(rel, basis.w)];
}

function fromBasis(x: number, y: number, z: number, origin: Pt, basis: PlaneBasis): Pt {
  return addPt(origin, addPt(addPt(scalePt(basis.u, x), scalePt(basis.v, y)), scalePt(basis.w, z)));
}

/** Axial coordinates of every triangle whose planar projection contains the axis point. */
function containingAxials(tris: TriPts[], origin: Pt, basis: PlaneBasis): number[] {
  const out: number[] = [];
  for (const tri of tris) {
    const [a, b, c] = tri.map((p) => toBasis(p, origin, basis)) as unknown as [Pt, Pt, Pt];
    const den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if (Math.abs(den) < 1e-14) continue;
    const l0 = ((b[1] - c[1]) * (0 - c[0]) + (c[0] - b[0]) * (0 - c[1])) / den;
    const l1 = ((c[1] - a[1]) * (0 - c[0]) + (a[0] - c[0]) * (0 - c[1])) / den;
    const l2 = 1 - l0 - l1;
    if (l0 >= -1e-6 && l0 <= 1 + 1e-6 && l1 >= -1e-6 && l1 <= 1 + 1e-6 && l2 >= -1e-6 && l2 <= 1 + 1e-6) {
      out.push(l0 * a[2] + l1 * b[2] + l2 * c[2]);
    }
  }
  return out;
}

function entryAxial(tris: TriPts[], origin: Pt, basis: PlaneBasis, radius: number): number {
  // Entry surface = containing triangle closest to the origin along the
  // axis (ties go to the positive side, the drilling entry face).
  const cands = containingAxials(tris, origin, basis);
  if (cands.length > 0) {
    return [...cands].sort((x, y) => Math.abs(x) - Math.abs(y) || y - x)[0] as number;
  }
  let best = -Infinity;
  for (const tri of tris) {
    for (const p of tri) {
      const q = toBasis(p, origin, basis);
      if (Math.hypot(q[0], q[1]) < radius * 3 && q[2] > best) best = q[2];
    }
  }
  return Number.isFinite(best) ? best : 0;
}

export interface CutHoleResult {
  tris: TriPts[];
  removed: number;
  entryAxial: number;
}

/**
 * Cut a round hole (cylinder bore) into a triangle soup along `axis`
 * through `surfacePoint`. Near-rim triangles are subdivided so the rim
 * follows the circle closely; a bore wall + bottom cap are synthesized.
 */
export function cutRoundHole(
  input: TriPts[],
  surfacePoint: Pt,
  radius: number,
  depth: number,
  axis: Pt,
): CutHoleResult {
  const basis = planeBasis(axis);
  const origin = copyPt(surfacePoint);
  const r = Math.max(0.01, radius);
  const z0 = entryAxial(input, origin, basis, r);
  // Exit surface below the entry (next containing triangle); a through
  // hole ends there instead of overshooting with a hanging bore + cap.
  const below = containingAxials(input, origin, basis).filter((z) => z < z0 - 1e-6);
  const exitZ = below.length > 0 ? Math.max(...below) : undefined;
  const through = exitZ !== undefined && depth >= z0 - exitZ;
  const bottomZ = through ? (exitZ as number) : z0 - depth;
  // Subdivide only triangles straddling the rim (or containing / crossing
  // the axis) so dense regions near an older hole do not explode.
  let tris = input;
  for (let round = 0; round < 4; round += 1) {
    if (tris.length > 60000) break;
    const next: TriPts[] = [];
    for (const tri of tris) {
      const q = tri.map((p) => toBasis(p, origin, basis));
      const ds = q.map((pt) => Math.hypot(pt[0], pt[1]));
      const minD = Math.min(...ds);
      const maxD = Math.max(...ds);
      const allInside = maxD < r * 0.98;
      let edgeMin = Infinity;
      let inTri = false;
      {
        const [a, b, c] = q as unknown as [Pt, Pt, Pt];
        const den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if (Math.abs(den) > 1e-14) {
          const l0 = ((b[1] - c[1]) * (0 - c[0]) + (c[0] - b[0]) * (0 - c[1])) / den;
          const l1 = ((c[1] - a[1]) * (0 - c[0]) + (a[0] - c[0]) * (0 - c[1])) / den;
          const l2 = 1 - l0 - l1;
          inTri = l0 >= -1e-9 && l0 <= 1 + 1e-9 && l1 >= -1e-9 && l1 <= 1 + 1e-9 && l2 >= -1e-9 && l2 <= 1 + 1e-9;
        }
        for (let e = 0; e < 3; e += 1) {
          const pa = q[e] as Pt;
          const pb = q[(e + 1) % 3] as Pt;
          const hit = closestPointOnSegment([0, 0, 0], [pa[0], pa[1], 0], [pb[0], pb[1], 0]);
          edgeMin = Math.min(edgeMin, hit.distance);
        }
      }
      const straddle = minD < r * 1.1 && maxD > r * 0.9;
      const centroidZ = (q[0] as Pt)[2] + (q[1] as Pt)[2] + (q[2] as Pt)[2];
      const axialNear = centroidZ / 3 <= z0 + r && centroidZ / 3 >= bottomZ - r;
      const near = axialNear && !allInside && (straddle || (inTri && maxD > r * 0.9) || edgeMin < r * 1.02);
      if (near) next.push(...subdivideTri(tri));
      else next.push(tri);
    }
    if (next.length > 8000) break; // explosion guard: keep the previous round
    tris = next;
  }
  const kept: TriPts[] = [];
  let removed = 0;
  for (const tri of tris) {
    const q = tri.map((p) => toBasis(p, origin, basis));
    const centroid = scalePt(addPt(addPt(q[0], q[1]), q[2] as Pt), 1 / 3);
    const planar = Math.hypot(centroid[0], centroid[1]);
    const allInside = q.every((pt) => Math.hypot(pt[0], pt[1]) < r * 1.02);
    const inDepth =
      centroid[2] <= z0 + r * 0.6 && centroid[2] >= bottomZ - r * 0.6;
    if (allInside && planar < r && inDepth) {
      removed += 1;
      continue;
    }
    kept.push(tri);
  }
  if (removed === 0) return { tris: input, removed: 0, entryAxial: z0 };
  // Bore wall (+ blind bottom cap) from the boundary loops nearest the axis.
  const loops = chainSegments(boundarySegments(kept));
  const out = [...kept];
  for (const chain of loops) {
    const loop = isClosedChain(chain) ? chain.slice(0, -1) : chain;
    if (loop.length < 3) continue;
    const qLoop = loop.map((p) => toBasis(p, origin, basis));
    const avgR =
      qLoop.reduce((s, pt) => s + Math.hypot(pt[0], pt[1]), 0) / qLoop.length;
    if (avgR > r * 2.2) continue; // outer boundary, not the bore rim
    const bottomPts = qLoop.map((pt) => fromBasis(pt[0], pt[1], bottomZ, origin, basis));
    for (let i = 0; i < loop.length; i += 1) {
      const j = (i + 1) % loop.length;
      out.push([loop[i] as Pt, loop[j] as Pt, bottomPts[j] as Pt]);
      out.push([loop[i] as Pt, bottomPts[j] as Pt, bottomPts[i] as Pt]);
    }
    if (!through) {
      const bottomCenter = fromBasis(0, 0, bottomZ, origin, basis);
      for (let i = 0; i < loop.length; i += 1) {
        const j = (i + 1) % loop.length;
        out.push([bottomCenter, bottomPts[j] as Pt, bottomPts[i] as Pt]);
      }
    }
  }
  return { tris: out, removed, entryAxial: z0 };
}

/** Cap the bore loop nearest a previous hole centre (used when moving a hole). */
export function fillRoundHole(
  input: TriPts[],
  center: Pt,
  radius: number,
  axis: Pt,
  axialZ: number,
): TriPts[] {
  const basis = planeBasis(axis);
  const loops = chainSegments(boundarySegments(input));
  let bestLoop: Pt[] | null = null;
  let bestScore = Infinity;
  for (const chain of loops) {
    const loop = isClosedChain(chain) ? chain.slice(0, -1) : chain;
    if (loop.length < 3) continue;
    const q = loop.map((p) => toBasis(p, center, basis));
    const avgR = q.reduce((s, pt) => s + Math.hypot(pt[0], pt[1]), 0) / q.length;
    const avgAxial = q.reduce((s, pt) => s + pt[2], 0) / q.length;
    const score =
      Math.abs(avgR - radius) +
      Math.abs(centroidPt(q)[0]) +
      Math.abs(centroidPt(q)[1]) +
      Math.abs(avgAxial - axialZ) * 2;
    if (avgR < radius * 2.4 && score < bestScore) {
      bestScore = score;
      bestLoop = loop;
    }
  }
  if (!bestLoop) return input;
  const capCenter = fromBasis(0, 0, axialZ, center, basis);
  const out = [...input];
  for (let i = 0; i < bestLoop.length; i += 1) {
    out.push([capCenter, bestLoop[i] as Pt, bestLoop[(i + 1) % bestLoop.length] as Pt]);
  }
  return out;
}

/* ---------- 2D helpers (curve boolean / intersections) ---------- */

function newellNormal(pts: Pt[]): Pt {
  const c = centroidPt(pts);
  let n: Pt = [0, 0, 0];
  for (let i = 0; i < pts.length; i += 1) {
    n = addPt(n, crossPt(subPt(pts[i] as Pt, c), subPt(pts[(i + 1) % pts.length] as Pt, c)));
  }
  return normalizePt(n, [0, 0, 1]);
}

function dominantAxes(normal: Pt): [number, number] {
  const ax = Math.abs(normal[0]);
  const ay = Math.abs(normal[1]);
  const az = Math.abs(normal[2]);
  if (ax >= ay && ax >= az) return [1, 2];
  if (ay >= az) return [0, 2];
  return [0, 1];
}

function pointInPolygon2D(p: [number, number], poly: Array<[number, number]>): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const xi = (poly[i] as [number, number])[0];
    const yi = (poly[i] as [number, number])[1];
    const xj = (poly[j] as [number, number])[0];
    const yj = (poly[j] as [number, number])[1];
    const intersect = yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi;
    if (intersect) inside = !inside;
  }
  return inside;
}

function segSegIntersection2D(
  a: [number, number],
  b: [number, number],
  c: [number, number],
  d: [number, number],
): { t: number; u: number; point: [number, number] } | null {
  const r: [number, number] = [b[0] - a[0], b[1] - a[1]];
  const s: [number, number] = [d[0] - c[0], d[1] - c[1]];
  const denom = r[0] * s[1] - r[1] * s[0];
  if (Math.abs(denom) < 1e-14) return null;
  const qp: [number, number] = [c[0] - a[0], c[1] - a[1]];
  const t = (qp[0] * s[1] - qp[1] * s[0]) / denom;
  const u = (qp[0] * r[1] - qp[1] * r[0]) / denom;
  if (t < -1e-9 || t > 1 + 1e-9 || u < -1e-9 || u > 1 + 1e-9) return null;
  const tc = clamp(t, 0, 1);
  return { t: tc, u: clamp(u, 0, 1), point: [a[0] + r[0] * tc, a[1] + r[1] * tc] };
}

/** Split a closed polyline at its intersections with another; returns sub-segments. */
function splitPolylineAtIntersections(pts: Pt[], other: Pt[], axes: [number, number]): Array<[Pt, Pt]> {
  const proj = (p: Pt): [number, number] => [p[axes[0]], p[axes[1]]];
  const cuts = new Map<number, Array<{ t: number; point: Pt }>>();
  const n = pts.length;
  const m = other.length;
  for (let i = 0; i < n; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % n] as Pt;
    for (let j = 0; j < m; j += 1) {
      const c = other[j] as Pt;
      const d = other[(j + 1) % m] as Pt;
      const hit = segSegIntersection2D(proj(a), proj(b), proj(c), proj(d));
      if (hit && hit.t > 1e-6 && hit.t < 1 - 1e-6) {
        const arr = cuts.get(i) ?? [];
        arr.push({ t: hit.t, point: addPt(a, scalePt(subPt(b, a), hit.t)) });
        cuts.set(i, arr);
      }
    }
  }
  const segs: Array<[Pt, Pt]> = [];
  for (let i = 0; i < n; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % n] as Pt;
    const arr = (cuts.get(i) ?? []).sort((x, y) => x.t - y.t);
    let prev = a;
    for (const cut of arr) {
      segs.push([prev, cut.point]);
      prev = cut.point;
    }
    segs.push([prev, b]);
  }
  return segs;
}

function runsFromSegments(segs: Array<[Pt, Pt]>): Pt[][] {
  const runs: Pt[][] = [];
  let current: Pt[] = [];
  for (const [a, b] of segs) {
    if (current.length === 0) {
      current = [a, b];
      continue;
    }
    const tail = current[current.length - 1] as Pt;
    if (samePoint(tail, a, 1e-4)) current.push(b);
    else {
      runs.push(current);
      current = [a, b];
    }
  }
  if (current.length >= 2) runs.push(current);
  return runs;
}

/* ---------- mesh plane section ---------- */

export function planeSectionPoints(mesh: TriMeshData, axisIdx: number, value: number): Pt[] {
  const pts: Pt[] = [];
  for (const [a, b, c] of meshTriPts(mesh)) {
    const tri = [a, b, c];
    for (let i = 0; i < 3; i += 1) {
      const p = tri[i] as Pt;
      const q = tri[(i + 1) % 3] as Pt;
      const dp = p[axisIdx] as number - value;
      const dq = q[axisIdx] as number - value;
      if (dp === 0) pts.push(p);
      if ((dp < 0 && dq > 0) || (dp > 0 && dq < 0)) {
        const t = dp / (dp - dq);
        pts.push(addPt(p, scalePt(subPt(q, p), t)));
      }
    }
  }
  // Deduplicate near-coincident points.
  const out: Pt[] = [];
  for (const p of pts) {
    if (!out.some((q) => samePoint(q, p, 1e-6))) out.push(p);
  }
  return out;
}

function rotateAroundLine(p: Pt, linePoint: Pt, axis: Pt, angleRad: number): Pt {
  const a = normalizePt(axis, [0, 0, 1]);
  const rel = subPt(p, linePoint);
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const term = addPt(
    addPt(scalePt(rel, cos), scalePt(crossPt(a, rel), sin)),
    scalePt(a, dotPt(a, rel) * (1 - cos)),
  );
  return addPt(linePoint, term);
}

/* ===================================================================== */
/* Handler helpers                                                        */
/* ===================================================================== */

function selectedCurveOr(ctx: NormCtx, label: string): CurveData | null {
  const c = ctx.selectedCurve();
  if (!c || c.points.length === 0) {
    ctx.log("info", `${label}: no curve selected — select a curve first (a default is used where possible).`);
    return null;
  }
  return c;
}

function targetMeshOr(ctx: NormCtx, label: string): TriMeshData | null {
  const sel = ctx.selectedMeshes();
  const m = sel[0] ?? ctx.meshes().slice(-1)[0];
  if (!m) {
    ctx.log("info", `${label}: no mesh selected — select a surface/solid first.`);
    return null;
  }
  return m;
}

function describeCurve(curve: CurveData): string {
  const pts = curvePts(curve);
  return `${curve.name ?? "Curve"} (${pts.length} pts, len ${fmt(polylineLength(pts, curve.closed))})`;
}

function pointMarkersMesh(points: Pt[], size = 0.35, color: [number, number, number] = [255, 90, 90]): TriMeshData | null {
  if (points.length === 0) return null;
  const mesh = emptyMeshData("Markers");
  mesh.color = color;
  for (const p of points) {
    const s = size;
    addTri(mesh, addPt(p, [-s, 0, 0]), addPt(p, [0, -s, 0]), addPt(p, [0, 0, s]));
    addTri(mesh, addPt(p, [s, 0, 0]), addPt(p, [0, 0, s]), addPt(p, [0, s, 0]));
    addTri(mesh, addPt(p, [0, s, 0]), addPt(p, [0, 0, -s]), addPt(p, [-s, 0, 0]));
    addTri(mesh, addPt(p, [0, 0, s]), addPt(p, [0, -s, 0]), addPt(p, [0, 0, -s]));
  }
  return mesh;
}

function crossMarkersMesh(points: Pt[], size = 0.5): TriMeshData {
  const mesh = emptyMeshData("Points");
  mesh.color = [120, 220, 255];
  for (const p of points) {
    const s = size;
    // Small octahedron per point (merged point-cloud look).
    addTri(mesh, addPt(p, [-s, 0, 0]), addPt(p, [0, -s, 0]), addPt(p, [0, 0, s]));
    addTri(mesh, addPt(p, [0, -s, 0]), addPt(p, [s, 0, 0]), addPt(p, [0, 0, s]));
    addTri(mesh, addPt(p, [s, 0, 0]), addPt(p, [0, s, 0]), addPt(p, [0, 0, s]));
    addTri(mesh, addPt(p, [0, s, 0]), addPt(p, [-s, 0, 0]), addPt(p, [0, 0, s]));
    addTri(mesh, addPt(p, [0, -s, 0]), addPt(p, [-s, 0, 0]), addPt(p, [0, 0, -s]));
    addTri(mesh, addPt(p, [s, 0, 0]), addPt(p, [0, -s, 0]), addPt(p, [0, 0, -s]));
    addTri(mesh, addPt(p, [0, s, 0]), addPt(p, [s, 0, 0]), addPt(p, [0, 0, -s]));
    addTri(mesh, addPt(p, [-s, 0, 0]), addPt(p, [0, s, 0]), addPt(p, [0, 0, -s]));
  }
  return mesh;
}

function defaultSurfacePoint(mesh: TriMeshData): Pt {
  const b = meshBounds(mesh);
  if (!b) return [0, 0, 0];
  // Highest triangle centroid near the bbox centre in XY.
  const probe: Pt = [b.center[0], b.center[1], b.max[2]];
  const hit = closestPointOnMesh(mesh, probe);
  return hit.point;
}

function hullLoopXY(mesh: TriMeshData): Pt[] {
  const seen = new Set<string>();
  const pts2: Array<[number, number, Pt]> = [];
  for (const p of mesh.positions) {
    const key = `${p[0].toFixed(3)},${p[1].toFixed(3)}`;
    if (seen.has(key)) continue;
    seen.add(key);
    pts2.push([p[0], p[1], p]);
  }
  pts2.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (pts2.length <= 2) return pts2.map((t) => t[2]);
  const cross = (o: readonly number[], a: readonly number[], b: readonly number[]): number =>
    ((a[0] as number) - (o[0] as number)) * ((b[1] as number) - (o[1] as number)) -
    ((a[1] as number) - (o[1] as number)) * ((b[0] as number) - (o[0] as number));
  const lower: Array<[number, number, Pt]> = [];
  for (const p of pts2) {
    while (lower.length >= 2 && cross(lower[lower.length - 2] as readonly number[], lower[lower.length - 1] as readonly number[], p as readonly number[]) <= 0) lower.pop();
    lower.push(p);
  }
  const upper: Array<[number, number, Pt]> = [];
  for (let i = pts2.length - 1; i >= 0; i -= 1) {
    const p = pts2[i] as [number, number, Pt];
    while (upper.length >= 2 && cross(upper[upper.length - 2] as readonly number[], upper[upper.length - 1] as readonly number[], p as readonly number[]) <= 0) upper.pop();
    upper.push(p);
  }
  lower.pop();
  upper.pop();
  return [...lower, ...upper].map((t) => copyPt(t[2]));
}

/** Boundary loop of a mesh, falling back to the top bbox rectangle. */
function boundaryLoopOf(mesh: TriMeshData): Pt[] {
  const chains = chainSegments(boundarySegments(meshTriPts(mesh)));
  const closedChain = chains.find((c) => isClosedChain(c));
  if (closedChain) return closedChain.slice(0, -1);
  const longest = chains.sort((a, b) => b.length - a.length)[0];
  if (longest && longest.length >= 3) return longest;
  const b = meshBounds(mesh);
  if (!b) return [];
  const z = b.max[2];
  return [
    [b.min[0], b.min[1], z],
    [b.max[0], b.min[1], z],
    [b.max[0], b.max[1], z],
    [b.min[0], b.max[1], z],
  ];
}

/* ===================================================================== */
/* Dispatcher                                                             */
/* ===================================================================== */

interface LastHole {
  meshId: string;
  center: Pt;
  radius: number;
  depth: number;
  axis: Pt;
  entryAxial: number;
}

let lastHole: LastHole | null = null;

export const GAP_FILL_R67_COMMAND_NAMES: string[] = [
  "catenary", "parabola", "parabola3pt", "hyperbola", "curvethroughpt", "curvethroughpolyline",
  "arcblend", "connect", "continuecurve", "continueinterpcrv", "fair", "fitcrv", "curveboolean",
  "crvseam", "crvstart", "crvend", "extractpt", "pointcloud", "pointgrid", "dupborder", "dupedge",
  "dupfaceborder", "dupmeshedge", "meshoutline", "createuvcrv", "applycrv", "insertcontrolpoint",
  "insertkink", "removeknot", "endbulge", "converttosinglespans", "makeuniform", "makeperiodic",
  "makenonperiodic", "matchcrvdir", "deletesubcrv", "extractsubcrv", "ribbon", "ribbonoffset",
  "srfptgrid", "srfcontrolptgrid", "devloft", "drape", "drapept", "heightfield", "paraboloid",
  "truncatedpyramid", "extrudesrf", "extrudesrftapered", "extrudesrftopoint", "extrudesrfalongcrv",
  "extrudecrvalongcrv", "connectsrf", "mergesrf", "matchsrf", "fitsrf", "flattensrf", "filletsrfcrv",
  "filletsrftorail", "blendedge", "createsolid", "cutplane", "roundhole", "placehole",
  "arrayhole", "arrayholepolar", "movehole", "copyhole", "rotatehole", "revolvedhole", "splitface",
  "foldface", "mergecoplanarface", "moveedge", "moveuntrimmedface", "moveuntrimmededge", "unjoinedge",
  "untrimholes", "zebraoff", "emapoff", "curvatureanalysis", "curvatureanalysisoff", "draftangleanalysis",
  "draftangleanalysisoff", "thicknessanalysis", "thicknessanalysisoff", "showdir", "showdiroff",
  "curvaturegraphoff", "gcon", "evaluatept", "evaluateuvpt", "diameter", "closestpt", "intersectself",
  "intersecttwosets", "markfoci", "linethroughpt",
];

export function executeGapFillR67Command(cmdLower: string, rawArgs: string, ctx: GapFillR67Ctx): boolean {
  const cmd = cmdLower.trim().replace(/^_+/, "").toLowerCase();
  if (!GAP_FILL_R67_COMMAND_NAMES.includes(cmd) && cmd !== "extrudesrftopoint") return false;
  const c = normalizeCtx(ctx);
  const o = new Opts(c, rawArgs ?? "");
  const label = (s: string) => s;

  switch (cmd) {
    /* ---------------- curve creators ---------------- */
    case "catenary": {
      const from = o.vec(["From", "Start", "Point1"], [-10, 0, 0]);
      const to = o.vec(["To", "End", "Point2"], [10, 0, 0]);
      const sag = Math.abs(o.num(["Sag", "Depth", "Drop"], 3));
      const pts = catenaryPoints(from, to, sag, clampInt(o.num(["Segments", "Samples"], 33), 4, 256));
      c.addCurve(makeCurve(pts, "Catenary", "Nurbs"), label("Catenary"));
      c.log("result", `Catenary: ${fmtP(from)} → ${fmtP(to)}, sag ${fmt(sag)} (${pts.length} pts).`);
      return true;
    }
    case "parabola": {
      const center = o.vec(["Center", "Vertex"], [0, 0, 0]);
      const pts = parabolaPoints(
        center,
        o.vec(["Axis", "Direction"], [1, 0, 0]),
        o.vec(["Up", "Normal"], [0, 0, 1]),
        Math.max(0.1, Math.abs(o.num(["Span", "Width"], 20))),
        o.num(["Height", "FocalHeight"], 8),
        clampInt(o.num(["Segments", "Samples"], 33), 4, 256),
      );
      c.addCurve(makeCurve(pts, "Parabola", "Nurbs"), label("Parabola"));
      c.log("result", `Parabola: vertex ${fmtP(center)}, span ${fmt(Math.abs(o.num(["Span"], 20)))}, height ${fmt(o.num(["Height"], 8))}.`);
      return true;
    }
    case "parabola3pt": {
      const p1 = o.vec(["Point1", "P1", "From"], [-10, 0, 0]);
      const p2 = o.vec(["Point2", "P2", "Vertex", "Mid"], [0, 0, 8]);
      const p3 = o.vec(["Point3", "P3", "To"], [10, 0, 0]);
      // Quadratic Bezier whose curve passes through p2 at t=0.5.
      const ctrl = scalePt(addPt(p1, p3), 0.5);
      const control = subPt(scalePt(p2, 2), ctrl);
      const pts: Pt[] = [];
      const steps = clampInt(o.num(["Segments", "Samples"], 33), 4, 256);
      for (let i = 0; i <= steps; i += 1) {
        const t = i / steps;
        const a = addPt(scalePt(p1, (1 - t) * (1 - t)), scalePt(control, 2 * t * (1 - t)));
        pts.push(addPt(a, scalePt(p3, t * t)));
      }
      c.addCurve(makeCurve(pts, "Parabola3Pt", "Nurbs"), label("Parabola3Pt"));
      c.log("result", `Parabola3Pt: through ${fmtP(p1)}, ${fmtP(p2)}, ${fmtP(p3)}.`);
      return true;
    }
    case "hyperbola": {
      const center = o.vec(["Center"], [0, 0, 0]);
      const pts = hyperbolaPoints(
        center,
        o.vec(["Axis", "Direction"], [1, 0, 0]),
        o.vec(["Up", "Normal"], [0, 0, 1]),
        o.num(["A", "SemiMajor", "RadiusU"], 5),
        o.num(["B", "SemiMinor", "RadiusV"], 3),
        clampInt(o.num(["Segments", "Samples"], 41), 4, 256),
      );
      c.addCurve(makeCurve(pts, "Hyperbola", "Nurbs"), label("Hyperbola"));
      c.log("result", `Hyperbola: centre ${fmtP(center)}, a=${fmt(o.num(["A"], 5))}, b=${fmt(o.num(["B"], 3))} (one branch).`);
      return true;
    }
    case "curvethroughpt":
    case "curvethroughpolyline": {
      const fromOpt = o.points();
      const src = c.selectedCurve();
      const through: Pt[] = fromOpt.length >= 2 ? fromOpt : src ? curvePts(src) : [[-9, 0, 0], [-3, 4, 2], [3, -2, 3], [9, 0, 0]];
      if (through.length < 2) {
        c.log("error", `${cmd}: need at least two points (Points= or a selected curve).`);
        return true;
      }
      const pts = catmullRomSample(through, clampInt(o.num(["SegmentsPerSpan", "Samples"], 10), 1, 64), Boolean(src?.closed));
      c.addCurve(makeCurve(pts, cmd === "curvethroughpt" ? "CurveThroughPt" : "CurveThroughPolyline", "Nurbs", Boolean(src?.closed)), label(cmd));
      c.log("result", `${cmd}: smooth curve through ${through.length} point(s) (${pts.length} sampled pts).`);
      return true;
    }
    case "arcblend": {
      const radius = Math.abs(o.num(["Radius"], 4));
      const sel = c.selectedCurves();
      let pts: Pt[] | null = null;
      let note = "";
      if (sel.length >= 2) {
        const aPts = curvePts(sel[0] as CurveData);
        const bPts = curvePts(sel[1] as CurveData);
        const start = aPts[aPts.length - 1] as Pt;
        const end = bPts[0] as Pt;
        const mid = addPt(scalePt(start, 0.5), scalePt(end, 0.5));
        mid[2] += radius * 0.4;
        pts = arcThrough3Points(start, mid, end, 25);
        note = `fillets the joint ${sel[0]?.name ?? "A"} → ${sel[1]?.name ?? "B"}`;
      } else if (sel.length === 1) {
        const base = curvePts(sel[0] as CurveData);
        if (base.length >= 3) {
          // Fillet the sharpest interior corner with a circular arc.
          let bestI = 1;
          let bestCos = Infinity;
          for (let i = 1; i < base.length - 1; i += 1) {
            const u = normalizePt(subPt(base[i] as Pt, base[i - 1] as Pt), [1, 0, 0]);
            const v = normalizePt(subPt(base[i + 1] as Pt, base[i] as Pt), [1, 0, 0]);
            const cs = dotPt(u, v);
            if (cs < bestCos) {
              bestCos = cs;
              bestI = i;
            }
          }
          const corner = base[bestI] as Pt;
          const toPrev = normalizePt(subPt(base[bestI - 1] as Pt, corner), [1, 0, 0]);
          const toNext = normalizePt(subPt(base[bestI + 1] as Pt, corner), [1, 0, 0]);
          const trim = clamp(radius, 0.01, Math.min(dist(corner, base[bestI - 1] as Pt), dist(corner, base[bestI + 1] as Pt)) * 0.9);
          const arcStart = addPt(corner, scalePt(toPrev, trim));
          const arcEnd = addPt(corner, scalePt(toNext, trim));
          const arcMid = addPt(corner, scalePt(normalizePt(addPt(toPrev, toNext), [1, 0, 0]), trim * 0.55));
          const blended = arcThrough3Points(arcStart, arcMid, arcEnd, 15);
          pts = [...base.slice(0, bestI), ...blended, ...base.slice(bestI + 1)];
          note = `fillets corner #${bestI} of ${sel[0]?.name ?? "curve"} (trim ${fmt(trim)})`;
        }
      }
      if (!pts) {
        const center = o.vec(["Center"], [0, 0, 0]);
        pts = parabolaPoints(center, [1, 0, 0], [0, 0, 1], 20, radius, 25);
        note = "default blend arc (select two curves or one cornered curve)";
      }
      c.addCurve(makeCurve(pts, "ArcBlend", "Arc"), label("ArcBlend"));
      c.log("result", `ArcBlend: ${note}, radius ${fmt(radius)}.`);
      return true;
    }
    case "connect": {
      const sel = c.selectedCurves();
      if (sel.length >= 2) {
        const a = curvePts(sel[0] as CurveData);
        const b = curvePts(sel[1] as CurveData);
        const mode = o.str(["Mode", "Type", "CurveType"], "smooth").toLowerCase();
        const bridge =
          mode === "line"
            ? [a[a.length - 1] as Pt, b[0] as Pt]
            : catmullRomSample([a[a.length - 2] ?? (a[0] as Pt), a[a.length - 1] as Pt, b[0] as Pt, b[1] ?? (b[0] as Pt)], 8).slice(1, -1);
        const joined = [...a, ...bridge, ...b];
        const smoothed = mode === "line" ? joined : catmullRomSample(joined, 1);
        c.addCurve(makeCurve(smoothed, "Connect", "Nurbs"), label("Connect"));
        c.log("result", `Connect: joined ${sel[0]?.name ?? "A"} and ${sel[1]?.name ?? "B"} with a ${mode} bridge (${smoothed.length} pts).`);
        return true;
      }
      const from = o.vec(["From", "Point1"], [-10, 0, 0]);
      const to = o.vec(["To", "Point2"], [10, 0, 0]);
      c.addCurve(makeCurve([from, to], "Connect", "Line"), label("Connect"));
      c.log("info", `Connect: select two curves to blend — created a straight connector ${fmtP(from)} → ${fmtP(to)}.`);
      return true;
    }
    case "continuecurve":
    case "continueinterpcrv": {
      const src = selectedCurveOr(c, cmd);
      if (!src) return true;
      const base = curvePts(src);
      if (base.length < 2) {
        c.log("error", `${cmd}: curve needs at least two points.`);
        return true;
      }
      const length = Math.max(0.01, Math.abs(o.num(["Length", "Distance"], 5)));
      const steps = clampInt(o.num(["Segments", "Steps"], 8), 1, 64);
      const n = base.length;
      const e1 = base[n - 1] as Pt;
      const e0 = base[n - 2] as Pt;
      const ext: Pt[] = [];
      if (cmd === "continueinterpcrv" && n >= 3) {
        // Quadratic extrapolation through the last three points (C1 continuation).
        const qa = base[n - 3] as Pt;
        const qb = e0;
        const qc = e1;
        const segLen = Math.max(dist(qb, qa), 1e-6);
        for (let i = 1; i <= steps; i += 1) {
          const s = (i / steps) * (length / segLen); // param in units of the last span
          // Lagrange through (-1,qa),(0,qb),(1,qc) evaluated at (1+s).
          const x = 1 + s;
          const w0 = (x * (x - 1)) / 2;
          const w1 = 1 - x * x;
          const w2 = (x * (x + 1)) / 2;
          ext.push(addPt(addPt(scalePt(qa, w0), scalePt(qb, w1)), scalePt(qc, w2)));
        }
      } else {
        const dirv = normalizePt(subPt(e1, e0), [1, 0, 0]);
        for (let i = 1; i <= steps; i += 1) {
          ext.push(addPt(e1, scalePt(dirv, (length * i) / steps)));
        }
      }
      const continued = [...base, ...ext];
      const updated = cloneCurvePts(src, continued, src.closed, `${src.name ?? "Curve"} (continued ${cmd === "continueinterpcrv" ? "interp" : ""})`.trim());
      c.updateCurve(updated);
      c.log("result", `${cmd === "continueinterpcrv" ? "ContinueInterpCrv" : "ContinueCurve"}: extended ${src.name ?? "curve"} by ${fmt(length)} along its end (${continued.length} pts).`);
      return true;
    }
    case "fair": {
      const src = selectedCurveOr(c, "Fair");
      if (!src) return true;
      const iterations = clampInt(o.num(["Iterations", "Rounds"], 2), 0, 12);
      const pts = fairPolyline(curvePts(src), iterations, src.closed);
      c.updateCurve(cloneCurvePts(src, pts, src.closed));
      c.log("result", `Fair: ${src.name ?? "curve"} faired (${iterations} Chaikin rounds, ${pts.length} pts).`);
      return true;
    }
    case "fitcrv": {
      const src = selectedCurveOr(c, "FitCrv");
      if (!src) return true;
      const base = curvePts(src);
      const count = clampInt(o.num(["Count", "Points", "Segments"], 24), 2, 512);
      const iterations = clampInt(o.num(["Iterations", "Smooth"], 1), 0, 8);
      let pts = resamplePolyline(base, count, src.closed);
      if (iterations > 0) pts = fairPolyline(pts, iterations, src.closed);
      c.updateCurve(cloneCurvePts(src, pts, src.closed));
      c.log("result", `FitCrv: refit ${src.name ?? "curve"} to ${pts.length} points (uniform chord).`);
      return true;
    }
    case "curveboolean": {
      const sel = c.selectedCurves();
      if (sel.length < 2) {
        c.log("info", "CurveBoolean: select two closed curves first (Difference is the default operation).");
        return true;
      }
      const aPts = curvePts(sel[0] as CurveData);
      const bPts = curvePts(sel[1] as CurveData);
      if (aPts.length < 3 || bPts.length < 3) {
        c.log("error", "CurveBoolean: both curves must be closed polylines with at least 3 points.");
        return true;
      }
      const op = o.str(["Operation", "Mode", "Op"], "Difference").toLowerCase();
      const normal = newellNormal(aPts);
      const axes = dominantAxes(normal);
      const proj = (p: Pt): [number, number] => [p[axes[0]], p[axes[1]]];
      const aPoly = aPts.map(proj);
      const bPoly = bPts.map(proj);
      const aSegs = splitPolylineAtIntersections(aPts, bPts, axes).filter(([p, q]) => {
        const mid = scalePt(addPt(p, q), 0.5);
        const insideB = pointInPolygon2D(proj(mid), bPoly);
        if (op.includes("inter")) return insideB;
        return !insideB; // union & difference keep the outside runs of A
      });
      const bSegs = splitPolylineAtIntersections(bPts, aPts, axes).filter(([p, q]) => {
        const mid = scalePt(addPt(p, q), 0.5);
        const insideA = pointInPolygon2D(proj(mid), aPoly);
        if (op.includes("inter")) return insideA;
        if (op.includes("diff")) return false;
        return !insideA;
      });
      const pieces = [...runsFromSegments(aSegs), ...runsFromSegments(bSegs)].filter((r) => r.length >= 2);
      if (pieces.length === 0) {
        c.log("info", `CurveBoolean (${op}): no resulting pieces — the curves may not overlap.`);
        return true;
      }
      c.addCurves(pieces.map((r, i) => makeCurve(r, `CurveBoolean ${i + 1}`, "Polyline")), label("CurveBoolean"));
      c.log("result", `CurveBoolean (${op}): ${pieces.length} piece(s) from ${sel[0]?.name ?? "A"} / ${sel[1]?.name ?? "B"}.`);
      return true;
    }
    case "crvseam": {
      const src = selectedCurveOr(c, "CrvSeam");
      if (!src) return true;
      const pts = curvePts(src);
      if (pts.length < 3) {
        c.log("error", "CrvSeam: curve needs at least three points.");
        return true;
      }
      const shiftRaw = Math.round(o.num(["Index", "Offset", "SeamIndex"], pts.length / 2));
      const shift = ((shiftRaw % pts.length) + pts.length) % pts.length;
      const rotated = [...pts.slice(shift), ...pts.slice(0, shift)];
      c.updateCurve(cloneCurvePts(src, rotated, true));
      c.log("result", `CrvSeam: moved the seam of ${src.name ?? "curve"} by ${shift} point(s) (now closed periodic).`);
      return true;
    }
    case "crvstart":
    case "crvend":
    case "extractpt": {
      const src = selectedCurveOr(c, cmd);
      if (!src) return true;
      const pts = curvePts(src);
      if (pts.length === 0) return true;
      let idx = 0;
      let what = "start";
      if (cmd === "crvend") {
        idx = pts.length - 1;
        what = "end";
      } else if (cmd === "extractpt") {
        const raw = Math.round(o.num(["Index", "PointIndex"], 0));
        idx = raw < 0 ? pts.length + raw : clampInt(raw, 0, pts.length - 1);
        what = `point ${idx}`;
      }
      const p = pts[idx] as Pt;
      c.addCurve(makeCurve([p], `${cmd}Pt`, "Polyline"), label(cmd));
      c.log("result", `${cmd === "extractpt" ? "ExtractPt" : cmd === "crvstart" ? "CrvStart" : "CrvEnd"}: ${what} of ${src.name ?? "curve"} = ${fmtP(p)}.`);
      return true;
    }
    case "pointcloud": {
      const mesh = targetMeshOr(c, "PointCloud");
      if (!mesh) return true;
      const maxPts = clampInt(o.num(["MaxPoints", "Count"], 1500), 10, 20000);
      const stride = Math.max(1, Math.ceil(mesh.positions.length / maxPts));
      const pts: Pt[] = [];
      for (let i = 0; i < mesh.positions.length; i += stride) pts.push(copyPt(mesh.positions[i] as Pt));
      const cloud = crossMarkersMesh(pts, Math.max(0.05, o.num(["Size"], 0.3)));
      cloud.name = "PointCloud";
      c.addMesh(cloud, label("PointCloud"));
      c.log("result", `PointCloud: extracted ${pts.length} points from ${mesh.name} (stride ${stride}).`);
      return true;
    }
    case "pointgrid": {
      const center = o.vec(["Center"], [0, 0, 0]);
      const width = Math.abs(o.num(["Width"], 20));
      const depth = Math.abs(o.num(["Depth", "Height"], 20));
      const nx = clampInt(o.num(["CountX", "Cols", "XCount"], 9), 2, 64);
      const ny = clampInt(o.num(["CountY", "Rows", "YCount"], 9), 2, 64);
      const pts: Pt[] = [];
      for (let iy = 0; iy < ny; iy += 1) {
        for (let ix = 0; ix < nx; ix += 1) {
          pts.push([
            center[0] - width / 2 + (width * ix) / (nx - 1),
            center[1] - depth / 2 + (depth * iy) / (ny - 1),
            center[2],
          ]);
        }
      }
      const grid = crossMarkersMesh(pts, Math.max(0.03, o.num(["Size"], 0.25)));
      grid.name = "PointGrid";
      c.addMesh(grid, label("PointGrid"));
      c.log("result", `PointGrid: ${nx}×${ny} = ${pts.length} points over ${fmt(width)}×${fmt(depth)} at ${fmtP(center)}.`);
      return true;
    }
    case "dupborder":
    case "dupedge":
    case "dupfaceborder":
    case "dupmeshedge":
    case "meshoutline": {
      const mesh = targetMeshOr(c, cmd);
      if (!mesh) return true;
      const tris = meshTriPts(mesh);
      if (cmd === "dupborder") {
        const chains = chainSegments(boundarySegments(tris));
        const curves = chains.filter((ch) => ch.length >= 2).map((ch, i) =>
          makeCurve(isClosedChain(ch) ? ch.slice(0, -1) : ch, `DupBorder ${i + 1}`, "Polyline", isClosedChain(ch)),
        );
        if (curves.length === 0) {
          c.log("info", `DupBorder: ${mesh.name} has no naked border edges (closed mesh).`);
          return true;
        }
        c.addCurves(curves, label(cmd));
        c.log("result", `DupBorder: duplicated ${curves.length} border loop(s) of ${mesh.name}.`);
        return true;
      }
      if (cmd === "meshoutline") {
        const hull = hullLoopXY(mesh);
        if (hull.length < 3) {
          c.log("error", "MeshOutline: mesh has too few points for an outline.");
          return true;
        }
        c.addCurve(makeCurve(hull, "MeshOutline", "Polyline", true), label(cmd));
        c.log("result", `MeshOutline: XY convex-hull outline of ${mesh.name} (${hull.length} pts).`);
        return true;
      }
      if (cmd === "dupfaceborder") {
        if (tris.length === 0) return true;
        const raw = Math.round(o.num(["FaceIndex", "Index"], -1));
        const idx = raw >= 0 ? clampInt(raw, 0, tris.length - 1) : tris.length - 1;
        const tri = tris[idx] as TriPts;
        c.addCurve(makeCurve([...tri], "DupFaceBorder", "Polyline", true), label(cmd));
        c.log("result", `DupFaceBorder: face ${idx} border of ${mesh.name} duplicated (${fmtP(tri[0])} …).`);
        return true;
      }
      // dupedge / dupmeshedge
      if (cmd === "dupmeshedge") {
        const curves: CurveData[] = [];
        for (let i = 0; i + 1 < mesh.edges.length && curves.length < 512; i += 2) {
          curves.push(makeCurve([mesh.edges[i] as Pt, mesh.edges[i + 1] as Pt], `DupMeshEdge ${curves.length + 1}`, "Line"));
        }
        if (curves.length === 0) {
          c.log("info", `DupMeshEdge: ${mesh.name} carries no explicit edges.`);
          return true;
        }
        c.addCurves(curves, label(cmd));
        c.log("result", `DupMeshEdge: duplicated ${curves.length} mesh edge(s) of ${mesh.name}.`);
        return true;
      }
      const rawE = Math.round(o.num(["EdgeIndex", "Index"], 0));
      let a: Pt | undefined;
      let b: Pt | undefined;
      if (mesh.edges.length >= 2) {
        const pairs = Math.floor(mesh.edges.length / 2);
        const ei = clampInt(rawE < 0 ? pairs - 1 : rawE, 0, pairs - 1);
        a = mesh.edges[ei * 2] as Pt;
        b = mesh.edges[ei * 2 + 1] as Pt;
      } else if (tris.length > 0) {
        const tri = tris[0] as TriPts;
        a = tri[0];
        b = tri[1];
      }
      if (!a || !b) {
        c.log("info", `DupEdge: ${mesh.name} has no edges to duplicate.`);
        return true;
      }
      c.addCurve(makeCurve([a, b], "DupEdge", "Line"), label(cmd));
      c.log("result", `DupEdge: edge ${fmtP(a)} → ${fmtP(b)} from ${mesh.name}.`);
      return true;
    }
    case "createuvcrv": {
      const mesh = targetMeshOr(c, "CreateUVCrv");
      if (!mesh) return true;
      const b = meshBounds(mesh);
      if (!b) return true;
      const uFrac = clamp(o.num(["U"], 0.5), 0, 1);
      const vFrac = clamp(o.num(["V"], 0.5), 0, 1);
      const xVal = b.min[0] + uFrac * (b.max[0] - b.min[0]);
      const yVal = b.min[1] + vFrac * (b.max[1] - b.min[1]);
      const uPts = planeSectionPoints(mesh, 0, xVal).sort((p, q) => p[1] - q[1] || p[2] - q[2]);
      const vPts = planeSectionPoints(mesh, 1, yVal).sort((p, q) => p[0] - q[0] || p[2] - q[2]);
      const curves: CurveData[] = [];
      if (uPts.length >= 2) curves.push(makeCurve(uPts, "CreateUVCrv U", "Polyline"));
      if (vPts.length >= 2) curves.push(makeCurve(vPts, "CreateUVCrv V", "Polyline"));
      if (curves.length === 0) {
        c.log("info", `CreateUVCrv: no U/V sections found on ${mesh.name} at U=${fmt(uFrac)}, V=${fmt(vFrac)}.`);
        return true;
      }
      c.addCurves(curves, label("CreateUVCrv"));
      c.log("result", `CreateUVCrv: ${curves.length} isocurve(s) on ${mesh.name} (U=${fmt(uFrac)} x=${fmt(xVal)}, V=${fmt(vFrac)} y=${fmt(yVal)}).`);
      return true;
    }
    case "applycrv": {
      const mesh = targetMeshOr(c, "ApplyCrv");
      const src = selectedCurveOr(c, "ApplyCrv");
      if (!mesh || !src) return true;
      const pts = curvePts(src).map((p) => closestPointOnMesh(mesh, p).point);
      c.addCurve(makeCurve(pts, "ApplyCrv", "Nurbs", src.closed), label("ApplyCrv"));
      c.log("result", `ApplyCrv: projected ${src.name ?? "curve"} onto ${mesh.name} (${pts.length} pts on the surface).`);
      return true;
    }
    case "insertcontrolpoint": {
      const src = selectedCurveOr(c, "InsertControlPoint");
      if (!src) return true;
      const pts = curvePts(src);
      if (pts.length < 2) {
        c.log("error", "InsertControlPoint: curve needs at least two points.");
        return true;
      }
      const raw = Math.round(o.num(["Index", "Segment"], Math.floor((pts.length - 1) / 2)));
      const seg = clampInt(raw, 0, pts.length - 2);
      const at = o.vecUnlessDefault(["Point", "Location"], [0, 0, 0], scalePt(addPt(pts[seg] as Pt, pts[seg + 1] as Pt), 0.5));
      const next = [...pts.slice(0, seg + 1), at, ...pts.slice(seg + 1)];
      c.updateCurve(cloneCurvePts(src, next, src.closed));
      c.log("result", `InsertControlPoint: inserted ${fmtP(at)} after point ${seg} of ${src.name ?? "curve"}.`);
      return true;
    }
    case "insertkink": {
      const src = selectedCurveOr(c, "InsertKink");
      if (!src) return true;
      const pts = curvePts(src);
      if (pts.length < 2) {
        c.log("error", "InsertKink: curve needs at least two points.");
        return true;
      }
      const raw = Math.round(o.num(["Index", "Segment"], Math.floor((pts.length - 1) / 2)));
      const seg = clampInt(raw, 0, pts.length - 2);
      const mid = scalePt(addPt(pts[seg] as Pt, pts[seg + 1] as Pt), 0.5);
      const next = [...pts.slice(0, seg + 1), mid, mid, ...pts.slice(seg + 1)];
      c.updateCurve(cloneCurvePts(src, next, src.closed));
      c.log("result", `InsertKink: doubled the midpoint of span ${seg} on ${src.name ?? "curve"} (sharp corner).`);
      return true;
    }
    case "removeknot": {
      const src = selectedCurveOr(c, "RemoveKnot");
      if (!src) return true;
      let pts = curvePts(src);
      if (pts.length <= 2) {
        c.log("error", "RemoveKnot: curve needs more than two points.");
        return true;
      }
      const count = clampInt(o.num(["Count"], 1), 1, Math.max(1, pts.length - 2));
      for (let k = 0; k < count && pts.length > 2; k += 1) {
        const raw = Math.round(o.num(["Index"], Math.floor(pts.length / 2)));
        const idx = clampInt(raw, 1, pts.length - 2);
        pts = [...pts.slice(0, idx), ...pts.slice(idx + 1)];
      }
      c.updateCurve(cloneCurvePts(src, pts, src.closed));
      c.log("result", `RemoveKnot: removed ${count} interior knot(s) from ${src.name ?? "curve"} (${pts.length} pts left).`);
      return true;
    }
    case "endbulge": {
      const src = selectedCurveOr(c, "EndBulge");
      if (!src) return true;
      const pts = curvePts(src);
      if (pts.length < 3) {
        c.log("error", "EndBulge: curve needs at least three points.");
        return true;
      }
      const amount = o.num(["Distance", "Bulge", "Amount"], 1);
      const atEnd = o.bool(["AtEnd", "End"], true);
      const next = pts.map(copyPt);
      if (atEnd) {
        const end = pts[pts.length - 1] as Pt;
        const prev = pts[pts.length - 2] as Pt;
        const dirv = normalizePt(subPt(end, prev), [1, 0, 0]);
        const target = prev === undefined ? end : addPt(end, scalePt(dirv, amount));
        if (next.length >= 2) next[next.length - 2] = addPt(prev, scalePt(dirv, amount * 0.5));
        void target;
        next[next.length - 1] = addPt(end, scalePt(dirv, amount));
      } else {
        const start = pts[0] as Pt;
        const nxt = pts[1] as Pt;
        const dirv = normalizePt(subPt(start, nxt), [1, 0, 0]);
        next[1] = addPt(nxt, scalePt(dirv, amount * 0.5));
        next[0] = addPt(start, scalePt(dirv, amount));
      }
      c.updateCurve(cloneCurvePts(src, next, src.closed));
      c.log("result", `EndBulge: pushed the ${atEnd ? "end" : "start"} of ${src.name ?? "curve"} out by ${fmt(amount)}.`);
      return true;
    }
    case "converttosinglespans": {
      const src = selectedCurveOr(c, "ConvertToSingleSpans");
      if (!src) return true;
      const per = clampInt(o.num(["SegmentsPerSpan", "PerSpan", "Subdivisions"], 4), 1, 32);
      const pts = catmullRomSample(curvePts(src), per, src.closed);
      c.updateCurve(cloneCurvePts(src, pts, src.closed));
      c.log("result", `ConvertToSingleSpans: subdivided each span of ${src.name ?? "curve"} ×${per} (${pts.length} pts).`);
      return true;
    }
    case "makeuniform": {
      const src = selectedCurveOr(c, "MakeUniform");
      if (!src) return true;
      const base = curvePts(src);
      const count = clampInt(o.num(["Count", "Points"], Math.max(2, base.length)), 2, 1024);
      const pts = resamplePolyline(base, count, src.closed);
      c.updateCurve(cloneCurvePts(src, pts, src.closed));
      c.log("result", `MakeUniform: respaced ${src.name ?? "curve"} uniformly (${pts.length} pts).`);
      return true;
    }
    case "makeperiodic": {
      const src = selectedCurveOr(c, "MakePeriodic");
      if (!src) return true;
      const pts = curvePts(src);
      if (pts.length < 3) {
        c.log("error", "MakePeriodic: curve needs at least three points.");
        return true;
      }
      const smoothed = src.closed ? pts : pts;
      c.updateCurve(cloneCurvePts(src, smoothed, true));
      c.log("result", `MakePeriodic: ${src.name ?? "curve"} is now periodic (seamless closed, ${pts.length} pts).`);
      return true;
    }
    case "makenonperiodic": {
      const src = selectedCurveOr(c, "MakeNonPeriodic");
      if (!src) return true;
      const pts = curvePts(src);
      const opened = src.closed && pts.length >= 3 ? [...pts, pts[0] as Pt] : pts;
      c.updateCurve(cloneCurvePts(src, opened, false));
      c.log("result", `MakeNonPeriodic: opened ${src.name ?? "curve"} (shape preserved, ${opened.length} pts).`);
      return true;
    }
    case "matchcrvdir": {
      const sel = c.selectedCurves();
      const target = sel.length >= 2 ? (sel[1] as CurveData) : c.selectedCurve();
      const src = sel[0] ?? target;
      if (!src || !target || src === target) {
        c.log("info", "MatchCrvDir: select two curves — the first adopts the second's direction.");
        return true;
      }
      const a = curvePts(src);
      const b = curvePts(target);
      const dirA = subPt(a[a.length - 1] as Pt, a[0] as Pt);
      const dirB = subPt(b[b.length - 1] as Pt, b[0] as Pt);
      const flip = dotPt(dirA, dirB) < 0;
      const next = flip ? [...a].reverse() : a;
      c.updateCurve(cloneCurvePts(src, next, src.closed));
      c.log("result", `MatchCrvDir: ${src.name ?? "curve"} direction ${flip ? "reversed to match" : "already matches"} ${target.name ?? "target"}.`);
      return true;
    }
    case "deletesubcrv": {
      const src = selectedCurveOr(c, "DeleteSubCrv");
      if (!src) return true;
      const pts = curvePts(src);
      const start = clampInt(Math.round(o.num(["StartIndex", "Start"], 1)), 0, Math.max(0, pts.length - 1));
      const end = clampInt(Math.round(o.num(["EndIndex", "End"], Math.min(pts.length - 1, start + 1))), start, pts.length - 1);
      const next = [...pts.slice(0, start), ...pts.slice(end + 1)];
      if (next.length < 2) {
        c.log("error", "DeleteSubCrv: that range would remove the whole curve.");
        return true;
      }
      c.updateCurve(cloneCurvePts(src, next, src.closed));
      c.log("result", `DeleteSubCrv: removed points ${start}…${end} from ${src.name ?? "curve"} (${next.length} pts left).`);
      return true;
    }
    case "extractsubcrv": {
      const src = selectedCurveOr(c, "ExtractSubCrv");
      if (!src) return true;
      const pts = curvePts(src);
      const p0 = clamp(o.num(["Parameter0", "StartParam"], 0), 0, 1);
      const p1 = clamp(o.num(["Parameter1", "EndParam"], 1), 0, 1);
      const count = clampInt(o.num(["Segments", "Count"], 24), 2, 512);
      const sub: Pt[] = [];
      for (let i = 0; i <= count; i += 1) {
        sub.push(pointAtParam(pts, p0 + (p1 - p0) * (i / count), src.closed));
      }
      c.addCurve(makeCurve(sub, "ExtractSubCrv", src.kind), label("ExtractSubCrv"));
      c.log("result", `ExtractSubCrv: extracted param ${fmt(p0)}…${fmt(p1)} of ${src.name ?? "curve"} (${sub.length} pts).`);
      return true;
    }
    case "ribbon": {
      const src = selectedCurveOr(c, "Ribbon");
      if (!src) return true;
      const width = Math.abs(o.num(["Width"], 2));
      const pts = resamplePolyline(curvePts(src), clampInt(o.num(["Segments", "Count"], 32), 2, 256), src.closed);
      const rows: Pt[][] = [[], []];
      pts.forEach((p, i) => {
        const tan = tangentAtParam(pts, pts.length <= 1 ? 0 : i / (pts.length - 1), src.closed);
        const { n } = frameFor(tan);
        (rows[0] as Pt[]).push(addPt(p, scalePt(n, -width / 2)));
        (rows[1] as Pt[]).push(addPt(p, scalePt(n, width / 2)));
      });
      const mesh = gridSurfaceMesh(rows.map((r) => r), "Ribbon", { wrapCols: src.closed });
      c.addMesh(mesh, label("Ribbon"));
      c.log("result", `Ribbon: ${fmt(width)}-wide strip along ${src.name ?? "curve"} (${pts.length} stations).`);
      return true;
    }
    case "ribbonoffset": {
      const src = selectedCurveOr(c, "RibbonOffset");
      if (!src) return true;
      const distance = o.num(["Distance", "Offset"], 2);
      const pts = curvePts(src);
      const offset = pts.map((p, i) => {
        const tan = tangentAtParam(pts, pts.length <= 1 ? 0 : i / (pts.length - 1), src.closed);
        const { n } = frameFor(tan, [0, 0, 1]);
        // Planar offset keeps the ribbon in the curve's dominant plane.
        const planarN = normalizePt([n[0], n[1], 0], [1, 0, 0]);
        const usePlanar = Math.abs(tan[2]) < 0.9;
        return addPt(p, scalePt(usePlanar ? planarN : n, distance));
      });
      c.addCurve(makeCurve(offset, "RibbonOffset", "Nurbs", src.closed), label("RibbonOffset"));
      c.log("result", `RibbonOffset: offset ${src.name ?? "curve"} by ${fmt(distance)} (${offset.length} pts).`);
      return true;
    }

    /* ---------------- surface creators ---------------- */
    case "srfptgrid": {
      const fromOpt = o.points();
      let gridPts: Pt[] = fromOpt.length >= 4 ? fromOpt : [[-10, -10, 0], [0, -10, 3], [10, -10, 0], [-10, 0, 4], [0, 0, 7], [10, 0, 4], [-10, 10, 0], [0, 10, 3], [10, 10, 0]];
      let rowsN = clampInt(o.num(["Rows"], 0), 0, 64);
      if (rowsN === 0) {
        rowsN = Math.max(2, Math.round(Math.sqrt(gridPts.length)));
        while (rowsN > 2 && gridPts.length % rowsN !== 0) rowsN -= 1;
      }
      const colsN = Math.max(2, Math.floor(gridPts.length / rowsN));
      gridPts = gridPts.slice(0, rowsN * colsN);
      const sub = clampInt(o.num(["Samples", "Subdivisions"], 6), 1, 24);
      const grid: Pt[][] = [];
      const at = (r: number, cc: number): Pt => gridPts[r * colsN + cc] as Pt;
      for (let r = 0; r < rowsN - 1; r += 1) {
        for (let s = 0; s < sub; s += 1) {
          const row: Pt[] = [];
          const tr = s / sub;
          for (let cc = 0; cc < colsN - 1; cc += 1) {
            for (let t2 = 0; t2 < sub; t2 += 1) {
              const tc = t2 / sub;
              const p00 = at(r, cc);
              const p10 = at(r + 1, cc);
              const p01 = at(r, cc + 1);
              const p11 = at(r + 1, cc + 1);
              const top = addPt(scalePt(p00, 1 - tc), scalePt(p01, tc));
              const bot = addPt(scalePt(p10, 1 - tc), scalePt(p11, tc));
              row.push(addPt(scalePt(top, 1 - tr), scalePt(bot, tr)));
            }
          }
          row.push(addPt(scalePt(at(r, colsN - 1), 1 - tr), scalePt(at(r + 1, colsN - 1), tr)));
          grid.push(row);
        }
      }
      const lastRow: Pt[] = [];
      for (let cc = 0; cc < colsN - 1; cc += 1) {
        for (let t2 = 0; t2 < sub; t2 += 1) {
          const tc = t2 / sub;
          lastRow.push(addPt(scalePt(at(rowsN - 1, cc), 1 - tc), scalePt(at(rowsN - 1, cc + 1), tc)));
        }
      }
      lastRow.push(at(rowsN - 1, colsN - 1));
      grid.push(lastRow);
      const mesh = gridSurfaceMesh(grid, "SrfPtGrid");
      c.addMesh(mesh, label("SrfPtGrid"));
      c.log("result", `SrfPtGrid: surface through ${rowsN}×${colsN} points (${grid.length}×${(grid[0] as Pt[]).length} samples).`);
      return true;
    }
    case "srfcontrolptgrid": {
      const fromOpt = o.points();
      const ctrl: Pt[] = fromOpt.length >= 4 ? fromOpt : [[-10, -10, 0], [0, -12, 0], [10, -10, 0], [-12, 0, 2], [0, 0, 9], [12, 0, 2], [-10, 10, 0], [0, 12, 0], [10, 10, 0]];
      let rowsN = clampInt(o.num(["Rows"], 0), 0, 64);
      if (rowsN === 0) {
        rowsN = Math.max(2, Math.round(Math.sqrt(ctrl.length)));
        while (rowsN > 2 && ctrl.length % rowsN !== 0) rowsN -= 1;
      }
      const colsN = Math.max(2, Math.floor(ctrl.length / rowsN));
      const sub = clampInt(o.num(["Samples", "Subdivisions"], 8), 1, 24);
      const getC = (r: number, cc: number): Pt => {
        const rr = clampInt(r, 0, rowsN - 1);
        const ccc = clampInt(cc, 0, colsN - 1);
        return ctrl[rr * colsN + ccc] as Pt;
      };
      const bspline = (p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: number): Pt => {
        const t2 = t * t;
        const t3 = t2 * t;
        const w0 = (1 - t) ** 3 / 6;
        const w1 = (3 * t3 - 6 * t2 + 4) / 6;
        const w2 = (-3 * t3 + 3 * t2 + 3 * t + 1) / 6;
        const w3 = t3 / 6;
        return addPt(addPt(scalePt(p0, w0), scalePt(p1, w1)), addPt(scalePt(p2, w2), scalePt(p3, w3)));
      };
      const grid: Pt[][] = [];
      for (let r = 0; r < rowsN - 1; r += 1) {
        for (let s = 0; s <= sub; s += 1) {
          const tr = s / sub;
          const row: Pt[] = [];
          for (let cc = 0; cc < colsN - 1; cc += 1) {
            for (let t2 = 0; t2 < sub; t2 += 1) {
              const tc = t2 / sub;
              // Bicubic B-spline patch over the 4×4 control neighbourhood.
              const patchRows: Pt[] = [];
              for (let dr = -1; dr <= 2; dr += 1) {
                patchRows.push(bspline(getC(r + dr, cc - 1), getC(r + dr, cc), getC(r + dr, cc + 1), getC(r + dr, cc + 2), tc));
              }
              row.push(bspline(patchRows[0] as Pt, patchRows[1] as Pt, patchRows[2] as Pt, patchRows[3] as Pt, tr));
            }
          }
          const patchRows: Pt[] = [];
          for (let dr = -1; dr <= 2; dr += 1) {
            patchRows.push(bspline(getC(r + dr, colsN - 2), getC(r + dr, colsN - 1), getC(r + dr, colsN - 1), getC(r + dr, colsN - 1), 1));
          }
          row.push(bspline(patchRows[0] as Pt, patchRows[1] as Pt, patchRows[2] as Pt, patchRows[3] as Pt, tr));
          grid.push(row);
        }
      }
      const mesh = gridSurfaceMesh(grid, "SrfControlPtGrid");
      c.addMesh(mesh, label("SrfControlPtGrid"));
      c.log("result", `SrfControlPtGrid: B-spline surface from a ${rowsN}×${colsN} control grid (surface does not pass through interior controls).`);
      return true;
    }
    case "devloft": {
      const sel = c.selectedCurves();
      const profiles: CurveData[] =
        sel.length >= 2 ? sel : sel.length === 1 ? [sel[0] as CurveData, offsetCurveCopy(sel[0] as CurveData, o.vec(["Offset", "Step"], [0, 0, 6]))] : [];
      const count = clampInt(o.num(["Segments", "Count"], 32), 3, 256);
      const closed = o.bool(["Closed"], false);
      let mesh: TriMeshData;
      if (profiles.length >= 2) {
        mesh = loftProfiles(profiles, count, closed || profiles.some((p) => p.closed), "DevLoft");
      } else {
        mesh = gridSurfaceMesh([
          [[-10, -5, 0], [0, -5, 2], [10, -5, 0]],
          [[-10, 5, 0], [0, 5, 2], [10, 5, 0]],
        ].map((r) => r as Pt[]), "DevLoft");
      }
      c.addMesh(mesh, label("DevLoft"));
      c.log("result", `DevLoft: ruled (developable) loft through ${Math.max(2, profiles.length)} profile(s), ${count} stations.`);
      return true;
    }
    case "drape": {
      const target = targetMeshOr(c, "Drape");
      const spacing = Math.max(0.05, Math.abs(o.num(["Spacing", "Step", "Resolution"], 2)));
      const center = o.vecUnlessDefault(["Center"], [0, 0, 0], target ? (meshBounds(target)?.center ?? [0, 0, 0]) : [0, 0, 0]);
      const width = Math.abs(o.num(["Width"], 20));
      const depth = Math.abs(o.num(["Depth", "Height"], 20));
      const nx = clampInt(Math.round(width / spacing) + 1, 2, 96);
      const ny = clampInt(Math.round(depth / spacing) + 1, 2, 96);
      const rows: Pt[][] = [];
      for (let iy = 0; iy < ny; iy += 1) {
        const row: Pt[] = [];
        for (let ix = 0; ix < nx; ix += 1) {
          const x = center[0] - width / 2 + (width * ix) / (nx - 1);
          const y = center[1] - depth / 2 + (depth * iy) / (ny - 1);
          let z: number;
          if (target) {
            z = surfaceHeightAt(target, x, y) ?? center[2];
          } else {
            z = center[2] + 2 * Math.sin(x * 0.4) * Math.cos(y * 0.4);
          }
          row.push([x, y, z + o.num(["Offset"], 0.05)]);
        }
        rows.push(row);
      }
      const mesh = gridSurfaceMesh(rows, "Drape");
      c.addMesh(mesh, label("Drape"));
      c.log("result", `Drape: ${nx}×${ny} sheet draped over ${target?.name ?? "a default bump"} at spacing ${fmt(spacing)}.`);
      return true;
    }
    case "drapept": {
      const mesh = targetMeshOr(c, "DrapePt");
      if (!mesh) return true;
      const src = c.selectedCurve();
      const targets: Pt[] = src
        ? curvePts(src)
        : [o.vecUnlessDefault(["Point", "Center"], [0, 0, 0], defaultSurfacePoint(mesh))];
      const projected = targets.map((p) => closestPointOnMesh(mesh, p).point);
      c.addCurves(projected.map((p, i) => makeCurve([p], `DrapePt ${i + 1}`, "Polyline")), label("DrapePt"));
      c.log("result", `DrapePt: ${projected.length} point(s) draped onto ${mesh.name} — e.g. ${fmtP(projected[0] as Pt)}.`);
      return true;
    }
    case "heightfield": {
      const center = o.vec(["Center"], [0, 0, 0]);
      const width = Math.abs(o.num(["Width"], 30));
      const depth = Math.abs(o.num(["Depth", "Height"], 30));
      const res = clampInt(o.num(["Resolution", "Segments"], 25), 2, 128);
      const amp = o.num(["Amplitude", "Height"], 4);
      const freq = Math.abs(o.num(["Frequency"], 0.45)) || 0.45;
      const seed = o.num(["Seed"], 1.7);
      const rows: Pt[][] = [];
      for (let iy = 0; iy < res; iy += 1) {
        const row: Pt[] = [];
        for (let ix = 0; ix < res; ix += 1) {
          const x = center[0] - width / 2 + (width * ix) / (res - 1);
          const y = center[1] - depth / 2 + (depth * iy) / (res - 1);
          const z =
            center[2] +
            amp * (Math.sin(freq * x + seed) * Math.cos(freq * y * 0.8) + 0.5 * Math.sin(2.1 * freq * x + 1.3 * freq * y + seed));
          row.push([x, y, z]);
        }
        rows.push(row);
      }
      const mesh = gridSurfaceMesh(rows, "Heightfield");
      c.addMesh(mesh, label("Heightfield"));
      c.log("result", `Heightfield: ${res}×${res} over ${fmt(width)}×${fmt(depth)}, amplitude ${fmt(amp)}.`);
      return true;
    }
    case "paraboloid": {
      const center = o.vec(["Center"], [0, 0, 0]);
      const rx = Math.max(0.1, Math.abs(o.num(["RadiusX", "RadiusU", "Width"], 12)));
      const ry = Math.max(0.1, Math.abs(o.num(["RadiusY", "RadiusV", "Depth"], 12)));
      const height = o.num(["Height"], 6);
      const res = clampInt(o.num(["Resolution", "Segments"], 24), 4, 96);
      const rows: Pt[][] = [];
      for (let iy = 0; iy < res; iy += 1) {
        const row: Pt[] = [];
        for (let ix = 0; ix < res; ix += 1) {
          const x = -rx + (2 * rx * ix) / (res - 1);
          const y = -ry + (2 * ry * iy) / (res - 1);
          const z = center[2] + height * ((x / rx) ** 2 + (y / ry) ** 2);
          row.push([center[0] + x, center[1] + y, z]);
        }
        rows.push(row);
      }
      const mesh = gridSurfaceMesh(rows, "Paraboloid");
      c.addMesh(mesh, label("Paraboloid"));
      c.log("result", `Paraboloid: elliptic paraboloid rx=${fmt(rx)}, ry=${fmt(ry)}, rim height ${fmt(height)}.`);
      return true;
    }
    case "truncatedpyramid": {
      const center = o.vec(["Center"], [0, 0, 0]);
      const width = Math.max(0.1, Math.abs(o.num(["Width", "BaseWidth"], 16)));
      const depth = Math.max(0.1, Math.abs(o.num(["Depth", "BaseDepth"], 16)));
      const topW = clamp(Math.abs(o.num(["TopWidth", "WidthTop"], width * 0.5)), 0.01, 1e6);
      const topD = clamp(Math.abs(o.num(["TopDepth", "DepthTop"], depth * 0.5)), 0.01, 1e6);
      const height = Math.max(0.1, Math.abs(o.num(["Height"], 10)));
      const z0 = center[2] - height / 2;
      const z1 = center[2] + height / 2;
      const bot: Pt[] = [
        [center[0] - width / 2, center[1] - depth / 2, z0],
        [center[0] + width / 2, center[1] - depth / 2, z0],
        [center[0] + width / 2, center[1] + depth / 2, z0],
        [center[0] - width / 2, center[1] + depth / 2, z0],
      ];
      const top: Pt[] = [
        [center[0] - topW / 2, center[1] - topD / 2, z1],
        [center[0] + topW / 2, center[1] - topD / 2, z1],
        [center[0] + topW / 2, center[1] + topD / 2, z1],
        [center[0] - topW / 2, center[1] + topD / 2, z1],
      ];
      const mesh2 = emptyMeshData("TruncatedPyramid");
      for (let i = 0; i < 4; i += 1) {
        const j = (i + 1) % 4;
        addQuad(mesh2, bot[i] as Pt, bot[j] as Pt, top[j] as Pt, top[i] as Pt);
        addEdge(mesh2, bot[i] as Pt, bot[j] as Pt);
        addEdge(mesh2, top[i] as Pt, top[j] as Pt);
        addEdge(mesh2, bot[i] as Pt, top[i] as Pt);
      }
      addQuad(mesh2, top[0] as Pt, top[1] as Pt, top[2] as Pt, top[3] as Pt);
      const botCenter: Pt = [center[0], center[1], z0];
      for (let i = 0; i < 4; i += 1) {
        const j = (i + 1) % 4;
        addTri(mesh2, botCenter, bot[j] as Pt, bot[i] as Pt);
      }
      c.addMesh(mesh2, label("TruncatedPyramid"));
      c.log("result", `TruncatedPyramid: base ${fmt(width)}×${fmt(depth)} → top ${fmt(topW)}×${fmt(topD)}, height ${fmt(height)}.`);
      return true;
    }
    case "extrudesrf": {
      const selected = c.selectedMeshes();
      if (selected.length !== 1 || c.selectedCurves().length) {
        c.log("error", "ExtrudeSrf: select exactly one planar surface.");
        return true;
      }
      try {
        const height = Number(o.str(["Height", "Distance"], ""));
        const raw = o.str(["Direction", "Axis"], "");
        const direction = o.has("Direction") || o.has("Axis") || (raw && raw !== "0,0,1")
          ? raw.split(",").map(v => v.trim() ? Number(v) : NaN) : undefined;
        if (direction && direction.length !== 3) throw Error("Direction needs three coordinates.");
        const solid = extrudePlanarSurface(selected[0], height, direction as Pt | undefined);
        c.addMesh(solid, "ExtrudeSrf");
        c.log("result", "ExtrudeSrf: created a closed solid.");
      } catch (error) {
        c.log("error", "ExtrudeSrf: " + (error instanceof Error ? error.message : String(error)));
      }
      return true;
    }
    case "extrudesrftapered":
    case "extrudesrftopoint":
    case "extrudesrfalongcrv": {
      const src = targetMeshOr(c, cmd);
      if (!src) return true;
      const height = o.num(["Height", "Distance"], 10);
      const dir = normalizePt(o.vec(["Direction", "Axis"], [0, 0, 1]), [0, 0, 1]);
      const loop = boundaryLoopOf(src);
      if (loop.length < 3) {
        c.log("error", `${cmd}: could not determine a boundary loop on ${src.name}.`);
        return true;
      }
      const steps = clampInt(o.num(["Steps", "Segments"], 4), 1, 32);
      const center = centroidPt(loop);
      const tris: TriPts[] = [];
      const rings: Pt[][] = [];
      if (cmd === "extrudesrfalongcrv") {
        const path = c.selectedCurve();
        const pathPts = path ? resamplePolyline(curvePts(path), Math.max(2, steps), false) : [center, addPt(center, scalePt(dir, height))];
        const start = pathPts[0] as Pt;
        for (const pp of pathPts) rings.push(loop.map((p) => addPt(pp, subPt(p, start))));
      } else {
        const apex = o.vecUnlessDefault(["Point", "Apex", "ToPoint"], [0, 0, 0], addPt(center, scalePt(dir, Math.abs(height) * 2)));
        const topScale = clamp(o.num(["TopScale", "Scale"], 1), 0.01, 10);
        for (let s = 0; s <= steps; s += 1) {
          const t = steps === 0 ? 0 : s / steps;
          if (cmd === "extrudesrftapered") {
            const sc = 1 + (topScale - 1) * t;
            rings.push(loop.map((p) => addPt(addPt(center, scalePt(subPt(p, center), sc)), scalePt(dir, height * t))));
          } else {
            rings.push(loop.map((p) => addPt(scalePt(p, 1 - t), scalePt(apex, t))));
          }
        }
      }
      for (let s = 0; s + 1 < rings.length; s += 1) {
        const r0 = rings[s] as Pt[];
        const r1 = rings[s + 1] as Pt[];
        for (let i = 0; i < loop.length; i += 1) {
          const j = (i + 1) % loop.length;
          tris.push([r0[i] as Pt, r0[j] as Pt, r1[j] as Pt]);
          tris.push([r0[i] as Pt, r1[j] as Pt, r1[i] as Pt]);
        }
      }
      // Caps: original triangulation at first ring offset (relative translation).
      const capOffset = subPt(rings[0]?.[0] as Pt, loop[0] as Pt);
      for (const tri of meshTriPts(src)) {
        tris.push(tri.map((p) => addPt(p, capOffset)) as unknown as TriPts);
      }
      const endOffset = subPt(rings[rings.length - 1]?.[0] as Pt, loop[0] as Pt);
      if (cmd !== "extrudesrftopoint") {
        for (const tri of meshTriPts(src)) {
          tris.push(tri.map((p) => addPt(p, endOffset)).reverse() as unknown as TriPts);
        }
      }
      const mesh = rebuildLike(src, tris, `${src.name} (${cmd})`);
      mesh.name = `${src.name} extruded`;
      const bordered = soupMesh(mesh.name, tris);
      bordered.color = [...src.color] as [number, number, number];
      bordered.layer = src.layer;
      for (const [a, b] of boundarySegments(tris)) addEdge(bordered, a, b);
      for (let i = 0; i < loop.length; i += 1) {
        const j = (i + 1) % loop.length;
        addEdge(bordered, rings[0]?.[i] as Pt, rings[rings.length - 1]?.[i] as Pt);
        void j;
      }
      c.addMesh(bordered, label(cmd));
      c.log("result", `${cmd}: extruded boundary of ${src.name} (${rings.length} rings × ${loop.length} pts).`);
      return true;
    }
    case "extrudecrvalongcrv": {
      const sel = c.selectedCurves();
      const profile = sel[0] ?? c.selectedCurve();
      const pathCurve = sel[1] ?? (sel.length === 1 ? undefined : undefined);
      if (!profile || !pathCurve) {
        // Fallback: sweep the selected curve through a default vertical path.
        const pcurve = profile ?? makeCurve([[-3, 0, 0], [0, 3, 2], [3, 0, 0]], "Profile", "Polyline");
        const profPts = resamplePolyline(curvePts(pcurve), clampInt(o.num(["ProfileSegments"], 12), 3, 128), pcurve.closed);
        const steps = clampInt(o.num(["Steps", "Segments"], 24), 2, 128);
        const height = o.num(["Height"], 12);
        const lifted: Pt[][] = [];
        for (let s = 0; s <= steps; s += 1) {
          const lift: Pt = [0, 0, (height * s) / steps];
          lifted.push(profPts.map((p) => addPt(p, lift)));
        }
        const mesh = gridSurfaceMesh(lifted, "ExtrudeCrvAlongCrv", { wrapCols: pcurve.closed });
        c.addMesh(mesh, label(cmd));
        c.log("info", "ExtrudeCrvAlongCrv: select a profile curve and a path curve — swept along a default vertical path.");
        return true;
      }
      const steps = clampInt(o.num(["Steps", "Segments"], 24), 2, 128);
      const profPts = resamplePolyline(curvePts(profile), clampInt(o.num(["ProfileSegments"], profile.points.length), 3, 256), profile.closed);
      const pathPts = resamplePolyline(curvePts(pathCurve), steps + 1, pathCurve.closed);
      const start = profPts[0] as Pt;
      const pathStart = pathPts[0] as Pt;
      void pathStart;
      const rows = pathPts.map((pp) => profPts.map((p) => addPt(pp, subPt(p, start))));
      const mesh = gridSurfaceMesh(rows, "ExtrudeCrvAlongCrv", { wrapCols: profile.closed });
      c.addMesh(mesh, label(cmd));
      c.log("result", `ExtrudeCrvAlongCrv: swept ${profile.name ?? "profile"} along ${pathCurve.name ?? "path"} (${steps + 1} stations).`);
      return true;
    }
    case "connectsrf": {
      const selC = c.selectedCurves();
      const selM = c.selectedMeshes();
      const count = clampInt(o.num(["Segments", "Count"], 32), 3, 256);
      let mesh: TriMeshData;
      let note: string;
      if (selC.length >= 2) {
        mesh = loftProfiles(selC, count, selC.some((p) => p.closed), "ConnectSrf");
        note = `between curves ${selC[0]?.name ?? "A"} and ${selC[1]?.name ?? "B"}`;
      } else if (selM.length >= 2) {
        const a = resamplePolyline(boundaryLoopOf(selM[0] as TriMeshData), count, true);
        const b = resamplePolyline(boundaryLoopOf(selM[1] as TriMeshData), count, true);
        mesh = gridSurfaceMesh([a, b], "ConnectSrf", { wrapCols: true });
        note = `between ${selM[0]?.name} and ${selM[1]?.name} outlines`;
      } else {
        mesh = gridSurfaceMesh([
          [[-10, -4, 0], [0, -4, 3], [10, -4, 0]],
          [[-10, 4, 2], [0, 4, 6], [10, 4, 2]],
        ].map((r) => r as Pt[]), "ConnectSrf");
        note = "default bridge (select two curves or two surfaces)";
      }
      c.addMesh(mesh, label("ConnectSrf"));
      c.log("result", `ConnectSrf: connecting surface ${note}.`);
      return true;
    }
    case "mergesrf": {
      c.log("error", "MergeSrf：暂不支持安全合并曲面，未修改模型。Safe surface merge unavailable; no geometry changed.");
      return true;
    }
    case "matchsrf": {
      const sel = c.selectedMeshes();
      const src = sel[0] ?? targetMeshOr(c, "MatchSrf");
      const target = sel[1] ?? c.meshes().find((m) => src && m.id !== src.id);
      if (!src || !target) {
        c.log("info", "MatchSrf: select a source surface and a target surface.");
        return true;
      }
      const strength = clamp(o.num(["Strength"], 1), 0, 1);
      const tris = meshTriPts(src).map((tri) =>
        tri.map((p) => {
          const hit = closestPointOnMesh(target, p).point;
          return addPt(p, scalePt(subPt(hit, p), strength));
        }) as TriPts,
      );
      c.updateMesh(rebuildLike(src, tris));
      c.log("result", `MatchSrf: matched ${src.name} onto ${target.name} (strength ${fmt(strength)}).`);
      return true;
    }
    case "fitsrf": {
      const src = targetMeshOr(c, "FitSrf");
      if (!src) return true;
      const iterations = clampInt(o.num(["Iterations", "Smooth"], 2), 1, 20);
      const strength = clamp(o.num(["Strength"], 0.5), 0, 1);
      const tris = smoothMeshTris(meshTriPts(src), iterations, strength);
      c.updateMesh(rebuildLike(src, tris));
      c.log("result", `FitSrf: smoothed/fitted ${src.name} (${iterations} Laplacian passes, strength ${fmt(strength)}).`);
      return true;
    }
    case "flattensrf": {
      const src = targetMeshOr(c, "FlattenSrf");
      if (!src) return true;
      const b = meshBounds(src);
      if (!b) return true;
      const normal = normalizePt(o.vec(["Normal"], [0, 0, 1]), [0, 0, 1]);
      const origin = centroidPt(src.positions.map(copyPt));
      void b;
      const tris = meshTriPts(src).map((tri) =>
        tri.map((p) => {
          const rel = subPt(p, origin);
          return subPt(p, scalePt(normal, dotPt(rel, normal)));
        }) as TriPts,
      );
      c.updateMesh(rebuildLike(src, tris));
      c.log("result", `FlattenSrf: flattened ${src.name} onto the plane through ${fmtP(origin)} (normal ${fmtP(normal)}).`);
      return true;
    }
    case "filletsrfcrv": {
      const mesh = targetMeshOr(c, "FilletSrfCrv");
      const src = c.selectedCurve();
      if (!mesh || !src) return true;
      const radius = Math.abs(o.num(["Radius"], 1)) || 1;
      const pts = resamplePolyline(curvePts(src), clampInt(o.num(["Segments", "Count"], 32), 3, 256), src.closed);
      const rows: Pt[][] = [[], [], []];
      pts.forEach((p) => {
        const proj = closestPointOnMesh(mesh, p).point;
        const midBase = scalePt(addPt(p, proj), 0.5);
        const bulgeDir = normalizePt(subPt(midBase, proj), [0, 0, 1]);
        (rows[0] as Pt[]).push(p);
        (rows[1] as Pt[]).push(addPt(midBase, scalePt(bulgeDir, radius * 0.35)));
        (rows[2] as Pt[]).push(proj);
      });
      const strip = gridSurfaceMesh(rows, "FilletSrfCrv", { wrapCols: src.closed });
      c.addMesh(strip, label("FilletSrfCrv"));
      c.log("result", `FilletSrfCrv: blend strip (radius ${fmt(radius)}) between ${src.name ?? "curve"} and ${mesh.name}.`);
      return true;
    }
    case "filletsrftorail": {
      const sel = c.selectedCurves();
      if (sel.length < 2) {
        c.log("info", "FilletSrfToRail: select a rail curve and a profile/surface curve.");
        return true;
      }
      const radius = Math.abs(o.num(["Radius"], 1)) || 1;
      const count = clampInt(o.num(["Segments", "Count"], 32), 3, 256);
      const rail = resamplePolyline(curvePts(sel[0] as CurveData), count, (sel[0] as CurveData).closed);
      const prof = resamplePolyline(curvePts(sel[1] as CurveData), count, (sel[1] as CurveData).closed);
      const normal = normalizePt(o.vec(["Normal"], [0, 0, 1]), [0, 0, 1]);
      const rows: Pt[][] = [[], [], []];
      rail.forEach((p, i) => {
        const q = prof[i] as Pt;
        (rows[0] as Pt[]).push(p);
        (rows[1] as Pt[]).push(addPt(scalePt(addPt(p, q), 0.5), scalePt(normal, radius * 0.4)));
        (rows[2] as Pt[]).push(q);
      });
      const strip = gridSurfaceMesh(rows, "FilletSrfToRail", { wrapCols: Boolean(sel[0]?.closed) });
      c.addMesh(strip, label("FilletSrfToRail"));
      c.log("result", `FilletSrfToRail: blend (radius ${fmt(radius)}) from rail ${sel[0]?.name ?? "A"} to ${sel[1]?.name ?? "B"}.`);
      return true;
    }
    case "blendedge": {
      const src = targetMeshOr(c, "BlendEdge");
      if (!src) return true;
      const radius = Math.abs(o.num(["Radius"], 0.5)) || 0.5;
      const threshold = clamp(o.num(["Angle", "Threshold"], 35), 1, 179);
      const tris = meshTriPts(src);
      // Map undirected edge -> incident face normals.
      const edgeFaces = new Map<string, { pts: [Pt, Pt]; normals: Pt[] }>();
      tris.forEach((tri) => {
        const n = normalizePt(crossPt(subPt(tri[1], tri[0]), subPt(tri[2], tri[0])), [0, 0, 1]);
        for (let i = 0; i < 3; i += 1) {
          const a = tri[i] as Pt;
          const b = tri[(i + 1) % 3] as Pt;
          const ka = quantKey(a);
          const kb = quantKey(b);
          const key = ka <= kb ? `${ka}|${kb}` : `${kb}|${ka}`;
          const entry = edgeFaces.get(key) ?? { pts: [a, b] as [Pt, Pt], normals: [] };
          entry.normals.push(n);
          edgeFaces.set(key, entry);
        }
      });
      const cosT = Math.cos((threshold * Math.PI) / 180);
      const sharp: Array<[Pt, Pt]> = [];
      edgeFaces.forEach((entry) => {
        if (entry.normals.length === 2) {
          const d = Math.abs(dotPt(entry.normals[0] as Pt, entry.normals[1] as Pt));
          if (d < cosT) sharp.push(entry.pts);
        }
      });
      if (sharp.length === 0) {
        c.log("info", `BlendEdge: ${src.name} has no edges sharper than ${fmt(threshold)}°.`);
        return true;
      }
      const chains = chainSegments(sharp).sort((a, b) => polylineLength(b) - polylineLength(a));
      const chain = chains[0] as Pt[];
      const tube = pipeCurveMesh(makeCurve(chain, "BlendEdgePath", "Polyline"), radius, 10);
      tube.name = "BlendEdge";
      c.addMesh(tube, label("BlendEdge"));
      c.log("result", `BlendEdge: ${fmt(threshold)}° creases on ${src.name}: ${sharp.length} sharp edge(s); longest (${chain.length} pts) blended with a ${fmt(radius)} fillet tube.`);
      return true;
    }
    case "createsolid": {
      // A triangle fan over boundary chains does not establish an enclosed solid.
      c.log("error", "CreateSolid unavailable: enclosed regions cannot be verified. Model unchanged.");
      return true;
    }
    case "cutplane": {
      const src = targetMeshOr(c, "CutPlane");
      if (!src) return true;
      const point = o.vec(["Point", "Origin"], [0, 0, 0]);
      const normal = normalizePt(o.vec(["Normal"], [0, 0, 1]), [0, 0, 1]);
      const keepPositive = !o.str(["KeepSide", "Side"], "positive").toLowerCase().includes("neg");
      const signed = (p: Pt): number => dotPt(subPt(p, point), normal) * (keepPositive ? 1 : -1);
      const clipped: TriPts[] = [];
      for (const tri of meshTriPts(src)) {
        const poly: Pt[] = [];
        for (let i = 0; i < 3; i += 1) {
          const cur = tri[i] as Pt;
          const nxt = tri[(i + 1) % 3] as Pt;
          const dc = signed(cur);
          const dn = signed(nxt);
          if (dc >= -1e-9) poly.push(cur);
          if ((dc < 0 && dn >= 0) || (dc >= 0 && dn < 0)) {
            const t = dc / (dc - dn);
            poly.push(addPt(cur, scalePt(subPt(nxt, cur), t)));
          }
        }
        for (let i = 1; i + 1 < poly.length; i += 1) {
          clipped.push([poly[0] as Pt, poly[i] as Pt, poly[i + 1] as Pt]);
        }
      }
      if (clipped.length === 0) {
        c.log("error", `CutPlane: nothing of ${src.name} remains on the kept side.`);
        return true;
      }
      // Cap the section loop lying on the plane.
      const onPlane = boundarySegments(clipped).filter(([a, b]) => Math.abs(signed(a)) < 1e-6 && Math.abs(signed(b)) < 1e-6);
      const capped = capChains(clipped, chainSegments(onPlane));
      const next = rebuildLike(src, capped);
      for (const [a, b] of boundarySegments(capped)) addEdge(next, a, b);
      c.updateMesh(next);
      c.log("result", `CutPlane: ${src.name} cut at ${fmtP(point)} (normal ${fmtP(normal)}), kept ${keepPositive ? "positive" : "negative"} side (${capped.length} tris).`);
      return true;
    }

    /* ---------------- holes ---------------- */
    case "roundhole":
    case "placehole":
    case "arrayhole":
    case "arrayholepolar":
    case "copyhole":
    case "revolvedhole": {
      const selected = cmd === "roundhole" ? c.selectedMeshes() : null;
      if (selected && (selected.length !== 1 || c.selectedCurves().length !== 0 || !hasClosedTriangleShell(selected[0]!))) {
        c.log("error", "RoundHole: select one closed mesh. Model unchanged.");
        return true;
      }
      const src = selected ? selected[0] : targetMeshOr(c, cmd);
      if (!src) return true;
      const radius = Math.max(0.01, Math.abs(o.num(["Radius"], 2)));
      const axis = normalizePt(o.vec(["Axis", "Direction", "Normal"], [0, 0, 1]), [0, 0, 1]);
      const b = meshBounds(src);
      const defaultDepth = b ? Math.max(b.size[2], 1) + 1 : radius * 2;
      const depth = Math.max(0.01, Math.abs(o.num(["Depth"], defaultDepth)) || defaultDepth);
      const explicitCenter = o.vec(["Center", "Point"], [0, 0, 0]);
      const centerIsDefault =
        Math.abs(explicitCenter[0]) < 1e-12 && Math.abs(explicitCenter[1]) < 1e-12 && Math.abs(explicitCenter[2]) < 1e-12;
      // Note: updateMesh may re-id blueprint meshes, so lastHole is matched
      // by recency rather than by mesh id.
      const baseCenter: Pt =
        cmd === "copyhole" && centerIsDefault
          ? lastHole
            ? addPt(lastHole.center, [Math.max(6, lastHole.radius * 3), 0, 0])
            : defaultSurfacePoint(src)
          : centerIsDefault
            ? lastHole && cmd === "roundhole"
              ? lastHole.center
              : defaultSurfacePoint(src)
            : explicitCenter;
      const centers: Pt[] = [];
      if (cmd === "arrayhole") {
        const count = clampInt(o.num(["Count"], 3), 1, 64);
        const step = o.vec(["Step", "Spacing"], [6, 0, 0]);
        for (let i = 0; i < count; i += 1) centers.push(addPt(baseCenter, scalePt(step, i)));
      } else if (cmd === "arrayholepolar") {
        const count = clampInt(o.num(["Count"], 6), 1, 64);
        const distR = Math.abs(o.num(["Distance", "Radius"], 10));
        const total = o.num(["Angle", "TotalAngle"], 360);
        const basis = planeBasis(axis);
        for (let i = 0; i < count; i += 1) {
          const a = ((total * i) / (Math.abs(total - 360) < 1e-9 ? count : Math.max(1, count - 1)) * Math.PI) / 180;
          centers.push(addPt(baseCenter, addPt(scalePt(basis.u, distR * Math.cos(a)), scalePt(basis.v, distR * Math.sin(a)))));
        }
      } else {
        centers.push(baseCenter);
      }
      let tris = meshTriPts(src);
      let totalRemoved = 0;
      let firstEntry = 0;
      for (const centerPt of centers) {
        // Snap the centre onto the surface along the axis.
        const surf = closestPointOnMesh(src, centerPt).point;
        const useCenter = dist(centerPt, surf) < dist(centerPt, baseCenter) + 1e9 ? centerPt : surf;
        void useCenter;
        const cut = cutRoundHole(tris, centerPt, radius, depth, axis);
        if (centers.length === 1) firstEntry = cut.entryAxial;
        tris = cut.tris;
        totalRemoved += cut.removed;
      }
      let note = "";
      if (cmd === "revolvedhole") {
        // Counterbore: shallow wider cut on top of the through bore.
        const counterR = Math.max(radius, Math.abs(o.num(["CounterRadius", "CounterboreRadius"], radius * 1.6)));
        const counterD = Math.max(0.01, Math.min(depth, Math.abs(o.num(["CounterDepth"], depth * 0.3)) || depth * 0.3));
        const cut2 = cutRoundHole(tris, centers[0] as Pt, counterR, counterD, axis);
        tris = cut2.tris;
        totalRemoved += cut2.removed;
        note = ` with Ø${fmt(counterR * 2)} counterbore × ${fmt(counterD)} deep`;
      }
      if (cmd === "copyhole" && lastHole) {
        note = ` (copied from ${fmtP(lastHole.center)})`;
      }
      if (totalRemoved === 0) {
        c.log("info", `${cmd}: no triangles removed on ${src.name} — is the centre (${fmtP(baseCenter)}) on the surface with radius ${fmt(radius)}?`);
        return true;
      }
      const updated = rebuildLike(src, tris);
      // Subdivision can leave non-manifold rims even when triangles were
      // removed. Check the actual rebuilt mesh before update or hole history.
      if (cmd === "roundhole" && !hasClosedTriangleShell(updated)) {
        c.log("error", "RoundHole: result is not a closed manifold mesh. Model unchanged.");
        return true;
      }
      for (const [a, bb] of boundarySegments(tris)) addEdge(updated, a, bb);
      c.updateMesh(updated);
      if (centers.length === 1) {
        lastHole = { meshId: src.id, center: centers[0] as Pt, radius, depth, axis, entryAxial: firstEntry };
      }
      c.log(
        "result",
        `${cmd === "roundhole" ? "RoundHole" : cmd === "placehole" ? "PlaceHole" : cmd === "arrayhole" ? "ArrayHole" : cmd === "arrayholepolar" ? "ArrayPolarHole" : cmd === "copyhole" ? "CopyHole" : "RevolvedHole"}: cut ${centers.length} hole(s) R${fmt(radius)}${note} in ${src.name} (${totalRemoved} tris removed/subdivided).`,
      );
      return true;
    }
    case "movehole": {
      const src = targetMeshOr(c, "MoveHole");
      if (!src) return true;
      const delta = o.vec(["Delta", "Offset", "Vector"], [5, 0, 0]);
      if (!lastHole) {
        c.log("info", "MoveHole: no hole recorded yet — run RoundHole first, then MoveHole with Delta=.");
        return true;
      }
      const axis = lastHole.axis;
      let tris = fillRoundHole(meshTriPts(src), lastHole.center, lastHole.radius, axis, lastHole.entryAxial);
      const newCenter = addPt(lastHole.center, delta);
      const cut = cutRoundHole(tris, newCenter, lastHole.radius, lastHole.depth, axis);
      tris = cut.tris;
      lastHole = { ...lastHole, center: newCenter, entryAxial: cut.entryAxial };
      const updated = rebuildLike(src, tris);
      for (const [a, b] of boundarySegments(tris)) addEdge(updated, a, b);
      c.updateMesh(updated);
      c.log("result", `MoveHole: hole on ${src.name} moved by ${fmtP(delta)} → ${fmtP(newCenter)} (old bore capped).`);
      return true;
    }
    case "rotatehole": {
      const src = targetMeshOr(c, "RotateHole");
      if (!src) return true;
      if (!lastHole) {
        c.log("info", "RotateHole: no hole recorded yet — run RoundHole first, then RotateHole with Angle=.");
        return true;
      }
      const pivot = o.vecUnlessDefault(["Center", "Pivot"], [0, 0, 0], (() => {
        const b = meshBounds(src);
        return b ? b.center : ([0, 0, 0] as Pt);
      })());
      const angle = ((o.num(["Angle", "Degrees"], 45) * Math.PI) / 180);
      const axis = lastHole.axis;
      let tris = fillRoundHole(meshTriPts(src), lastHole.center, lastHole.radius, axis, lastHole.entryAxial);
      const newCenter = rotateAroundLine(lastHole.center, pivot, axis, angle);
      const cut = cutRoundHole(tris, newCenter, lastHole.radius, lastHole.depth, axis);
      tris = cut.tris;
      lastHole = { ...lastHole, center: newCenter, entryAxial: cut.entryAxial };
      const updated = rebuildLike(src, tris);
      for (const [a, b] of boundarySegments(tris)) addEdge(updated, a, b);
      c.updateMesh(updated);
      c.log("result", `RotateHole: hole rotated ${fmt((angle * 180) / Math.PI)}° about ${fmtP(pivot)} → ${fmtP(newCenter)}.`);
      return true;
    }
    case "splitface": {
      const src = targetMeshOr(c, "SplitFace");
      if (!src) return true;
      const tris = meshTriPts(src);
      if (tris.length === 0) return true;
      const raw = Math.round(o.num(["FaceIndex", "Index"], -1));
      const idx = raw >= 0 ? clampInt(raw, 0, tris.length - 1) : tris.length - 1;
      const [a, b, cc] = tris[idx] as TriPts;
      const edges: Array<[Pt, Pt, Pt]> = [
        [a, b, cc],
        [b, cc, a],
        [cc, a, b],
      ];
      let longest = edges[0] as [Pt, Pt, Pt];
      let bestLen = -1;
      for (const e of edges) {
        const len = dist(e[0], e[1]);
        if (len > bestLen) {
          bestLen = len;
          longest = e;
        }
      }
      const mid = scalePt(addPt(longest[0], longest[1]), 0.5);
      const next: TriPts[] = [...tris.slice(0, idx), ...tris.slice(idx + 1)];
      next.push([longest[0], mid, longest[2]]);
      next.push([mid, longest[1], longest[2]]);
      c.updateMesh(rebuildLike(src, next));
      c.log("result", `SplitFace: face ${idx} of ${src.name} split along its longest edge at ${fmtP(mid)}.`);
      return true;
    }
    case "foldface": {
      const src = targetMeshOr(c, "FoldFace");
      if (!src) return true;
      const tris = meshTriPts(src);
      if (tris.length === 0) return true;
      const raw = Math.round(o.num(["FaceIndex", "Index"], -1));
      const idx = raw >= 0 ? clampInt(raw, 0, tris.length - 1) : tris.length - 1;
      const [a, b, cc] = tris[idx] as TriPts;
      const pairs: Array<[Pt, Pt]> = [[a, b], [b, cc], [cc, a]];
      let edge = pairs[0] as [Pt, Pt];
      let best = -1;
      for (const pr of pairs) {
        const len = dist(pr[0], pr[1]);
        if (len > best) {
          best = len;
          edge = pr;
        }
      }
      const axis = normalizePt(subPt(edge[1], edge[0]), [1, 0, 0]);
      const faceNormal = normalizePt(crossPt(subPt(b, a), subPt(cc, a)), [0, 0, 1]);
      const perp = normalizePt(crossPt(axis, faceNormal), [0, 1, 0]);
      const angle = (o.num(["Angle", "Degrees"], 30) * Math.PI) / 180;
      const fold = (p: Pt): Pt => {
        const s = dotPt(subPt(p, edge[0]), perp);
        if (s > 1e-9) return rotateAroundLine(p, edge[0], axis, -angle / 2);
        if (s < -1e-9) return rotateAroundLine(p, edge[0], axis, angle / 2);
        return p;
      };
      const next = tris.map((tri) => tri.map(fold) as TriPts);
      const updated = rebuildLike(src, next);
      updated.edges = src.edges.map(fold);
      c.updateMesh(updated);
      c.log("result", `FoldFace: ${src.name} folded ${fmt((angle * 180) / Math.PI)}° along face ${idx}'s longest edge.`);
      return true;
    }
    case "mergecoplanarface": {
      const src = targetMeshOr(c, "MergeCoplanarFace");
      if (!src) return true;
      const tris = meshTriPts(src);
      const tol = clamp(o.num(["Angle", "Tolerance"], 2), 0.01, 90);
      const cosT = Math.cos((tol * Math.PI) / 180);
      const edgeFaces = new Map<string, Pt[]>();
      tris.forEach((tri) => {
        const n = normalizePt(crossPt(subPt(tri[1], tri[0]), subPt(tri[2], tri[0])), [0, 0, 1]);
        for (let i = 0; i < 3; i += 1) {
          const ka = quantKey(tri[i] as Pt);
          const kb = quantKey(tri[(i + 1) % 3] as Pt);
          const key = ka <= kb ? `${ka}|${kb}` : `${kb}|${ka}`;
          const arr = edgeFaces.get(key) ?? [];
          arr.push(n);
          edgeFaces.set(key, arr);
        }
      });
      const internal = new Set<string>();
      let merged = 0;
      edgeFaces.forEach((normals, key) => {
        if (normals.length === 2 && Math.abs(dotPt(normals[0] as Pt, normals[1] as Pt)) > cosT) {
          internal.add(key);
          merged += 1;
        }
      });
      const kept: Pt[] = [];
      for (let i = 0; i + 1 < src.edges.length; i += 2) {
        const a = src.edges[i] as Pt;
        const b = src.edges[i + 1] as Pt;
        const ka = quantKey(a);
        const kb = quantKey(b);
        const key = ka <= kb ? `${ka}|${kb}` : `${kb}|${ka}`;
        if (!internal.has(key)) kept.push(a, b);
      }
      const updated = cloneMesh(src);
      updated.edges = kept;
      c.updateMesh(updated);
      c.log("result", `MergeCoplanarFace: merged ${merged} coplanar edge(s) on ${src.name} (internal edges removed from display).`);
      return true;
    }
    case "moveedge":
    case "moveuntrimmededge":
    case "moveuntrimmedface": {
      const src = targetMeshOr(c, cmd);
      if (!src) return true;
      const delta = o.vec(["Delta", "Offset", "Vector"], [0, 0, 2]);
      const tris = meshTriPts(src);
      let targets: Pt[] = [];
      let what = "";
      if (cmd === "moveuntrimmedface") {
        if (tris.length === 0) return true;
        const raw = Math.round(o.num(["FaceIndex", "Index"], -1));
        const idx = raw >= 0 ? clampInt(raw, 0, tris.length - 1) : tris.length - 1;
        targets = [...(tris[idx] as TriPts)];
        what = `face ${idx}`;
      } else {
        // Longest explicit edge, else longest edge of the last face.
        if (src.edges.length >= 2) {
          let bestLen = -1;
          let bi = 0;
          for (let i = 0; i + 1 < src.edges.length; i += 2) {
            const len = dist(src.edges[i] as Pt, src.edges[i + 1] as Pt);
            if (len > bestLen) {
              bestLen = len;
              bi = i;
            }
          }
          targets = [src.edges[bi] as Pt, src.edges[bi + 1] as Pt];
        } else if (tris.length > 0) {
          const tri = tris[tris.length - 1] as TriPts;
          const pairs: Array<[Pt, Pt]> = [[tri[0], tri[1]], [tri[1], tri[2]], [tri[2], tri[0]]];
          let bestLen = -1;
          for (const pr of pairs) {
            const len = dist(pr[0], pr[1]);
            if (len > bestLen) {
              bestLen = len;
              targets = pr;
            }
          }
        }
        what = "edge";
      }
      if (targets.length === 0) {
        c.log("info", `${cmd}: ${src.name} has no edge/face to move.`);
        return true;
      }
      const movePt = (p: Pt): Pt =>
        targets.some((t) => samePoint(p, t, 1e-3)) ? addPt(p, delta) : p;
      const next = tris.map((tri) => tri.map(movePt) as TriPts);
      const updated = rebuildLike(src, next);
      updated.edges = src.edges.map(movePt);
      c.updateMesh(updated);
      c.log("result", `${cmd}: moved ${what} of ${src.name} by ${fmtP(delta)} (coincident vertices move together).`);
      return true;
    }
    case "unjoinedge": {
      const src = targetMeshOr(c, "UnjoinEdge");
      if (!src) return true;
      if (src.edges.length < 2) {
        c.log("info", `UnjoinEdge: ${src.name} has no joined edges to split.`);
        return true;
      }
      // Longest edge is the unjoin target (EdgeIndex overrides).
      const pairs = Math.floor(src.edges.length / 2);
      const raw = Math.round(o.num(["EdgeIndex", "Index"], -1));
      let targetIdx = 0;
      if (raw >= 0) targetIdx = clampInt(raw, 0, pairs - 1);
      else {
        let bestLen = -1;
        for (let i = 0; i < pairs; i += 1) {
          const len = dist(src.edges[i * 2] as Pt, src.edges[i * 2 + 1] as Pt);
          if (len > bestLen) {
            bestLen = len;
            targetIdx = i;
          }
        }
      }
      const kept: Pt[] = [];
      for (let i = 0; i + 1 < src.edges.length; i += 2) {
        if (i / 2 !== targetIdx) kept.push(src.edges[i] as Pt, src.edges[i + 1] as Pt);
      }
      const updated = cloneMesh(src);
      updated.edges = kept;
      c.updateMesh(updated);
      const a = src.edges[targetIdx * 2] as Pt;
      const b = src.edges[targetIdx * 2 + 1] as Pt;
      c.log("result", `UnjoinEdge: split edge ${fmtP(a)} → ${fmtP(b)} on ${src.name} (geometry stays coincident, edge unjoined).`);
      return true;
    }
    case "untrimholes": {
      // A naked mesh boundary can be the outer border, not an inner trim.
      c.log("error", "UntrimHoles unavailable: a mesh has no original trim surface to restore. Model unchanged.");
      return true;
    }

    /* ---------------- analysis & display ---------------- */
    case "zebraoff": {
      c.setDisplayMode("shaded");
      c.log("result", "ZebraOff: zebra analysis off (shaded display).");
      return true;
    }
    case "emapoff": {
      c.setDisplayMode("shaded");
      c.log("result", "EMapOff: environmental map analysis off (shaded display).");
      return true;
    }
    case "curvatureanalysis": {
      c.setOverlays({ curvatureGraph: true });
      c.log("result", "CurvatureAnalysis: curvature comb ON (green→yellow→red hairlines).");
      return true;
    }
    case "curvatureanalysisoff":
    case "curvaturegraphoff": {
      c.setOverlays({ curvatureGraph: false });
      c.log("result", `${cmd === "curvaturegraphoff" ? "CurvatureGraphOff" : "CurvatureAnalysisOff"}: curvature graph OFF.`);
      return true;
    }
    case "draftangleanalysis": {
      c.setDisplayMode("draftangle");
      c.log("result", "DraftAngleAnalysis: draft-angle colour ramp ON (pull = +Z; blue negative → red positive).");
      return true;
    }
    case "draftangleanalysisoff": {
      c.setDisplayMode("shaded");
      c.log("result", "DraftAngleAnalysisOff: draft-angle analysis off (shaded display).");
      return true;
    }
    case "thicknessanalysis": {
      const src = targetMeshOr(c, "ThicknessAnalysis");
      if (!src) return true;
      const stats = thicknessStats(src);
      if (!stats) {
        c.log("info", `ThicknessAnalysis: ${src.name} has no measurable faces.`);
        return true;
      }
      c.log(
        "result",
        `ThicknessAnalysis on ${src.name}: local thickness min ${fmt(stats.min)} / mean ${fmt(stats.mean)} / max ${fmt(stats.max)} (ray-cast to the opposite shell, ${stats.samples} samples).`,
      );
      return true;
    }
    case "thicknessanalysisoff": {
      c.log("result", "ThicknessAnalysisOff: thickness analysis cleared.");
      return true;
    }
    case "showdir": {
      const flip = o.bool(["Flip"], false);
      c.setOverlays(flip ? { dir: true, dirFlip: true } : { dir: true });
      c.log("result", `ShowDir: surface-direction arrows ON (${flip ? "flipped inward" : "outward"}).`);
      return true;
    }
    case "showdiroff": {
      c.setOverlays({ dir: false, dirFlip: false });
      c.log("result", "ShowDirOff: direction arrows OFF.");
      return true;
    }
    case "gcon": {
      const sel = c.selectedCurves();
      const tol = Math.max(1e-6, Math.abs(o.num(["Tolerance"], 0.01)));
      if (sel.length >= 2) {
        const a = curvePts(sel[0] as CurveData);
        const b = curvePts(sel[1] as CurveData);
        const endA = a[a.length - 1] as Pt;
        const startB = b[0] as Pt;
        const gap = dist(endA, startB);
        const tanA = normalizePt(subPt(endA, a[a.length - 2] as Pt), [1, 0, 0]);
        const tanB = normalizePt(subPt(b[1] as Pt, startB), [1, 0, 0]);
        const ang = (Math.acos(clamp(dotPt(tanA, tanB), -1, 1)) * 180) / Math.PI;
        const curvA = circumCurvature(a[a.length - 3] as Pt, a[a.length - 2] as Pt, endA);
        const curvB = circumCurvature(startB, b[1] as Pt, b[2] as Pt);
        const level = gap > tol ? "disconnected (not even G0)" : ang > 5 ? "G0 only (position)" : Math.abs(curvA - curvB) > tol * 10 ? "G1 (tangent)" : "G2 (curvature)";
        c.log("result", `GCon: ${sel[0]?.name ?? "A"} → ${sel[1]?.name ?? "B"}: gap ${fmt(gap)}, tangent angle ${fmt(ang)}°, curvatures ${fmt(curvA)} / ${fmt(curvB)} ⇒ ${level}.`);
        return true;
      }
      const mesh = targetMeshOr(c, "GCon");
      if (!mesh) return true;
      const tris = meshTriPts(mesh);
      const chains = chainSegments(boundarySegments(tris));
      const naked = chains.reduce((s, ch) => s + Math.max(0, ch.length - 1), 0);
      c.log("result", `GCon on ${mesh.name}: ${naked} naked boundary edge(s) in ${chains.length} loop(s) — ${naked === 0 ? "watertight (G0-closed)" : "open edges break continuity there"}.`);
      return true;
    }
    case "evaluatept": {
      const src = c.selectedCurve();
      const mesh = targetMeshOr(c, "EvaluatePt");
      const param = clamp(o.num(["Parameter", "T", "U"], 0.5), 0, 1);
      if (src && src.points.length > 0) {
        const pts = curvePts(src);
        const p = pointAtParam(pts, param, src.closed);
        const tan = tangentAtParam(pts, param, src.closed);
        const near = closestPointOnPolyline(p, pts, src.closed);
        void near;
        c.addCurve(makeCurve([p], "EvaluatePt", "Polyline"), label("EvaluatePt"));
        c.log("result", `EvaluatePt on ${src.name ?? "curve"} @param ${fmt(param)}: ${fmtP(p)} (tangent ${fmtP(tan)}).`);
        return true;
      }
      if (mesh) {
        const b = meshBounds(mesh);
        const target: Pt = [
          o.num(["X"], b ? b.center[0] : 0),
          o.num(["Y"], b ? b.center[1] : 0),
          o.num(["Z"], b ? b.center[2] : 0),
        ];
        const hit = closestPointOnMesh(mesh, o.has("Point") || o.has("X") ? target : c.cursor);
        c.addCurve(makeCurve([hit.point], "EvaluatePt", "Polyline"), label("EvaluatePt"));
        c.log("result", `EvaluatePt on ${mesh.name}: closest surface point ${fmtP(hit.point)} (distance ${fmt(hit.distance)}).`);
        return true;
      }
      c.log("info", "EvaluatePt: select a curve or a mesh first.");
      return true;
    }
    case "evaluateuvpt": {
      const mesh = targetMeshOr(c, "EvaluateUVPt");
      if (!mesh) return true;
      const b = meshBounds(mesh);
      if (!b) return true;
      const u = clamp(o.num(["U"], 0.5), 0, 1);
      const v = clamp(o.num(["V"], 0.5), 0, 1);
      const x = b.min[0] + u * (b.max[0] - b.min[0]);
      const y = b.min[1] + v * (b.max[1] - b.min[1]);
      const z = surfaceHeightAt(mesh, x, y) ?? b.center[2];
      const p: Pt = [x, y, z];
      c.addCurve(makeCurve([p], "EvaluateUVPt", "Polyline"), label("EvaluateUVPt"));
      c.log("result", `EvaluateUVPt on ${mesh.name}: U=${fmt(u)}, V=${fmt(v)} → ${fmtP(p)}.`);
      return true;
    }
    case "diameter": {
      const src = c.selectedCurve();
      if (src && src.points.length >= 3) {
        const fit = fitCircle(curvePts(src));
        if (fit) {
          c.log("result", `Diameter of ${src.name ?? "curve"} (fitted circle): centre ${fmtP(fit.center)}, radius ${fmt(fit.radius)}, diameter ${fmt(fit.radius * 2)}.`);
          return true;
        }
      }
      const mesh = targetMeshOr(c, "Diameter");
      if (mesh) {
        const b = meshBounds(mesh);
        if (b) {
          const d = Math.max(b.size[0], b.size[1]);
          c.log("result", `Diameter of ${mesh.name} (bounding): ${fmt(d)} in the larger XY axis (bbox ${fmt(b.size[0])} × ${fmt(b.size[1])} × ${fmt(b.size[2])}).`);
          return true;
        }
      }
      c.log("info", "Diameter: select a circular curve or a mesh first.");
      return true;
    }
    case "closestpt": {
      const src = c.selectedCurve();
      const mesh = src ? null : targetMeshOr(c, "ClosestPt");
      const probe = o.vecUnlessDefault(["Point", "Target"], [0, 0, 0], c.cursor);
      if (src && src.points.length > 0) {
        const hit = closestPointOnPolyline(probe, curvePts(src), src.closed);
        c.addCurve(makeCurve([probe, hit.point], "ClosestPt", "Line"), label("ClosestPt"));
        c.log("result", `ClosestPt: closest point on ${src.name ?? "curve"} to ${fmtP(probe)} is ${fmtP(hit.point)} (distance ${fmt(hit.distance)}, param ${fmt(hit.param)}).`);
        return true;
      }
      if (mesh) {
        const hit = closestPointOnMesh(mesh, probe);
        c.addCurve(makeCurve([probe, hit.point], "ClosestPt", "Line"), label("ClosestPt"));
        c.log("result", `ClosestPt: closest point on ${mesh.name} to ${fmtP(probe)} is ${fmtP(hit.point)} (distance ${fmt(hit.distance)}).`);
        return true;
      }
      c.log("info", "ClosestPt: select a curve or a mesh first (probe = Point=, else cursor).");
      return true;
    }
    case "intersectself": {
      const src = c.selectedCurve();
      if (src && src.points.length >= 3) {
        const pts = curvePts(src);
        const hits = curveSelfIntersections(pts, src.closed);
        if (hits.length > 0) {
          const markers = pointMarkersMesh(hits, Math.max(0.05, o.num(["Size"], 0.3)));
          if (markers) {
            markers.name = "IntersectSelf";
            c.addMesh(markers, label("IntersectSelf"));
          }
        }
        c.log("result", `IntersectSelf on ${src.name ?? "curve"}: ${hits.length} self-intersection(s)${hits.length ? ` at ${hits.map(fmtP).join("; ")}` : ""}.`);
        return true;
      }
      const mesh = targetMeshOr(c, "IntersectSelf");
      if (!mesh) return true;
      const hits = meshSelfIntersections(mesh);
      c.log("result", `IntersectSelf on ${mesh.name}: ${hits} intersecting triangle pair(s) (excluding shared edges).`);
      return true;
    }
    case "intersecttwosets": {
      const sel = c.selectedCurves();
      const tol = Math.max(1e-6, Math.abs(o.num(["Tolerance"], 0.05)) || 0.05);
      if (sel.length >= 2) {
        const hits = curveCurveIntersections(curvePts(sel[0] as CurveData), curvePts(sel[1] as CurveData), sel[0]?.closed ?? false, sel[1]?.closed ?? false, tol);
        if (hits.length > 0) {
          const markers = pointMarkersMesh(hits, Math.max(0.05, o.num(["Size"], 0.3)));
          if (markers) {
            markers.name = "IntersectTwoSets";
            c.addMesh(markers, label("IntersectTwoSets"));
          }
        }
        c.log("result", `IntersectTwoSets: ${hits.length} intersection(s) between ${sel[0]?.name ?? "A"} and ${sel[1]?.name ?? "B"} (tol ${fmt(tol)})${hits.length ? `: ${hits.map(fmtP).join("; ")}` : ""}.`);
        return true;
      }
      const src = c.selectedCurve();
      const mesh = targetMeshOr(c, "IntersectTwoSets");
      if (src && mesh && src.points.length >= 2) {
        const pts = curvePts(src);
        const hits: Pt[] = [];
        const tris = meshTriPts(mesh);
        for (let i = 0; i + 1 < pts.length; i += 1) {
          const a = pts[i] as Pt;
          const b = pts[i + 1] as Pt;
          for (const tri of tris) {
            const hit = segmentTriangleHit(a, b, tri);
            if (hit) hits.push(hit);
          }
        }
        if (hits.length > 0) {
          const markers = pointMarkersMesh(hits, Math.max(0.05, o.num(["Size"], 0.3)));
          if (markers) {
            markers.name = "IntersectTwoSets";
            c.addMesh(markers, label("IntersectTwoSets"));
          }
        }
        c.log("result", `IntersectTwoSets: ${hits.length} intersection(s) between ${src.name ?? "curve"} and ${mesh.name}.`);
        return true;
      }
      c.log("info", "IntersectTwoSets: select two curves, or one curve plus one mesh.");
      return true;
    }
    case "markfoci": {
      const src = c.selectedCurve();
      if (!src || src.points.length < 4) {
        c.log("info", "MarkFoci: select a conic-like curve (ellipse / parabola / hyperbola) first.");
        return true;
      }
      const pts = curvePts(src);
      const foci = conicFoci(pts);
      if (!foci) {
        c.log("error", "MarkFoci: could not fit foci to this curve.");
        return true;
      }
      c.addCurves(
        [
          makeCurve([foci[0]], "Focus 1", "Polyline"),
          makeCurve([foci[1]], "Focus 2", "Polyline"),
          makeCurve([foci[0], foci[1]], "Focal axis", "Line"),
        ],
        label("MarkFoci"),
      );
      c.log("result", `MarkFoci on ${src.name ?? "curve"}: foci at ${fmtP(foci[0])} and ${fmtP(foci[1])} (focal distance ${fmt(dist(foci[0], foci[1]) / 2)} from centre).`);
      return true;
    }
    case "linethroughpt": {
      const src = c.selectedCurve();
      const point = o.vecUnlessDefault(["Point", "Center"], [0, 0, 0], src ? pointAtParam(curvePts(src), 0.5, src.closed) : c.cursor);
      const dirOpt = o.vecUnlessDefault(["Direction", "Axis"], [1, 0, 0], src ? tangentAtParam(curvePts(src), 0.5, src.closed) : ([1, 0, 0] as Pt));
      const dirv = normalizePt(dirOpt, [1, 0, 0]);
      const length = Math.max(0.01, Math.abs(o.num(["Length"], 20)) || 20);
      const a = addPt(point, scalePt(dirv, -length / 2));
      const b = addPt(point, scalePt(dirv, length / 2));
      c.addCurve(makeCurve([a, b], "LineThroughPt", "Line"), label("LineThroughPt"));
      c.log("result", `LineThroughPt: line of length ${fmt(length)} through ${fmtP(point)} along ${fmtP(dirv)}.`);
      return true;
    }

    default:
      return false;
  }
}

/* ---------- misc local helpers used above ---------- */

function offsetCurveCopy(curve: CurveData, delta: Pt): CurveData {
  return cloneCurvePts(curve, curvePts(curve).map((p) => addPt(p, delta)));
}

function loftProfiles(profiles: CurveData[], count: number, closed: boolean, name: string): TriMeshData {
  const rings = profiles.map((p) => resamplePolyline(curvePts(p), count, closed || p.closed));
  return gridSurfaceMesh(rings, name, { wrapCols: closed || profiles.some((p) => p.closed) });
}

/** Top-surface height at (x, y) via the containing triangle, else null. */
function surfaceHeightAt(mesh: TriMeshData, x: number, y: number): number | null {
  let best: number | null = null;
  for (const [a, b, c] of meshTriPts(mesh)) {
    const d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if (Math.abs(d) < 1e-14) continue;
    const w0 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
    const w1 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
    const w2 = 1 - w0 - w1;
    if (w0 >= -1e-9 && w1 >= -1e-9 && w2 >= -1e-9) {
      const z = w0 * a[2] + w1 * b[2] + w2 * c[2];
      if (best === null || z > best) best = z;
    }
  }
  return best;
}

function circumCurvature(a: Pt, b: Pt, cc: Pt): number {
  const fit = fitCircle([a, b, cc]);
  return fit && fit.radius > 1e-9 ? 1 / fit.radius : 0;
}

/** Ellipse foci from PCA extents in the best-fit plane (conic approximation). */
function conicFoci(pts: Pt[]): [Pt, Pt] | null {
  const center = centroidPt(pts);
  const normal = newellNormal(pts);
  const { n: u, b: v } = frameFor(normal);
  const coords = pts.map((p) => {
    const rel = subPt(p, center);
    return [dotPt(rel, u), dotPt(rel, v)] as [number, number];
  });
  let sxx = 0;
  let syy = 0;
  let sxy = 0;
  for (const [x, y] of coords) {
    sxx += x * x;
    syy += y * y;
    sxy += x * y;
  }
  const nPts = Math.max(1, coords.length);
  sxx /= nPts;
  syy /= nPts;
  sxy /= nPts;
  const trace = sxx + syy;
  const det = sxx * syy - sxy * sxy;
  const disc = Math.max(0, trace * trace / 4 - det);
  const l1 = trace / 2 + Math.sqrt(disc);
  const l2 = Math.max(0, trace / 2 - Math.sqrt(disc));
  // Principal direction.
  let dir: [number, number] = [1, 0];
  if (Math.abs(sxy) > 1e-14) {
    dir = [l1 - syy, sxy];
    const len = Math.hypot(dir[0], dir[1]) || 1;
    dir = [dir[0] / len, dir[1] / len];
  } else if (syy > sxx) {
    dir = [0, 1];
  }
  const projU = coords.map(([x, y]) => x * dir[0] + y * dir[1]);
  const projV = coords.map(([x, y]) => -x * dir[1] + y * dir[0]);
  const aExt = (Math.max(...projU) - Math.min(...projU)) / 2;
  const bExt = (Math.max(...projV) - Math.min(...projV)) / 2;
  const cOff = Math.sqrt(Math.max(0, aExt * aExt - bExt * bExt));
  const axis3 = addPt(scalePt(u, dir[0]), scalePt(v, dir[1]));
  return [addPt(center, scalePt(axis3, cOff)), addPt(center, scalePt(axis3, -cOff))];
}

function curveSelfIntersections(pts: Pt[], closed: boolean): Pt[] {
  const hits: Pt[] = [];
  const segCount = closed ? pts.length : pts.length - 1;
  const segOf = (i: number): [Pt, Pt] => [pts[i] as Pt, pts[(i + 1) % pts.length] as Pt];
  for (let i = 0; i < segCount; i += 1) {
    const [a, b] = segOf(i);
    for (let j = i + 2; j < segCount; j += 1) {
      if (!closed && i === 0 && j === segCount - 1) continue;
      if (closed && ((i === 0 && j === segCount - 1) || (j === 0 && i === segCount - 1))) continue;
      const [cc, d] = segOf(j);
      const hit = segmentSegmentClosest(a, b, cc, d);
      if (hit && hit.distance < 1e-6) hits.push(hit.point);
    }
  }
  return hits;
}

function curveCurveIntersections(aPts: Pt[], bPts: Pt[], aClosed: boolean, bClosed: boolean, tol: number): Pt[] {
  const hits: Pt[] = [];
  const aSeg = aClosed ? aPts.length : aPts.length - 1;
  const bSeg = bClosed ? bPts.length : bPts.length - 1;
  for (let i = 0; i < aSeg; i += 1) {
    const a = aPts[i] as Pt;
    const b = aPts[(i + 1) % aPts.length] as Pt;
    for (let j = 0; j < bSeg; j += 1) {
      const cc = bPts[j] as Pt;
      const d = bPts[(j + 1) % bPts.length] as Pt;
      const hit = segmentSegmentClosest(a, b, cc, d);
      if (hit && hit.distance <= tol) hits.push(hit.point);
    }
  }
  return hits;
}

function segmentSegmentClosest(a: Pt, b: Pt, c: Pt, d: Pt): { point: Pt; distance: number } | null {
  // Fine sampling + refinement is overkill; use closest points between segments
  // via clamped parameters on the line-line closest pair.
  const u = subPt(b, a);
  const v = subPt(d, c);
  const w0 = subPt(a, c);
  const A = dotPt(u, u);
  const B = dotPt(u, v);
  const C = dotPt(v, v);
  const D = dotPt(u, w0);
  const E = dotPt(v, w0);
  const denom = A * C - B * B;
  let s = 0;
  let t = 0;
  if (denom > 1e-14) {
    s = clamp((B * E - C * D) / denom, 0, 1);
    t = clamp((A * E - B * D) / denom, 0, 1);
  } else {
    s = 0;
    t = clamp(E / (C || 1), 0, 1);
  }
  // Re-clamp s against fixed t, then t against fixed s (two Gauss-Seidel sweeps).
  for (let iter = 0; iter < 2; iter += 1) {
    s = A > 1e-14 ? clamp((B * t - D) / A, 0, 1) : 0;
    t = C > 1e-14 ? clamp((B * s + E) / C, 0, 1) : 0;
  }
  const pa = addPt(a, scalePt(u, s));
  const pb = addPt(c, scalePt(v, t));
  return { point: scalePt(addPt(pa, pb), 0.5), distance: dist(pa, pb) };
}

function segmentTriangleHit(a: Pt, b: Pt, tri: TriPts): Pt | null {
  const [t0, t1, t2] = tri;
  const dirv = subPt(b, a);
  const e1 = subPt(t1, t0);
  const e2 = subPt(t2, t0);
  const pvec = crossPt(dirv, e2);
  const det = dotPt(e1, pvec);
  if (Math.abs(det) < 1e-12) return null;
  const inv = 1 / det;
  const tvec = subPt(a, t0);
  const uu = dotPt(tvec, pvec) * inv;
  if (uu < -1e-9 || uu > 1 + 1e-9) return null;
  const qvec = crossPt(tvec, e1);
  const vv = dotPt(dirv, qvec) * inv;
  if (vv < -1e-9 || uu + vv > 1 + 1e-9) return null;
  const t = dotPt(e2, qvec) * inv;
  if (t < -1e-9 || t > 1 + 1e-9) return null;
  return addPt(a, scalePt(dirv, clamp(t, 0, 1)));
}

function meshSelfIntersections(mesh: TriMeshData): number {
  const tris = meshTriPts(mesh);
  const stride = tris.length > 1500 ? Math.ceil(tris.length / 1500) : 1;
  const sampled = tris.filter((_, i) => i % stride === 0);
  const sharesTwoPoints = (x: TriPts, y: TriPts): boolean => {
    let shared = 0;
    for (const p of x) for (const q of y) if (samePoint(p, q, 1e-4)) shared += 1;
    return shared >= 2;
  };
  let count = 0;
  for (let i = 0; i < sampled.length; i += 1) {
    const triA = sampled[i] as TriPts;
    for (let j = i + 1; j < sampled.length; j += 1) {
      const triB = sampled[j] as TriPts;
      if (sharesTwoPoints(triA, triB)) continue;
      // Barycentric AABB reject.
      const minA = [Math.min(triA[0][0], triA[1][0], triA[2][0]), Math.min(triA[0][1], triA[1][1], triA[2][1]), Math.min(triA[0][2], triA[1][2], triA[2][2])] as Pt;
      const maxA = [Math.max(triA[0][0], triA[1][0], triA[2][0]), Math.max(triA[0][1], triA[1][1], triA[2][1]), Math.max(triA[0][2], triA[1][2], triA[2][2])] as Pt;
      const minB = [Math.min(triB[0][0], triB[1][0], triB[2][0]), Math.min(triB[0][1], triB[1][1], triB[2][1]), Math.min(triB[0][2], triB[1][2], triB[2][2])] as Pt;
      const maxB = [Math.max(triB[0][0], triB[1][0], triB[2][0]), Math.max(triB[0][1], triB[1][1], triB[2][1]), Math.max(triB[0][2], triB[1][2], triB[2][2])] as Pt;
      if (minA[0] > maxB[0] || minB[0] > maxA[0] || minA[1] > maxB[1] || minB[1] > maxA[1] || minA[2] > maxB[2] || minB[2] > maxA[2]) continue;
      let hit = false;
      for (let e = 0; e < 3 && !hit; e += 1) {
        if (segmentTriangleHit(triA[e] as Pt, triA[(e + 1) % 3] as Pt, triB)) hit = true;
      }
      for (let e = 0; e < 3 && !hit; e += 1) {
        if (segmentTriangleHit(triB[e] as Pt, triB[(e + 1) % 3] as Pt, triA)) hit = true;
      }
      if (hit) count += 1;
    }
  }
  return count;
}

function thicknessStats(mesh: TriMeshData): { min: number; mean: number; max: number; samples: number } | null {
  const tris = meshTriPts(mesh);
  if (tris.length === 0) return null;
  const stride = Math.max(1, Math.ceil(tris.length / 200));
  const values: number[] = [];
  for (let i = 0; i < tris.length; i += stride) {
    const [a, b, c] = tris[i] as TriPts;
    const normal = normalizePt(crossPt(subPt(b, a), subPt(c, a)), [0, 0, 1]);
    const centroid = scalePt(addPt(addPt(a, b), c), 1 / 3);
    const inward = scalePt(normal, -1);
    let best = Infinity;
    for (const tri of tris) {
      if (tri === tris[i]) continue;
      const hit = segmentTriangleHit(centroid, addPt(centroid, scalePt(inward, 1e9)), tri);
      if (hit) {
        const d = dist(centroid, hit);
        if (d > 1e-6 && d < best) best = d;
      }
    }
    if (Number.isFinite(best)) values.push(best);
  }
  if (values.length === 0) return null;
  values.sort((x, y) => x - y);
  const mean = values.reduce((s, v) => s + v, 0) / values.length;
  return { min: values[0] as number, mean, max: values[values.length - 1] as number, samples: values.length };
}
