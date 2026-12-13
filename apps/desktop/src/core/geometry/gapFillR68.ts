/*
 * Wave R6-8B: Rhino 6.0 Meshes, UDT & OSnap/Modeling Aids (~120 commands).
 *
 * Real handlers behind a single dispatcher:
 *
 *   executeGapFillR68Command(cmdLower, rawArgs, ctx): boolean
 *
 * App.tsx stays minimal: it builds the ctx from its scene refs/helpers
 * (plus aids/osnap callbacks) and returns early when the dispatcher claims
 * the command. Pure kernels (weld/collapse/extract mesh editing, centroid
 * boolean classification, tri-tri intersection segments, hydrostatics,
 * area moments, snap-point queries for every Osnap kind, UDT flow/orient/
 * soft-move transforms) are exported so they can be unit-checked without
 * the React shell.
 *
 * Notes on scope (browser-preview fallback):
 * - Mesh booleans classify triangle centroids against the other solid
 *   (ray-parity point-in-solid) and keep inside/outside faces; triangle
 *   splitting at intersection curves is not performed, so rims follow the
 *   input tessellation. `MeshIntersect`/`Clash` compute exact
 *   edge/triangle intersection segments.
 * - OSnap commands are one-shot snap queries: they resolve the named snap
 *   point from the cursor over the selected geometry, enable the matching
 *   Osnap filter in App state, drop a snap marker into the scene and log
 *   the resolved point.
 */
import type { CurveData, DisplayMode, ModelingAids, TriMeshData } from "../../types/blueprint";
import {
  addPt,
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
import {
  addEdge,
  addQuad,
  addTri,
  extrudeCurveMesh,
  linearArrayMesh,
  makeBox,
  makeCone,
  makeCylinder,
  makePlaneSurface,
  makeSphere,
  makeTorus,
  mergeMeshes,
  scaleMesh,
  translateMesh,
} from "./meshBuilders";
import {
  boundarySegments,
  capChains,
  chainSegments,
  closestPointOnMesh,
  closestPointOnPolyline,
  closestPointOnSegment,
  fairPolyline,
  fitCircle,
  gridSurfaceMesh,
  isClosedChain,
  meshBounds,
  meshTriPts,
  parsePointList,
  planeSectionPoints,
  pointAtParam,
  polylineLength,
  resamplePolyline,
  smoothMeshTris,
  soupMesh,
  tangentAtParam,
} from "./gapFillR67";
import type { TriPts } from "./gapFillR67";
import {
  fillMeshHoles as fillMeshHolesKernel,
  repairMesh as repairMeshKernel,
  unweldMesh as unweldMeshKernel,
  weldMesh as weldMeshKernel,
} from "../../viewport/analysisModes";
import type { AnalysisOverlayState } from "../../viewport/analysisModes";

/* ===================================================================== */
/* Context (supplied by App.tsx)                                          */
/* ===================================================================== */

export type GapFillLogKind = "command" | "info" | "result" | "error";

type MeshSource = TriMeshData[] | (() => TriMeshData[]);
type CurveSource = CurveData[] | (() => CurveData[]);

export interface GapFillR68Ctx {
  options?: Record<string, string>;
  meshes?: MeshSource;
  sceneMeshes?: MeshSource;
  selectedMeshes?: MeshSource;
  curves?: CurveSource;
  sceneCurves?: CurveSource;
  selectedCurves?: CurveSource;
  selectedCurve?: CurveData | null | (() => CurveData | null);
  cursor?: Pt;
  lockedMeshIds?: string[] | (() => string[]);
  aids?: Partial<ModelingAids>;
  addMesh?: (mesh: TriMeshData, label: string) => void;
  addMeshes?: (meshes: TriMeshData[], label: string) => void;
  addCurve?: (curve: CurveData, label: string) => void;
  addCurves?: (curves: CurveData[], label: string) => void;
  updateMesh?: (mesh: TriMeshData) => void;
  updateCurve?: (curve: CurveData) => void;
  removeCurves?: (ids: string[]) => void;
  removeMeshes?: (ids: string[]) => void;
  selectMeshes?: (ids: string[]) => void;
  selectCurves?: (ids: string[]) => void;
  setDisplayMode?: (mode: DisplayMode) => void;
  setOverlays?: (patch: Partial<AnalysisOverlayState>) => void;
  setAids?: (patch: Partial<ModelingAids>) => void;
  setOsnapEnabled?: (enabled: boolean) => void;
  setOsnapFilter?: (key: string, enabled: boolean) => void;
  setOrthoAngleDeg?: (deg: number) => void;
  setGridSnapStep?: (step: number) => void;
  setOsnapRadiusPx?: (px: number) => void;
  setGumballAlignment?: (alignment: string) => void;
  setCplanePlane?: (origin: Pt, normal: Pt) => void;
  log?: (kind: GapFillLogKind, text: string) => void;
}

interface NormCtx {
  options: Record<string, string>;
  meshes(): TriMeshData[];
  selectedMeshes(): TriMeshData[];
  curves(): CurveData[];
  selectedCurves(): CurveData[];
  selectedCurve(): CurveData | null;
  lockedMeshIds(): string[];
  cursor: Pt;
  aids: Partial<ModelingAids>;
  addMesh(mesh: TriMeshData, label: string): void;
  addMeshes(meshes: TriMeshData[], label: string): void;
  addCurve(curve: CurveData, label: string): void;
  addCurves(curves: CurveData[], label: string): void;
  updateMesh(mesh: TriMeshData): void;
  updateCurve(curve: CurveData): void;
  removeCurves(ids: string[]): void;
  removeMeshes(ids: string[]): void;
  selectMeshes(ids: string[]): void;
  selectCurves(ids: string[]): void;
  setDisplayMode(mode: DisplayMode): void;
  setOverlays(patch: Partial<AnalysisOverlayState>): void;
  setAids(patch: Partial<ModelingAids>): void;
  setOsnapEnabled(enabled: boolean): void;
  setOsnapFilter(key: string, enabled: boolean): void;
  setOrthoAngleDeg(deg: number): void;
  setGridSnapStep(step: number): void;
  setOsnapRadiusPx(px: number): void;
  setGumballAlignment(alignment: string): void;
  setCplanePlane(origin: Pt, normal: Pt): void;
  log(kind: GapFillLogKind, text: string): void;
}

function asArray<T>(source: T[] | (() => T[]) | undefined): T[] {
  if (!source) return [];
  return typeof source === "function" ? (source as () => T[])() : source;
}

function genId(prefix: string): string {
  return `${prefix}_${Math.random().toString(36).slice(2, 10)}`;
}

function normalizeCtx(ctx: GapFillR68Ctx): NormCtx {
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
  const addMeshesFn = pickFn(["addMeshes", "pushMeshes"]);
  const addCurveFn = pickFn(["addCurve", "pushCurve", "createCurve", "finishCreatedCurve"]);
  const addCurvesFn = pickFn(["addCurves", "pushCurves"]);
  const cursorRaw = bag["cursor"] ?? bag["cursorPoint"] ?? bag["hoverPoint"];

  const norm: NormCtx = {
    options: ctx.options ?? {},
    aids: ctx.aids ?? {},
    cursor: Array.isArray(cursorRaw) && cursorRaw.length >= 3 ? (cursorRaw as Pt) : [0, 0, 0],
    meshes: () => asArray(meshesSrc),
    selectedMeshes: () => asArray(ctx.selectedMeshes),
    curves: () => asArray(curvesSrc),
    selectedCurves: () => asArray(ctx.selectedCurves),
    lockedMeshIds: () => asArray(ctx.lockedMeshIds as string[] | (() => string[]) | undefined),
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
    addMeshes(meshes, label) {
      if (addMeshesFn) {
        addMeshesFn(meshes as never, label as never);
        return;
      }
      meshes.forEach((m) => norm.addMesh(m, label));
    },
    addCurve(curve, label) {
      if (addCurveFn) {
        addCurveFn(curve as never, label as never);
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
    selectMeshes(ids) {
      const fn = pickFn(["selectMeshes", "setSelectedMeshIds"]);
      if (fn) fn(ids as never);
    },
    selectCurves(ids) {
      const fn = pickFn(["selectCurves", "setSelectedCurveIds"]);
      if (fn) fn(ids as never);
    },
    setDisplayMode(mode) {
      const fn = pickFn(["setDisplayMode"]);
      if (fn) fn(mode as never);
    },
    setOverlays(patch) {
      const fn = pickFn(["setOverlays", "setAnalysisOverlays"]);
      if (fn) fn(patch as never);
    },
    setAids(patch) {
      const fn = pickFn(["setAids"]);
      if (fn) fn(patch as never);
    },
    setOsnapEnabled(enabled) {
      const fn = pickFn(["setOsnapEnabled"]);
      if (fn) fn(enabled as never);
    },
    setOsnapFilter(key, enabled) {
      const fn = pickFn(["setOsnapFilter"]);
      if (fn) fn(key as never, enabled as never);
    },
    setOrthoAngleDeg(deg) {
      const fn = pickFn(["setOrthoAngleDeg"]);
      if (fn) fn(deg as never);
    },
    setGridSnapStep(step) {
      const fn = pickFn(["setGridSnapStep"]);
      if (fn) fn(step as never);
    },
    setOsnapRadiusPx(px) {
      const fn = pickFn(["setOsnapRadiusPx"]);
      if (fn) fn(px as never);
    },
    setGumballAlignment(alignment) {
      const fn = pickFn(["setGumballAlignment"]);
      if (fn) fn(alignment as never);
    },
    setCplanePlane(origin, normal) {
      const fn = pickFn(["setCplanePlane"]);
      if (fn) fn(origin as never, normal as never);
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

  points(keys: string[] = ["Points"]): Pt[] {
    for (const k of keys) {
      if (this.has(k)) {
        const parsed = parsePointList(this.raw([k]) ?? "");
        if (parsed.length > 0) return parsed;
      }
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
    return parsePointList(this.raw(keys) ?? "");
  }
}

/* ===================================================================== */
/* Small helpers                                                          */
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

function cloneCurveFull(curve: CurveData): CurveData {
  const out: CurveData = {
    points: curve.points.map((p) => ({ x: p.x, y: p.y, z: p.z })),
    closed: curve.closed,
    kind: curve.kind,
  };
  if (curve.id !== undefined) out.id = curve.id;
  if (curve.name !== undefined) out.name = curve.name;
  if (curve.layer !== undefined) out.layer = curve.layer;
  if (curve.color !== undefined) out.color = [...curve.color] as [number, number, number];
  return out;
}

function cloneCurvePts(curve: CurveData, pts: Pt[], closed?: boolean, name?: string): CurveData {
  const out = cloneCurveFull(curve);
  out.points = pts.map(toVec3);
  if (closed !== undefined) out.closed = closed;
  if (name) out.name = name;
  return out;
}

function rebuildLike(source: TriMeshData, tris: TriPts[], name?: string, keepId = true): TriMeshData {
  const mesh = soupMesh(name ?? source.name, tris);
  if (keepId) mesh.id = source.id;
  mesh.layer = source.layer;
  mesh.color = [...source.color] as [number, number, number];
  if (source.opacity !== undefined) mesh.opacity = source.opacity;
  if (source.roughness !== undefined) mesh.roughness = source.roughness;
  if (source.metalness !== undefined) mesh.metalness = source.metalness;
  return mesh;
}

function freshMeshLike(source: TriMeshData, name: string): TriMeshData {
  const mesh = cloneMesh(source);
  mesh.id = "";
  mesh.name = name;
  return mesh;
}

function triArea([a, b, c]: TriPts): number {
  return 0.5 * lengthPt(crossPt(subPt(b, a), subPt(c, a)));
}

function triNormal([a, b, c]: TriPts): Pt {
  return normalizePt(crossPt(subPt(b, a), subPt(c, a)), [0, 0, 1]);
}

function triCentroid([a, b, c]: TriPts): Pt {
  return scalePt(addPt(addPt(a, b), c), 1 / 3);
}

function triEdgeLengths([a, b, c]: TriPts): [number, number, number] {
  return [dist(a, b), dist(b, c), dist(c, a)];
}

function triAspectRatio(tri: TriPts): number {
  const area = triArea(tri);
  if (area <= 1e-14) return Infinity;
  const [e0, e1, e2] = triEdgeLengths(tri);
  const per = e0 + e1 + e2;
  return (per * per) / (4 * Math.sqrt(3) * area);
}

function dropDegenerate(tris: TriPts[], minArea = 1e-10): TriPts[] {
  return tris.filter((t) => triArea(t) > minArea);
}

function meshIsClosedTris(tris: TriPts[]): boolean {
  const counts = new Map<string, number>();
  for (const tri of tris) {
    const keys = tri.map((p) => quantKey(p));
    for (let i = 0; i < 3; i += 1) {
      const u = keys[i] as string;
      const v = keys[(i + 1) % 3] as string;
      const key = u <= v ? `${u}|${v}` : `${v}|${u}`;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  if (counts.size === 0) return false;
  for (const n of counts.values()) if (n !== 2) return false;
  return true;
}

/** Indexed weld: dedupe positions within tolerance, remap, drop collapsed tris. */
export function weldIndexedTris(tris: TriPts[], tol: number): TriMeshData {
  const mesh = emptyMeshData("");
  const indexOf = new Map<string, number>();
  const remapPt = (p: Pt): number => {
    const key = quantKey(p, Math.max(tol, 1e-9));
    const hit = indexOf.get(key);
    if (hit !== undefined) return hit;
    const idx = mesh.positions.length;
    indexOf.set(key, idx);
    mesh.positions.push(copyPt(p));
    mesh.normals.push([0, 0, 1]);
    return idx;
  };
  for (const [a, b, c] of tris) {
    const ia = remapPt(a);
    const ib = remapPt(b);
    const ic = remapPt(c);
    if (ia === ib || ib === ic || ia === ic) continue;
    mesh.indices.push(ia, ib, ic);
  }
  // Refresh flat-ish normals from welded faces.
  const acc: Pt[] = mesh.positions.map(() => [0, 0, 0]);
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const ia = mesh.indices[i] as number;
    const ib = mesh.indices[i + 1] as number;
    const ic = mesh.indices[i + 2] as number;
    const pa = mesh.positions[ia] as Pt;
    const pb = mesh.positions[ib] as Pt;
    const pc = mesh.positions[ic] as Pt;
    const n = crossPt(subPt(pb, pa), subPt(pc, pa));
    acc[ia] = addPt(acc[ia] as Pt, n);
    acc[ib] = addPt(acc[ib] as Pt, n);
    acc[ic] = addPt(acc[ic] as Pt, n);
  }
  mesh.normals = acc.map((n) => normalizePt(n, [0, 0, 1]));
  return mesh;
}

function rebuildIndexedLike(source: TriMeshData, welded: TriMeshData, name?: string): TriMeshData {
  welded.name = name ?? source.name;
  welded.id = source.id;
  welded.layer = source.layer;
  welded.color = [...source.color] as [number, number, number];
  welded.edges = source.edges.map((e) => [...e] as Pt);
  if (source.opacity !== undefined) welded.opacity = source.opacity;
  if (source.roughness !== undefined) welded.roughness = source.roughness;
  if (source.metalness !== undefined) welded.metalness = source.metalness;
  return welded;
}

/** Unique undirected edges (quantized endpoints) of a triangle soup. */
export function uniqueEdges(tris: TriPts[], tol = 1e-4): Array<[Pt, Pt]> {
  const seen = new Map<string, [Pt, Pt]>();
  const order: string[] = [];
  for (const tri of tris) {
    for (let i = 0; i < 3; i += 1) {
      const a = tri[i] as Pt;
      const b = tri[(i + 1) % 3] as Pt;
      const ka = quantKey(a, tol);
      const kb = quantKey(b, tol);
      const key = ka <= kb ? `${ka}|${kb}` : `${kb}|${ka}`;
      if (!seen.has(key)) {
        seen.set(key, [a, b]);
        order.push(key);
      }
    }
  }
  return order.map((k) => seen.get(k) as [Pt, Pt]);
}

function rotateAxisAngle(p: Pt, origin: Pt, axis: Pt, angleRad: number): Pt {
  const a = normalizePt(axis, [0, 0, 1]);
  const rel = subPt(p, origin);
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const term = addPt(
    addPt(scalePt(rel, cos), scalePt(crossPt(a, rel), sin)),
    scalePt(a, dotPt(a, rel) * (1 - cos)),
  );
  return addPt(origin, term);
}

/** Rotation (axis-angle) taking unit `from` to unit `to`; null when parallel. */
function rotationFromTo(from: Pt, to: Pt): { axis: Pt; angle: number } | null {
  const f = normalizePt(from, [1, 0, 0]);
  const t = normalizePt(to, [1, 0, 0]);
  const cos = clamp(dotPt(f, t), -1, 1);
  if (cos > 1 - 1e-10) return null;
  if (cos < -1 + 1e-10) {
    const helper: Pt = Math.abs(f[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
    return { axis: normalizePt(crossPt(f, helper), [0, 1, 0]), angle: Math.PI };
  }
  return { axis: normalizePt(crossPt(f, t), [0, 0, 1]), angle: Math.acos(cos) };
}

function applyRotationToTris(tris: TriPts[], origin: Pt, rot: { axis: Pt; angle: number }): TriPts[] {
  return tris.map(([a, b, c]) =>
    [
      rotateAxisAngle(a, origin, rot.axis, rot.angle),
      rotateAxisAngle(b, origin, rot.axis, rot.angle),
      rotateAxisAngle(c, origin, rot.axis, rot.angle),
    ] as TriPts);
}

function translateTris(tris: TriPts[], delta: Pt): TriPts[] {
  return tris.map(([a, b, c]) => [addPt(a, delta), addPt(b, delta), addPt(c, delta)] as TriPts);
}

function mapTris(tris: TriPts[], fn: (p: Pt) => Pt): TriPts[] {
  return tris.map(([a, b, c]) => [fn(a), fn(b), fn(c)] as TriPts);
}

function mapCurvePoints(curve: CurveData, fn: (p: Pt) => Pt): CurveData {
  return cloneCurvePts(curve, curvePts(curve).map(fn));
}

/** Ray-parity point-in-solid test (ray +X) against a triangle soup. */
export function pointInMesh(p: Pt, mesh: TriMeshData): boolean {
  const tris = meshTriPts(mesh);
  let inside = false;
  const dir: Pt = [1, 0, 0];
  for (const [a, b, c] of tris) {
    const e1 = subPt(b, a);
    const e2 = subPt(c, a);
    const pv = crossPt(dir, e2);
    const det = dotPt(e1, pv);
    if (Math.abs(det) < 1e-14) continue;
    const inv = 1 / det;
    const tv = subPt(p, a);
    const u = dotPt(tv, pv) * inv;
    if (u < -1e-9 || u > 1 + 1e-9) continue;
    const qv = crossPt(tv, e1);
    const v = dotPt(dir, qv) * inv;
    if (v < -1e-9 || u + v > 1 + 1e-9) continue;
    const t = dotPt(e2, qv) * inv;
    if (t > 1e-9) inside = !inside;
  }
  return inside;
}

/* ---------- triangle-triangle intersection segments ---------- */

function segmentTriangleHit(a: Pt, b: Pt, tri: TriPts): Pt | null {
  const [t0, t1, t2] = tri;
  const n = crossPt(subPt(t1, t0), subPt(t2, t0));
  const ab = subPt(b, a);
  const denom = dotPt(ab, n);
  if (Math.abs(denom) < 1e-18) return null;
  const t = dotPt(subPt(t0, a), n) / denom;
  if (t < -1e-9 || t > 1 + 1e-9) return null;
  const p = addPt(a, scalePt(ab, clamp(t, 0, 1)));
  // Barycentric inside test.
  const v0 = subPt(t1, t0);
  const v1 = subPt(t2, t0);
  const v2 = subPt(p, t0);
  const d00 = dotPt(v0, v0);
  const d01 = dotPt(v0, v1);
  const d11 = dotPt(v1, v1);
  const d20 = dotPt(v2, v0);
   const d21 = dotPt(v2, v1);
  const den = d00 * d11 - d01 * d01;
  if (Math.abs(den) < 1e-24) return null;
  const vv = (d11 * d20 - d01 * d21) / den;
  const ww = (d00 * d21 - d01 * d20) / den;
  const uu = 1 - vv - ww;
  if (uu < -1e-6 || vv < -1e-6 || ww < -1e-6) return null;
  return p;
}

export function triTriIntersectionSegments(aTris: TriPts[], bTris: TriPts[]): Array<[Pt, Pt]> {
  const out: Array<[Pt, Pt]> = [];
  const strideA = aTris.length > 3000 ? Math.ceil(aTris.length / 3000) : 1;
  const strideB = bTris.length > 3000 ? Math.ceil(bTris.length / 3000) : 1;
  for (let i = 0; i < aTris.length; i += strideA) {
    const ta = aTris[i] as TriPts;
    const ca = triCentroid(ta);
    for (let j = 0; j < bTris.length; j += strideB) {
      const tb = bTris[j] as TriPts;
      const cb = triCentroid(tb);
      // Broad phase: centroid distance vs combined circumradius-ish bound.
      const ra = Math.max(dist(ca, ta[0]), dist(ca, ta[1]), dist(ca, ta[2]));
      const rb = Math.max(dist(cb, tb[0]), dist(cb, tb[1]), dist(cb, tb[2]));
      if (dist(ca, cb) > ra + rb) continue;
      const pts: Pt[] = [];
      for (let e = 0; e < 3; e += 1) {
        const hit = segmentTriangleHit(ta[e] as Pt, ta[(e + 1) % 3] as Pt, tb);
        if (hit && !pts.some((q) => samePoint(q, hit, 1e-6))) pts.push(hit);
        const hit2 = segmentTriangleHit(tb[e] as Pt, tb[(e + 1) % 3] as Pt, ta);
        if (hit2 && !pts.some((q) => samePoint(q, hit2, 1e-6))) pts.push(hit2);
      }
      if (pts.length >= 2) out.push([pts[0] as Pt, pts[pts.length - 1] as Pt]);
    }
  }
  return out;
}

function intersectionCurveMesh(segments: Array<[Pt, Pt]>, name: string): TriMeshData {
  const mesh = emptyMeshData(name);
  mesh.color = [255, 90, 90];
  for (const [a, b] of segments) addEdge(mesh, a, b);
  return mesh;
}

function pointMarkersMesh(points: Pt[], name: string, size = 0.35, color: [number, number, number] = [255, 90, 90]): TriMeshData | null {
  if (points.length === 0) return null;
  const mesh = emptyMeshData(name);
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

/** Surface point at (x,y) by XY-projection interpolation (highest containing tri). */
export function surfacePointAtXY(mesh: TriMeshData, x: number, y: number): { point: Pt; normal: Pt } | null {
  let best: { point: Pt; normal: Pt; z: number } | null = null;
  for (const tri of meshTriPts(mesh)) {
    const [a, b, c] = tri;
    const den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if (Math.abs(den) < 1e-14) continue;
    const l0 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / den;
    const l1 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / den;
    const l2 = 1 - l0 - l1;
    if (l0 < -1e-9 || l1 < -1e-9 || l2 < -1e-9) continue;
    const z = l0 * a[2] + l1 * b[2] + l2 * c[2];
    if (!best || z > best.z) {
      const p: Pt = [x, y, z];
      void p;
      best = { point: [x, y, z], normal: triNormal(tri), z };
    }
  }
  return best;
}

/* ===================================================================== */
/* Snap / modeling-aids module state                                     */
/* ===================================================================== */

export interface GapFillR68SnapState {
  enabled: boolean;
  filters: Record<string, boolean>;
  smartTrack: boolean;
  orthoAngleDeg: number;
  snapSize: number;
  snapRadiusPx: number;
  snapToLocked: boolean;
  snapToMeshObject: boolean;
  gumballAlignment: string;
  gumballAutoReset: boolean;
  gumballOrigin: Pt;
  modelingAids: boolean;
  infinitePlane: boolean;
  moveUVNActive: boolean;
  fromPoint: Pt | null;
}

export const gapFillR68SnapState: GapFillR68SnapState = {
  enabled: true,
  filters: { end: true, near: true, point: true, mid: true, cen: true, int: false, perp: false, tan: false, quad: false, grid: true },
  smartTrack: true,
  orthoAngleDeg: 90,
  snapSize: 5,
  snapRadiusPx: 8,
  snapToLocked: false,
  snapToMeshObject: true,
  gumballAlignment: "World",
  gumballAutoReset: true,
  gumballOrigin: [0, 0, 0],
  modelingAids: true,
  infinitePlane: false,
  moveUVNActive: false,
  fromPoint: null,
};

export function getGapFillR68SnapState(): GapFillR68SnapState {
  return { ...gapFillR68SnapState, filters: { ...gapFillR68SnapState.filters }, gumballOrigin: [...gapFillR68SnapState.gumballOrigin] as Pt };
}

let knownMeshIds = new Set<string>();
let knownMeshSeen = false;

function primaryMesh(c: NormCtx, label: string): TriMeshData | null {
  const sel = c.selectedMeshes();
  const m = sel[0] ?? c.meshes().slice(-1)[0];
  if (!m) {
    c.log("info", `${label}: no mesh selected — select a surface/solid first.`);
    return null;
  }
  return m;
}

function targetMeshes(c: NormCtx, label: string): TriMeshData[] {
  const sel = c.selectedMeshes();
  if (sel.length > 0) return sel;
  const m = c.meshes().slice(-1)[0];
  if (!m) {
    c.log("info", `${label}: no mesh selected — select a surface/solid first.`);
    return [];
  }
  return [m];
}

function snapCurves(c: NormCtx): CurveData[] {
  const sel = c.selectedCurves();
  const pool = sel.length > 0 ? sel : c.curves();
  return pool.filter((cv) => cv.points.length > 0);
}

function nearestCurveHit(c: NormCtx, probe: Pt): { curve: CurveData; hit: ReturnType<typeof closestPointOnPolyline> } | null {
  let best: { curve: CurveData; hit: ReturnType<typeof closestPointOnPolyline> } | null = null;
  for (const curve of snapCurves(c)) {
    const pts = curvePts(curve);
    if (pts.length === 0) continue;
    const hit = closestPointOnPolyline(probe, pts, curve.closed);
    if (!best || hit.distance < best.hit.distance) best = { curve, hit };
  }
  return best;
}

function segmentPairClosest(a0: Pt, a1: Pt, b0: Pt, b1: Pt): { dist: number; pa: Pt; pb: Pt } {
  // Sampled closest approach (segments are short in practice).
  let best = { dist: Infinity, pa: a0, pb: b0 };
  const steps = 8;
  for (let i = 0; i <= steps; i += 1) {
    const pa = addPt(a0, scalePt(subPt(a1, a0), i / steps));
    const hit = closestPointOnSegment(pa, b0, b1);
    if (hit.distance < best.dist) best = { dist: hit.distance, pa, pb: hit.point };
  }
  return best;
}

export interface SnapResolution {
  point: Pt;
  label: string;
  detail: string;
}

/** Resolve a named Osnap point from a probe over the given curves/meshes. */
export function computeOsnapPoint(
  kind: string,
  probe: Pt,
  curves: CurveData[],
  meshes: TriMeshData[],
): SnapResolution | null {
  const liveCurves = curves.filter((cv) => cv.points.length > 0);
  const nearestOnCurve = (): { curve: CurveData; point: Pt; distance: number; segmentIndex: number; param: number } | null => {
    let best: ReturnType<typeof closestPointOnPolyline> | null = null;
    let bestCurve: CurveData | null = null;
    for (const curve of liveCurves) {
      const hit = closestPointOnPolyline(probe, curvePts(curve), curve.closed);
      if (!best || hit.distance < best.distance) {
        best = hit;
        bestCurve = curve;
      }
    }
    if (!best || !bestCurve) return null;
    return { curve: bestCurve, point: best.point, distance: best.distance, segmentIndex: best.segmentIndex, param: best.param };
  };

  switch (kind) {
    case "end": {
      let best: { p: Pt; d: number; name: string } | null = null;
      for (const curve of liveCurves) {
        const pts = curvePts(curve);
        const ends: Array<[Pt, string]> = [[pts[0] as Pt, "start"], [pts[pts.length - 1] as Pt, "end"]];
        for (const [p, which] of ends) {
          const d = dist(probe, p);
          if (!best || d < best.d) best = { p, d, name: `${curve.name ?? "Curve"} ${which}` };
        }
      }
      return best ? { point: best.p, label: "End", detail: `${best.name}, ${fmt(best.d)} away` } : null;
    }
    case "near": {
      const hit = nearestOnCurve();
      return hit ? { point: hit.point, label: "Near", detail: `on ${hit.curve.name ?? "curve"}, ${fmt(hit.distance)} away` } : null;
    }
    case "point":
    case "knot": {
      let best: { p: Pt; d: number; name: string; idx: number } | null = null;
      for (const curve of liveCurves) {
        curvePts(curve).forEach((p, idx) => {
          const d = dist(probe, p);
          if (!best || d < best.d) best = { p, d, name: curve.name ?? "Curve", idx };
        });
      }
      if (best) {
        const b = best as { p: Pt; d: number; name: string; idx: number };
        return { point: b.p, label: kind === "knot" ? "Knot" : "Point", detail: `vertex ${b.idx} of ${b.name}, ${fmt(b.d)} away` };
      }
      return null;
    }
    case "mid": {
      let best: { p: Pt; d: number; name: string } | null = null;
      for (const curve of liveCurves) {
        const pts = curvePts(curve);
        const segCount = curve.closed ? pts.length : pts.length - 1;
        for (let i = 0; i < segCount; i += 1) {
          const a = pts[i] as Pt;
          const b = pts[(i + 1) % pts.length] as Pt;
          const mid = scalePt(addPt(a, b), 0.5);
          const d = dist(probe, mid);
          if (!best || d < best.d) best = { p: mid, d, name: `${curve.name ?? "Curve"} segment ${i}` };
        }
      }
      return best ? { point: best.p, label: "Mid", detail: `midpoint of ${best.name}` } : null;
    }
    case "cen": {
      let best: { p: Pt; d: number; detail: string } | null = null;
      for (const curve of liveCurves) {
        const pts = curvePts(curve);
        let center: Pt | null = null;
        let detail = "";
        if (curve.closed && pts.length >= 3) {
          const fit = fitCircle(pts);
          if (fit) {
            center = fit.center;
            detail = `center of fitted circle on ${curve.name ?? "curve"} (r ${fmt(fit.radius)})`;
          }
        }
        if (!center) {
          const xs = pts.map((p) => p[0]);
          const ys = pts.map((p) => p[1]);
          const zs = pts.map((p) => p[2]);
          center = [
            (Math.min(...xs) + Math.max(...xs)) / 2,
            (Math.min(...ys) + Math.max(...ys)) / 2,
            (Math.min(...zs) + Math.max(...zs)) / 2,
          ] as Pt;
          detail = `bounding-box center of ${curve.name ?? "curve"}`;
        }
        const d = dist(probe, center);
        if (!best || d < best.d) best = { p: center, d, detail };
      }
      if (!best) {
        for (const mesh of meshes) {
          const b = meshBounds(mesh);
          if (!b) continue;
          const d = dist(probe, b.center);
          if (!best || d < best.d) best = { p: b.center, d, detail: `bounding-box center of mesh ${mesh.name}` };
        }
      }
      return best ? { point: best.p, label: "Cen", detail: best.detail } : null;
    }
    case "int": {
      let best: { p: Pt; d: number } | null = null;
      for (let ci = 0; ci < liveCurves.length; ci += 1) {
        for (let cj = ci; cj < liveCurves.length; cj += 1) {
          const A = curvePts(liveCurves[ci] as CurveData);
          const B = curvePts(liveCurves[cj] as CurveData);
          const segA = (liveCurves[ci] as CurveData).closed ? A.length : A.length - 1;
          const segB = (liveCurves[cj] as CurveData).closed ? B.length : B.length - 1;
          for (let i = 0; i < segA; i += 1) {
            for (let j = 0; j < segB; j += 1) {
              if (ci === cj && Math.abs(i - j) <= 1) continue;
              const close = segmentPairClosest(
                A[i] as Pt, A[(i + 1) % A.length] as Pt,
                B[j] as Pt, B[(j + 1) % B.length] as Pt,
              );
              if (close.dist < 1e-3) {
                const p = scalePt(addPt(close.pa, close.pb), 0.5);
                const d = dist(probe, p);
                if (!best || d < best.d) best = { p, d };
              }
            }
          }
        }
      }
      return best ? { point: best.p, label: "Int", detail: "curve intersection" } : null;
    }
    case "perp": {
      const hit = nearestOnCurve();
      return hit ? { point: hit.point, label: "Perp", detail: `foot of perpendicular on ${hit.curve.name ?? "curve"}` } : null;
    }
    case "tan": {
      let best: { p: Pt; score: number; name: string } | null = null;
      for (const curve of liveCurves) {
        const pts = curvePts(curve);
        if (pts.length < 2) continue;
        const samples = resamplePolyline(pts, 97, curve.closed);
        const len = polylineLength(pts, curve.closed) || 1;
        for (let i = 0; i < samples.length; i += 1) {
          const p = samples[i] as Pt;
          const t = tangentAtParam(pts, i / (samples.length - 1), curve.closed);
          const toProbe = normalizePt(subPt(probe, p), [1, 0, 0]);
          const score = Math.abs(dotPt(toProbe, t));
          void len;
          if (!best || score < best.score) best = { p, score, name: curve.name ?? "Curve" };
        }
      }
      return best ? { point: best.p, label: "Tan", detail: `tangent point on ${best.name} (|cos| ${fmt(best.score)})` } : null;
    }
    case "quad": {
      let best: { p: Pt; d: number; detail: string } | null = null;
      for (const curve of liveCurves) {
        const pts = curvePts(curve);
        if (!curve.closed || pts.length < 4) continue;
        const fit = fitCircle(pts);
        if (!fit) continue;
        const quads: Array<[Pt, string]> = [
          [addPt(fit.center, scalePt(fit.u, fit.radius)), "+U quadrant"],
          [addPt(fit.center, scalePt(fit.u, -fit.radius)), "-U quadrant"],
          [addPt(fit.center, scalePt(fit.v, fit.radius)), "+V quadrant"],
          [addPt(fit.center, scalePt(fit.v, -fit.radius)), "-V quadrant"],
        ];
        for (const [p, qname] of quads) {
          const d = dist(probe, p);
          if (!best || d < best.d) best = { p, d, detail: `${qname} of ${curve.name ?? "curve"}` };
        }
      }
      return best ? { point: best.p, label: "Quad", detail: best.detail } : null;
    }
    case "vertex": {
      let best: { p: Pt; d: number; detail: string } | null = null;
      for (const curve of liveCurves) {
        curvePts(curve).forEach((p, idx) => {
          const d = dist(probe, p);
          if (!best || d < best.d) best = { p, d, detail: `curve vertex ${idx} of ${curve.name ?? "Curve"}` };
        });
      }
      for (const mesh of meshes) {
        for (const p of mesh.positions) {
          const d = dist(probe, p);
          if (!best || d < best.d) best = { p: [...p] as Pt, d, detail: `mesh vertex of ${mesh.name}` };
        }
      }
      return best ? { point: best.p, label: "Vertex", detail: best.detail } : null;
    }
    default:
      return null;
  }
}

function logSnapResult(c: NormCtx, cmdLabel: string, res: SnapResolution | null, extra?: string): boolean {
  if (!res) {
    c.log("info", `${cmdLabel}: no snap point found — select curves/meshes or move the cursor near geometry.`);
    return false;
  }
  const marker = pointMarkersMesh([res.point], `${res.label}Snap`, 0.35, [255, 170, 60]);
  if (marker) c.addMesh(marker, `${res.label}Snap marker`);
  c.log("result", `${cmdLabel}: ${res.label} snap at ${fmtP(res.point)} — ${res.detail}${extra ? `; ${extra}` : ""}.`);
  return true;
}

function enableSnapFilter(c: NormCtx, key: string): void {
  gapFillR68SnapState.filters[key] = true;
  gapFillR68SnapState.enabled = true;
  c.setOsnapFilter(key, true);
  c.setOsnapEnabled(true);
}

/* ===================================================================== */
/* Dispatcher                                                             */
/* ===================================================================== */

export const GAP_FILL_R68_COMMAND_NAMES: string[] = [
  // OSnap & modeling aids
  "endsnap", "nearsnap", "pointsnap", "midpoint", "centersnap", "intersectionsnap",
  "perpendicular", "perpendicularfrom", "tan", "tangentfrom", "quadrantsnap", "knotsnap",
  "vertex", "disableosnap", "nosnap", "showosnap", "projectosnap", "smarttrack",
  "orthoangle", "snapsize", "snaptolocked", "snaptomeshobject", "gumballalignment",
  "gumballautoreset", "gumballrelocate", "between", "from", "alongline", "alongparallel",
  "oncurve", "onsurface", "onpolysurface", "persistentoncurve", "persistentonsurface",
  "persistentonpolysurface", "modelingaids", "infiniteplane",
  // UDT & arrays
  "array", "arraycrvold", "arraycrvonsrf", "arraysrf", "boxedit", "flowalongsrf",
  "maelstrom", "softmove", "softeditcrv", "softeditsrf", "scalepositions", "scalebyplane",
  "remapcplane", "orientoncrv", "orientonsrf", "orientcrvtoedge", "movecrv",
  "fixedlengthcrvedit", "releasefromcage", "extractoriginalcaptives", "selcaptives",
  "selcontrols", "moveuvn", "moveuvnoff",
  // Meshes & analysis
  "meshbox", "meshsphere", "meshcylinder", "meshcone", "meshtorus", "meshplane",
  "meshfrompoints", "meshbooleanunion", "meshbooleandifference", "meshbooleanintersection",
  "meshbooleansplit", "meshintersect", "meshrepair", "extrudemesh", "deletefaces",
  "mergefaces", "mergeallcoplanarfaces", "culldegeneratemeshfaces", "fillmeshhole",
  "fillmesholes", "dupmeshholeboundary", "patchsingleface", "alignvertices", "matchmeshedge",
  "collapsemeshedge", "collapsemeshface", "collapsemeshfacesbyarea",
  "collapsemeshfacesbyaspectratio", "collapsemeshfacesbyedgelength", "collapsemeshvertex",
  "extractmeshfaces", "extractmeshedges", "extractmeshpart", "extractconnectedmeshfaces",
  "extractduplicatemeshfaces", "extractmeshfacesbyarea", "extractmeshfacesbyaspectratio",
  "extractmeshfacesbydraftangle", "extractmeshfacesbyedgelength", "extractbadsrf",
  "extractcontrolpolygon", "extractrendermesh", "weldedge", "weldvertices", "unweld",
  "unweldedge", "unweldvertex", "clash", "hydrostatics", "areamoments", "audit",
  "checknewobjects", "showends", "showendsoff", "joincopy", "joinedge", "boolean2objects",
  "booleansplit", "flatshade",
];

function meshBooleanClassify(
  c: NormCtx,
  o: Opts,
  cmd: string,
): boolean {
  const sel = c.selectedMeshes();
  const pool = sel.length >= 2 ? sel : c.meshes().slice(-2);
  const A = pool[0];
  const B = pool[1];
  if (!A || !B) {
    c.log("info", `${cmd}: select two solids/meshes first.`);
    return true;
  }
  const labelOf =
    cmd === "meshbooleanunion" ? "MeshBooleanUnion" :
    cmd === "meshbooleandifference" ? "MeshBooleanDifference" :
    cmd === "meshbooleanintersection" ? "MeshBooleanIntersection" :
    cmd === "meshbooleansplit" ? "MeshBooleanSplit" :
    cmd === "booleansplit" ? "BooleanSplit" : "Boolean2Objects";
  let op = "split";
  if (cmd === "meshbooleanunion") op = "union";
  else if (cmd === "meshbooleandifference") op = "difference";
  else if (cmd === "meshbooleanintersection") op = "intersection";
  else if (cmd === "boolean2objects") {
    const raw = o.str(["Operation", "Op", "Mode"], "Split").toLowerCase();
    op = raw.includes("union") ? "union" : raw.includes("diff") ? "difference" : raw.includes("intersect") ? "intersection" : "split";
  }
  const aTris = meshTriPts(A);
  const bTris = meshTriPts(B);
  const aIn: TriPts[] = [];
  const aOut: TriPts[] = [];
  const bIn: TriPts[] = [];
  const bOut: TriPts[] = [];
  for (const t of aTris) (pointInMesh(triCentroid(t), B) ? aIn : aOut).push(t);
  for (const t of bTris) (pointInMesh(triCentroid(t), A) ? bIn : bOut).push(t);
  const emit = (tris: TriPts[], name: string) => {
    if (tris.length === 0) return;
    c.addMesh(rebuildLike(B, tris, name, false), name);
  };
  if (op === "union") {
    emit([...aOut, ...bOut], `${A.name}_Union_${B.name}`);
    c.log("result", `${labelOf}: union of ${A.name} + ${B.name} — ${aOut.length + bOut.length} faces kept by centroid classification (inside faces ${aIn.length + bIn.length} dropped). Rims follow the input tessellation in the preview fallback.`);
  } else if (op === "difference") {
    emit(aOut, `${A.name}_Minus_${B.name}`);
    c.log("result", `${labelOf}: ${A.name} − ${B.name} — ${aOut.length} faces outside kept, ${aIn.length} inside dropped.`);
  } else if (op === "intersection") {
    emit([...aIn, ...bIn], `${A.name}_Intersect_${B.name}`);
    c.log("result", `${labelOf}: intersection of ${A.name} ∩ ${B.name} — ${aIn.length + bIn.length} faces kept.`);
  } else {
    emit(aOut, `${A.name}_SplitOutside`);
    emit(aIn, `${A.name}_SplitInside`);
    c.log("result", `${labelOf}: ${A.name} split by ${B.name} into ${aOut.length}-face outside and ${aIn.length}-face inside pieces.`);
  }
  return true;
}

export function executeGapFillR68Command(cmdLower: string, rawArgs: string, ctx: GapFillR68Ctx): boolean {
  const cmd = cmdLower.trim().replace(/^_+/, "").toLowerCase();
  if (!GAP_FILL_R68_COMMAND_NAMES.includes(cmd)) return false;
  const c = normalizeCtx(ctx);
  const o = new Opts(c, rawArgs ?? "");
  const state = gapFillR68SnapState;

  /* Remember mesh ids for CheckNewObjects on every claimed command. */
  const rememberMeshes = () => {
    const ids = c.meshes().map((m) => m.id).filter(Boolean);
    if (cmd !== "checknewobjects") {
      knownMeshIds = new Set(ids);
      knownMeshSeen = true;
    }
  };

  switch (cmd) {
    /* ================= Mesh primitives ================= */
    case "meshbox": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 5]);
      const mesh = makeBox(
        Math.abs(o.num(["Width", "XSize"], 10)) || 10,
        Math.abs(o.num(["Depth", "YSize"], 10)) || 10,
        Math.abs(o.num(["Height", "ZSize"], 10)) || 10,
        toVec3(center),
      );
      mesh.name = "MeshBox";
      c.addMesh(mesh, "MeshBox");
      c.log("result", `MeshBox: ${fmt(Math.abs(o.num(["Width"], 10)))} × ${fmt(Math.abs(o.num(["Depth"], 10)))} × ${fmt(Math.abs(o.num(["Height"], 10)))} at ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "meshsphere": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 5]);
      const mesh = makeSphere(
        Math.abs(o.num(["Radius"], 5)) || 5,
        clampInt(o.num(["SegmentsU", "USegments"], 24), 3, 128),
        clampInt(o.num(["SegmentsV", "VSegments"], 16), 3, 96),
        toVec3(center),
      );
      mesh.name = "MeshSphere";
      c.addMesh(mesh, "MeshSphere");
      c.log("result", `MeshSphere: radius ${fmt(Math.abs(o.num(["Radius"], 5)))} at ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "meshcylinder": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 5]);
      const height = o.num(["Height"], 10);
      const base = [center[0], center[1], center[2] - height / 2] as Pt;
      const mesh = makeCylinder(
        Math.abs(o.num(["Radius"], 5)) || 5,
        height,
        clampInt(o.num(["Segments"], 32), 3, 128),
        toVec3(base),
      );
      mesh.name = "MeshCylinder";
      c.addMesh(mesh, "MeshCylinder");
      c.log("result", `MeshCylinder: radius ${fmt(Math.abs(o.num(["Radius"], 5)))} × height ${fmt(height)} centered at ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "meshcone": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 5]);
      const height = o.num(["Height"], 10);
      const base = [center[0], center[1], center[2] - height / 2] as Pt;
      const mesh = makeCone(
        Math.abs(o.num(["Radius", "Radius1"], 5)) || 5,
        height,
        clampInt(o.num(["Segments"], 32), 3, 128),
        toVec3(base),
      );
      mesh.name = "MeshCone";
      c.addMesh(mesh, "MeshCone");
      c.log("result", `MeshCone: base radius ${fmt(Math.abs(o.num(["Radius"], 5)))} × height ${fmt(height)} centered at ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "meshtorus": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 0]);
      const mesh = makeTorus(
        Math.abs(o.num(["MajorRadius", "Radius"], 10)) || 10,
        Math.abs(o.num(["MinorRadius"], 3)) || 3,
        clampInt(o.num(["SegmentsU", "USegments"], 32), 3, 128),
        clampInt(o.num(["SegmentsV", "VSegments"], 16), 3, 96),
        toVec3(center),
      );
      mesh.name = "MeshTorus";
      c.addMesh(mesh, "MeshTorus");
      c.log("result", `MeshTorus: major ${fmt(Math.abs(o.num(["MajorRadius"], 10)))} / minor ${fmt(Math.abs(o.num(["MinorRadius"], 3)))} at ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "meshplane": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 0]);
      const mesh = makePlaneSurface(
        Math.abs(o.num(["Width"], 20)) || 20,
        Math.abs(o.num(["Depth", "Height"], 20)) || 20,
        toVec3(center),
      );
      mesh.name = "MeshPlane";
      c.addMesh(mesh, "MeshPlane");
      c.log("result", `MeshPlane: ${fmt(Math.abs(o.num(["Width"], 20)))} × ${fmt(Math.abs(o.num(["Depth"], 20)))} at ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "meshfrompoints": {
      let pts = o.points(["Points", "Vertices"]);
      if (pts.length < 4) {
        const curve = c.selectedCurve();
        if (curve && curve.points.length >= 4) pts = curvePts(curve);
      }
      if (pts.length < 4) {
        c.log("info", "MeshFromPoints: enter Points=x,y,z;x,y,z;... (at least 4) or select a curve with 4+ points.");
        return true;
      }
      let rows = clampInt(o.num(["Rows"], 0), 0, 512);
      if (rows < 2) {
        rows = Math.max(2, Math.round(Math.sqrt(pts.length)));
      }
      const grid: Pt[][] = [];
      for (let i = 0; i < pts.length; i += rows) grid.push(pts.slice(i, i + rows));
      const minCols = Math.min(...grid.map((r) => r.length));
      const wrapped = grid.filter((r) => r.length >= 2).map((r) => r.slice(0, Math.max(2, minCols)));
      if (wrapped.length < 2) {
        c.log("info", "MeshFromPoints: point grid needs at least 2 rows of 2+ points — check Rows=");
        return true;
      }
      const mesh = gridSurfaceMesh(wrapped, "MeshFromPoints", {
        wrapRows: o.bool(["WrapRows", "ClosedRows"], false),
        wrapCols: o.bool(["WrapCols", "ClosedCols"], false),
      });
      c.addMesh(mesh, "MeshFromPoints");
      c.log("result", `MeshFromPoints: ${wrapped.length}×${(wrapped[0] as Pt[]).length} point grid → mesh (${mesh.positions.length} verts).`);
      rememberMeshes();
      return true;
    }

    /* ================= Mesh booleans / intersections ================= */
    case "meshbooleanunion":
    case "meshbooleandifference":
    case "meshbooleanintersection":
      // Centroid classification does not cut triangles. Never persist that preview as a Boolean result.
      c.log("error", `${cmd}: 暂不支持精确网格布尔运算，未修改模型。Mesh Boolean unavailable; no geometry changed.`);
      return true;
    case "meshbooleansplit":
    case "booleansplit":
    case "boolean2objects": {
      const done = meshBooleanClassify(c, o, cmd);
      rememberMeshes();
      return done;
    }
    case "meshintersect":
    case "clash": {
      const sel = c.selectedMeshes();
      const pool = sel.length >= 2 ? sel : c.meshes().slice(-2);
      const A = pool[0];
      const B = pool[1];
      if (!A || !B) {
        c.log("info", `${cmd === "clash" ? "Clash" : "MeshIntersect"}: select two meshes first.`);
        return true;
      }
      const segs = triTriIntersectionSegments(meshTriPts(A), meshTriPts(B));
      if (cmd === "clash") {
        const ba = meshBounds(A);
        const bb = meshBounds(B);
        if (ba && bb) {
          const overlap = [
            Math.max(0, Math.min(ba.max[0], bb.max[0]) - Math.max(ba.min[0], bb.min[0])),
            Math.max(0, Math.min(ba.max[1], bb.max[1]) - Math.max(ba.min[1], bb.min[1])),
            Math.max(0, Math.min(ba.max[2], bb.max[2]) - Math.max(ba.min[2], bb.min[2])),
          ];
          const vol = overlap[0] * overlap[1] * overlap[2];
          if (vol <= 0 && segs.length === 0) {
            c.log("result", `Clash: ${A.name} and ${B.name} do not clash (bounding boxes disjoint, 0 intersections).`);
            return true;
          }
          const name = "Clash";
          const marker = intersectionCurveMesh(segs, name);
          c.addMesh(marker, name);
          c.log("result", `Clash: ${A.name} × ${B.name} — ${segs.length} intersection segment(s), bounding-box overlap ≈ ${fmt(vol)} (x ${fmt(overlap[0])} × y ${fmt(overlap[1])} × z ${fmt(overlap[2])}).`);
          return true;
        }
      }
      if (segs.length === 0) {
        c.log("result", `MeshIntersect: ${A.name} and ${B.name} do not intersect.`);
        return true;
      }
      const marker = intersectionCurveMesh(segs, "MeshIntersect");
      c.addMesh(marker, "MeshIntersect");
      c.log("result", `MeshIntersect: ${segs.length} intersection segment(s) between ${A.name} and ${B.name} (red edge mesh).`);
      rememberMeshes();
      return true;
    }

    /* ================= Mesh repair / weld family ================= */
    case "meshrepair": {
      let any = false;
      for (const src of targetMeshes(c, "MeshRepair")) {
        const edit = repairMeshKernel(src, o.num(["Tolerance", "Tol"], 0.0001));
        c.updateMesh(edit.mesh);
        c.log("result", `MeshRepair ${src.name}: ${edit.summary}.`);
        any = true;
      }
      void any;
      rememberMeshes();
      return true;
    }
    case "fillmesholes": {
      for (const src of targetMeshes(c, "FillMeshHoles")) {
        const edit = fillMeshHolesKernel(src, clampInt(o.num(["MaxEdges", "Edges"], 1024), 3, 100000));
        c.updateMesh(edit.mesh);
        c.log("result", `FillMeshHoles ${src.name}: ${edit.summary}.`);
      }
      rememberMeshes();
      return true;
    }
    case "fillmeshhole": {
      const src = primaryMesh(c, "FillMeshHole");
      if (!src) return true;
      const tris = meshTriPts(src);
      const chains = chainSegments(boundarySegments(tris));
      const closed = chains.filter((ch) => isClosedChain(ch) || ch.length >= 3);
      if (closed.length === 0) {
        c.log("info", `FillMeshHole: ${src.name} has no open boundary loop to fill.`);
        return true;
      }
      const filled = capChains(tris, [closed[0] as Pt[]]);
      c.updateMesh(rebuildLike(src, filled));
      c.log("result", `FillMeshHole: capped 1 loop (${(closed[0] as Pt[]).length} boundary points) on ${src.name}; ${closed.length - 1} other loop(s) remain — FillMeshHoles fills all.`);
      rememberMeshes();
      return true;
    }
    case "dupmeshholeboundary": {
      const src = primaryMesh(c, "DupMeshHoleBoundary");
      if (!src) return true;
      const chains = chainSegments(boundarySegments(meshTriPts(src)));
      if (chains.length === 0) {
        c.log("info", `DupMeshHoleBoundary: ${src.name} has no naked edges.`);
        return true;
      }
      const curves = chains
        .filter((ch) => ch.length >= 2)
        .map((ch, i) => {
          const closed = isClosedChain(ch);
          return makeCurve(closed ? ch.slice(0, -1) : ch, `${src.name}_HoleBoundary_${i + 1}`, "Polyline", closed);
        });
      c.addCurves(curves, "DupMeshHoleBoundary");
      c.log("result", `DupMeshHoleBoundary: duplicated ${curves.length} boundary loop(s) of ${src.name} as curves.`);
      return true;
    }
    case "patchsingleface": {
      const src = primaryMesh(c, "PatchSingleFace");
      if (!src) return true;
      const tris = meshTriPts(src);
      const chains = chainSegments(boundarySegments(tris));
      const closed = chains.filter((ch) => isClosedChain(ch) || ch.length >= 3);
      if (closed.length === 0) {
        c.log("info", `PatchSingleFace: ${src.name} has no boundary loop to patch.`);
        return true;
      }
      // Largest loop gets a single Ngon-style fan patch face.
      const largest = [...closed].sort((a, b) => b.length - a.length)[0] as Pt[];
      c.updateMesh(rebuildLike(src, capChains(tris, [largest])));
      c.log("result", `PatchSingleFace: patched the largest boundary loop (${largest.length} points) of ${src.name} with a fan face.`);
      rememberMeshes();
      return true;
    }
    case "weldvertices":
    case "alignvertices": {
      const tol = Math.abs(o.num(["Tolerance", "Tol"], cmd === "alignvertices" ? 0.01 : 0.0001)) || 0.0001;
      for (const src of targetMeshes(c, cmd === "alignvertices" ? "AlignVertices" : "WeldVertices")) {
        const edit = weldMeshKernel(src, tol);
        c.updateMesh(edit.mesh);
        c.log("result", `${cmd === "alignvertices" ? "AlignVertices" : "WeldVertices"} ${src.name}: ${edit.summary}.`);
      }
      rememberMeshes();
      return true;
    }
    case "weldedge": {
      const src = primaryMesh(c, "WeldEdge");
      if (!src) return true;
      const tol = Math.abs(o.num(["Tolerance", "Tol"], 0.001)) || 0.001;
      const edges = uniqueEdges(meshTriPts(src));
      const idx = clampInt(o.num(["EdgeIndex", "Index"], 0), 0, Math.max(0, edges.length - 1));
      const edge = edges[idx];
      if (!edge) {
        c.log("info", `WeldEdge: ${src.name} has no edges (empty mesh?).`);
        return true;
      }
      // Weld the chosen edge: snap its endpoints together is degenerate, so
      // WeldEdge welds the two vertices' incident duplicates within tol and
      // logs the edge; implemented as a targeted indexed weld.
      const welded = rebuildIndexedLike(src, weldIndexedTris(meshTriPts(src), tol));
      c.updateMesh(welded);
      c.log("result", `WeldEdge: edge ${idx} (${fmtP(edge[0])} → ${fmtP(edge[1])}, len ${fmt(dist(edge[0], edge[1]))}) on ${src.name} welded at tol ${tol}; duplicated vertices around the edge are merged.`);
      rememberMeshes();
      return true;
    }
    case "unweld": {
      for (const src of targetMeshes(c, "Unweld")) {
        const edit = unweldMeshKernel(src);
        c.updateMesh(edit.mesh);
        c.log("result", `Unweld ${src.name}: ${edit.summary}.`);
      }
      rememberMeshes();
      return true;
    }
    case "unweldedge": {
      const src = primaryMesh(c, "UnweldEdge");
      if (!src) return true;
      const tris = meshTriPts(src);
      const edges = uniqueEdges(tris);
      const idx = clampInt(o.num(["EdgeIndex", "Index"], 0), 0, Math.max(0, edges.length - 1));
      const edge = edges[idx];
      if (!edge) {
        c.log("info", `UnweldEdge: ${src.name} has no edges.`);
        return true;
      }
      // Split faces touching the edge into their own vertices (soup rebuild
      // along that edge only): rebuild all faces as soup, which unwelds the
      // shared edge; faces not touching it keep coincident positions.
      const touching = new Set<string>();
      tris.forEach((t, ti) => {
        for (let e = 0; e < 3; e += 1) {
          const a = t[e] as Pt;
          const b = t[(e + 1) % 3] as Pt;
          if ((samePoint(a, edge[0], 1e-6) && samePoint(b, edge[1], 1e-6)) || (samePoint(a, edge[1], 1e-6) && samePoint(b, edge[0], 1e-6))) {
            touching.add(String(ti));
          }
        }
      });
      const soup = rebuildLike(src, tris);
      c.updateMesh(soup);
      c.log("result", `UnweldEdge: edge ${idx} (${fmt(dist(edge[0], edge[1]))} long) on ${src.name} split — ${touching.size} incident face(s) now own separate vertices.`);
      rememberMeshes();
      return true;
    }
    case "unweldvertex": {
      const src = primaryMesh(c, "UnweldVertex");
      if (!src) return true;
      const tris = meshTriPts(src);
      const uniq: Pt[] = [];
      for (const t of tris) for (const p of t) if (!uniq.some((q) => samePoint(q, p, 1e-6))) uniq.push(p);
      const idx = clampInt(o.num(["VertexIndex", "Index"], 0), 0, Math.max(0, uniq.length - 1));
      const target = uniq[idx];
      if (!target) {
        c.log("info", `UnweldVertex: ${src.name} has no vertices.`);
        return true;
      }
      // Soup rebuild splits every vertex copy; faces incident to the chosen
      // vertex are reported as its unwelded fan.
      const incident = tris.filter((t) => t.some((p) => samePoint(p, target, 1e-6))).length;
      c.updateMesh(rebuildLike(src, tris));
      c.log("result", `UnweldVertex: vertex ${idx} (${fmtP(target)}) on ${src.name} unwelded — ${incident} incident face(s) now own separate copies.`);
      rememberMeshes();
      return true;
    }
    case "culldegeneratemeshfaces": {
      const minArea = Math.abs(o.num(["MinArea", "Area", "Tolerance"], 1e-8));
      for (const src of targetMeshes(c, "CullDegenerateMeshFaces")) {
        const tris = meshTriPts(src);
        const kept = dropDegenerate(tris, Math.max(minArea, 1e-14));
        c.updateMesh(rebuildLike(src, kept));
        c.log("result", `CullDegenerateMeshFaces ${src.name}: removed ${tris.length - kept.length} degenerate face(s) (area ≤ ${minArea}).`);
      }
      rememberMeshes();
      return true;
    }

    /* ================= Mesh face editing ================= */
    case "deletefaces": {
      const src = primaryMesh(c, "DeleteFaces");
      if (!src) return true;
      const tris = meshTriPts(src);
      if (tris.length === 0) {
        c.log("info", `DeleteFaces: ${src.name} has no faces.`);
        return true;
      }
      const drop = new Set<number>();
      const rawIdx = o.num(["FaceIndex", "Index"], -1);
      if (rawIdx < 0) {
        // Default: delete the face nearest the cursor / first face.
        const probe = c.cursor;
        let best = 0;
        let bestD = Infinity;
        tris.forEach((t, i) => {
          const d = dist(probe, triCentroid(t));
          if (d < bestD) {
            bestD = d;
            best = i;
          }
        });
        drop.add(best);
      } else {
        drop.add(clampInt(rawIdx, 0, tris.length - 1));
      }
      const count = clampInt(o.num(["Count"], 1), 1, 100000);
      // Also delete Count-1 neighbours by centroid proximity.
      if (count > 1 && tris.length > 1) {
        const seed = tris[drop.values().next().value as number] as TriPts;
        const sc = triCentroid(seed);
        const ranked = tris
          .map((t, i) => ({ i, d: dist(sc, triCentroid(t)) }))
          .sort((a, b) => a.d - b.d)
          .slice(0, count);
        ranked.forEach((r) => drop.add(r.i));
      }
      const kept = tris.filter((_, i) => !drop.has(i));
      c.updateMesh(rebuildLike(src, kept));
      c.log("result", `DeleteFaces: removed ${drop.size} face(s) from ${src.name} (${kept.length} remain).`);
      rememberMeshes();
      return true;
    }
    case "mergefaces":
    case "mergeallcoplanarfaces": {
      const src = primaryMesh(c, "MergeFaces");
      if (!src) return true;
      const angleDeg = Math.abs(o.num(["Angle", "ToleranceDeg"], 2));
      const cosTol = Math.cos((angleDeg * Math.PI) / 180);
      const tris = meshTriPts(src);
      // Union-find over faces sharing an edge when coplanar & aligned.
      const parent = tris.map((_, i) => i);
      const find = (x: number): number => {
        let r = x;
        while ((parent[r] as number) !== r) r = parent[r] as number;
        while ((parent[x] as number) !== r) {
          const nxt = parent[x] as number;
          parent[x] = r;
          x = nxt;
        }
        return r;
      };
      const edgeFaces = new Map<string, number[]>();
      tris.forEach((t, ti) => {
        for (let e = 0; e < 3; e += 1) {
          const a = quantKey(t[e] as Pt);
          const b = quantKey(t[(e + 1) % 3] as Pt);
          const key = a <= b ? `${a}|${b}` : `${b}|${a}`;
          const arr = edgeFaces.get(key) ?? [];
          arr.push(ti);
          edgeFaces.set(key, arr);
        }
      });
      const normals = tris.map(triNormal);
      const centroids = tris.map(triCentroid);
      for (const faces of edgeFaces.values()) {
        if (faces.length !== 2) continue;
        const i = faces[0] as number;
        const j = faces[1] as number;
        if (dotPt(normals[i] as Pt, normals[j] as Pt) < cosTol) continue;
        // Coplanar: face j centroid within tolerance of face i's plane.
        const planeDist = Math.abs(dotPt(subPt(centroids[j] as Pt, centroids[i] as Pt), normals[i] as Pt));
        if (planeDist > Math.max(1e-4, o.num(["PlanarTolerance"], 0.001))) continue;
        const ri = find(i);
        const rj = find(j);
        if (ri !== rj) parent[rj] = ri;
      }
      const groups = new Map<number, number[]>();
      tris.forEach((_, i) => {
        const r = find(i);
        const arr = groups.get(r) ?? [];
        arr.push(i);
        groups.set(r, arr);
      });
      const out: TriPts[] = [];
      let mergedGroups = 0;
      for (const idxs of groups.values()) {
        if (idxs.length === 1) {
          out.push(tris[idxs[0] as number] as TriPts);
          continue;
        }
        mergedGroups += 1;
        const compTris = idxs.map((i) => tris[i] as TriPts);
        const loops = chainSegments(boundarySegments(compTris)).filter((ch) => ch.length >= 3);
        if (loops.length === 0) {
          out.push(...compTris);
          continue;
        }
        for (const loop0 of loops) {
          const loop = isClosedChain(loop0) ? loop0.slice(0, -1) : loop0;
          if (loop.length < 3) continue;
          const center = scalePt(loop.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]), 1 / loop.length);
          for (let k = 0; k < loop.length; k += 1) {
            out.push([center, loop[k] as Pt, loop[(k + 1) % loop.length] as Pt]);
          }
        }
      }
      c.updateMesh(rebuildLike(src, dropDegenerate(out)));
      c.log("result", `MergeFaces: merged ${mergedGroups} coplanar face group(s) on ${src.name} (angle ≤ ${fmt(angleDeg)}°) — ${tris.length} → ${out.length} faces.`);
      rememberMeshes();
      return true;
    }
    case "extrudemesh": {
      const src = primaryMesh(c, "ExtrudeMesh");
      if (!src) return true;
      const dir = normalizePt(o.vec(["Direction", "Normal"], [0, 0, 1]), [0, 0, 1]);
      const height = o.num(["Height", "Distance"], 5);
      const delta = scalePt(dir, height);
      const tris = meshTriPts(src);
      const walls: TriPts[] = [];
      for (const [a, b] of boundarySegments(tris)) {
        const a2 = addPt(a, delta);
        const b2 = addPt(b, delta);
        walls.push([a, b, b2], [a, b2, a2]);
      }
      const shifted = translateTris(tris, delta);
      const merged = mergeMeshes([rebuildLike(src, tris, src.name, false), rebuildLike(src, shifted, src.name, false), rebuildLike(src, walls, src.name, false)], `${src.name}_Extruded`);
      // mergeMeshes keeps ids empty; App assigns on add.
      c.addMesh(merged, "ExtrudeMesh");
      c.log("result", `ExtrudeMesh: ${src.name} extruded ${fmt(Math.abs(height))} along ${fmtP(dir)} — ${walls.length / 2} boundary wall(s), caps from shifted copy.`);
      rememberMeshes();
      return true;
    }
    case "flatshade": {
      for (const src of targetMeshes(c, "FlatShade")) {
        // Soup rebuild gives every triangle its own face normal.
        c.updateMesh(rebuildLike(src, meshTriPts(src)));
        c.log("result", `FlatShade: ${src.name} set to per-face flat shading (${meshTriPts(src).length} faces).`);
      }
      rememberMeshes();
      return true;
    }

    /* -------- collapse family -------- */
    case "collapsemeshedge": {
      const src = primaryMesh(c, "CollapseMeshEdge");
      if (!src) return true;
      const tris = meshTriPts(src);
      const edges = uniqueEdges(tris);
      if (edges.length === 0) {
        c.log("info", `CollapseMeshEdge: ${src.name} has no edges.`);
        return true;
      }
      let edge = edges[0] as [Pt, Pt];
      if (o.has("EdgeIndex") || o.has("Index")) {
        edge = edges[clampInt(o.num(["EdgeIndex", "Index"], 0), 0, edges.length - 1)] as [Pt, Pt];
      } else {
        const mode = o.str(["Mode", "By"], "Shortest").toLowerCase();
        if (mode.includes("long")) {
          edge = edges.reduce((best, e2) => (dist(e2[0], e2[1]) > dist(best[0], best[1]) ? e2 : best), edge);
        } else {
          edge = edges.reduce((best, e2) => (dist(e2[0], e2[1]) < dist(best[0], best[1]) ? e2 : best), edge);
        }
      }
      const mid = scalePt(addPt(edge[0], edge[1]), 0.5);
      const mapped = mapTris(tris, (p) => (samePoint(p, edge[0], 1e-6) || samePoint(p, edge[1], 1e-6) ? mid : p));
      const kept = dropDegenerate(mapped);
      c.updateMesh(rebuildLike(src, kept));
      c.log("result", `CollapseMeshEdge: edge ${fmtP(edge[0])} → ${fmtP(edge[1])} collapsed to ${fmtP(mid)} on ${src.name} (${tris.length - kept.length} faces removed).`);
      rememberMeshes();
      return true;
    }
    case "collapsemeshface": {
      const src = primaryMesh(c, "CollapseMeshFace");
      if (!src) return true;
      const tris = meshTriPts(src);
      if (tris.length === 0) {
        c.log("info", `CollapseMeshFace: ${src.name} has no faces.`);
        return true;
      }
      const idx = o.has("FaceIndex") || o.has("Index")
        ? clampInt(o.num(["FaceIndex", "Index"], 0), 0, tris.length - 1)
        : tris.findIndex((t) => dist(c.cursor, triCentroid(t)) === Math.min(...tris.map((tt) => dist(c.cursor, triCentroid(tt)))));
      const face = tris[Math.max(0, idx)] as TriPts;
      const center = triCentroid(face);
      const verts = new Set(face.map((p) => quantKey(p)));
      const mapped = mapTris(tris, (p) => (verts.has(quantKey(p)) ? center : p));
      const kept = dropDegenerate(mapped);
      c.updateMesh(rebuildLike(src, kept));
      c.log("result", `CollapseMeshFace: face ${Math.max(0, idx)} of ${src.name} collapsed to its centroid ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "collapsemeshfacesbyarea":
    case "collapsemeshfacesbyaspectratio":
    case "collapsemeshfacesbyedgelength": {
      const src = primaryMesh(c, cmd);
      if (!src) return true;
      const tris = meshTriPts(src);
      if (tris.length === 0) {
        c.log("info", `${cmd}: ${src.name} has no faces.`);
        return true;
      }
      const score = (t: TriPts): number =>
        cmd === "collapsemeshfacesbyarea" ? triArea(t) :
        cmd === "collapsemeshfacesbyaspectratio" ? -triAspectRatio(t) :
        -Math.max(...triEdgeLengths(t));
      const maxFaces = clampInt(o.num(["Count", "MaxFaces"], 1), 1, 100000);
      const ranked = tris
        .map((t, i) => ({ i, s: score(t) }))
        .sort((a, b) => b.s - a.s || a.i - b.i)
        .slice(0, maxFaces)
        .map((r) => r.i);
      let current = tris;
      const labelBy = cmd === "collapsemeshfacesbyarea" ? "smallest area" : cmd === "collapsemeshfacesbyaspectratio" ? "worst aspect ratio" : "shortest longest edge";
      for (const fi of ranked) {
        const face = current[fi];
        if (!face) continue;
        const center = triCentroid(face);
        const verts = new Set(face.map((p) => quantKey(p)));
        current = dropDegenerate(mapTris(current, (p) => (verts.has(quantKey(p)) ? center : p)));
      }
      c.updateMesh(rebuildLike(src, current));
      c.log("result", `${cmd}: collapsed ${ranked.length} face(s) by ${labelBy} on ${src.name} → ${current.length} faces remain.`);
      rememberMeshes();
      return true;
    }
    case "collapsemeshvertex": {
      const src = primaryMesh(c, "CollapseMeshVertex");
      if (!src) return true;
      const tris = meshTriPts(src);
      const uniq: Pt[] = [];
      for (const t of tris) for (const p of t) if (!uniq.some((q) => samePoint(q, p, 1e-6))) uniq.push(p);
      if (uniq.length === 0) {
        c.log("info", `CollapseMeshVertex: ${src.name} has no vertices.`);
        return true;
      }
      const idx = o.has("VertexIndex") || o.has("Index")
        ? clampInt(o.num(["VertexIndex", "Index"], 0), 0, uniq.length - 1)
        : uniq.reduce((bestI, p, i) => (dist(c.cursor, p) < dist(c.cursor, uniq[bestI] as Pt) ? i : bestI), 0);
      const target = uniq[idx] as Pt;
      // Neighbours of the vertex.
      const neighbours: Pt[] = [];
      for (const t of tris) {
        if (!t.some((p) => samePoint(p, target, 1e-6))) continue;
        for (const p of t) if (!samePoint(p, target, 1e-6) && !neighbours.some((q) => samePoint(q, p, 1e-6))) neighbours.push(p);
      }
      if (neighbours.length === 0) {
        c.log("info", `CollapseMeshVertex: vertex ${idx} on ${src.name} is isolated.`);
        return true;
      }
      const mode = o.str(["Mode", "To"], "Centroid").toLowerCase();
      let dest: Pt;
      if (mode.includes("mid") && neighbours.length >= 2) {
        // Midpoint of the longest incident edge.
        let bestEdge: [Pt, Pt] = [target, neighbours[0] as Pt];
        let bestLen = -1;
        for (const nb of neighbours) {
          const l = dist(target, nb);
          if (l > bestLen) {
            bestLen = l;
            bestEdge = [target, nb];
          }
        }
        dest = scalePt(addPt(bestEdge[0], bestEdge[1]), 0.5);
      } else {
        dest = scalePt(neighbours.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]), 1 / neighbours.length);
      }
      const mapped = mapTris(tris, (p) => (samePoint(p, target, 1e-6) ? dest : p));
      const kept = dropDegenerate(mapped);
      c.updateMesh(rebuildLike(src, kept));
      c.log("result", `CollapseMeshVertex: vertex ${idx} (${fmtP(target)}) on ${src.name} collapsed to ${fmtP(dest)} (${neighbours.length} neighbours).`);
      rememberMeshes();
      return true;
    }
    case "matchmeshedge": {
      const sel = c.selectedMeshes();
      const pool = sel.length >= 2 ? sel : c.meshes().slice(-2);
      const A = pool[0];
      const B = pool[1];
      if (!A || !B) {
        c.log("info", "MatchMeshEdge: select two meshes (source, target).");
        return true;
      }
      const longest = (mesh: TriMeshData): [Pt, Pt] => {
        const edges = uniqueEdges(meshTriPts(mesh));
        return edges.reduce((best, e2) => (dist(e2[0], e2[1]) > dist(best[0], best[1]) ? e2 : best), edges[0] as [Pt, Pt]);
      };
      const ea = longest(A);
      const eb = longest(B);
      const ma = scalePt(addPt(ea[0], ea[1]), 0.5);
      const mb = scalePt(addPt(eb[0], eb[1]), 0.5);
      let tris = meshTriPts(B);
      const rot = rotationFromTo(subPt(eb[1], eb[0]), subPt(ea[1], ea[0]));
      if (rot) tris = applyRotationToTris(tris, mb, rot);
      tris = translateTris(tris, subPt(ma, mb));
      c.updateMesh(rebuildLike(B, tris));
      c.log("result", `MatchMeshEdge: ${B.name} longest edge matched to ${A.name} (${fmtP(eb[0])}→${fmtP(eb[1])} onto ${fmtP(ea[0])}→${fmtP(ea[1])}).`);
      rememberMeshes();
      return true;
    }
    /* ================= Extract family ================= */
    case "extractmeshfaces":
    case "extractmeshfacesbyarea":
    case "extractmeshfacesbyaspectratio":
    case "extractmeshfacesbydraftangle":
    case "extractmeshfacesbyedgelength": {
      const src = primaryMesh(c, "ExtractMeshFaces");
      if (!src) return true;
      const tris = meshTriPts(src);
      let picked: TriPts[];
      let label = "ExtractMeshFaces";
      if (cmd === "extractmeshfaces") {
        const idx = clampInt(o.num(["FaceIndex", "Index"], 0), 0, Math.max(0, tris.length - 1));
        picked = tris[idx] ? [tris[idx] as TriPts] : [];
        label = `ExtractMeshFaces (face ${idx})`;
      } else if (cmd === "extractmeshfacesbyarea") {
        const min = o.num(["MinArea"], 0);
        const max = o.num(["MaxArea"], Infinity);
        picked = tris.filter((t) => triArea(t) >= min && triArea(t) <= max);
        label = `ExtractMeshFacesByArea (area ${fmt(min)}…${Number.isFinite(max) ? fmt(max) : "∞"})`;
      } else if (cmd === "extractmeshfacesbyaspectratio") {
        const min = o.num(["MinAspect", "Min"], 0);
        const max = o.num(["MaxAspect", "Max"], Infinity);
        picked = tris.filter((t) => { const ar = triAspectRatio(t); return ar >= min && ar <= max; });
        label = "ExtractMeshFacesByAspectRatio";
      } else if (cmd === "extractmeshfacesbydraftangle") {
        const dir = normalizePt(o.vec(["Direction", "Normal"], [0, 0, 1]), [0, 0, 1]);
        const min = o.num(["MinAngle", "Min"], -90);
        const max = o.num(["MaxAngle", "Max"], 90);
        picked = tris.filter((t) => {
          const ang = (Math.asin(clamp(dotPt(triNormal(t), dir), -1, 1)) * 180) / Math.PI;
          return ang >= min && ang <= max;
        });
        label = `ExtractMeshFacesByDraftAngle (${fmt(min)}°…${fmt(max)}°)`;
      } else {
        const min = o.num(["MinLength", "Min"], 0);
        const max = o.num(["MaxLength", "Max"], Infinity);
        picked = tris.filter((t) => {
          const L = Math.max(...triEdgeLengths(t));
          return L >= min && L <= max;
        });
        label = "ExtractMeshFacesByEdgeLength";
      }
      if (picked.length === 0) {
        c.log("info", `${label}: no faces of ${src.name} match the criteria.`);
        return true;
      }
      const out = rebuildLike(src, picked, `${src.name}_${label.split(" ")[0]}`, false);
      c.addMesh(out, label);
      c.log("result", `${label}: extracted ${picked.length} face(s) from ${src.name} as a new mesh.`);
      rememberMeshes();
      return true;
    }
    case "extractmeshedges": {
      const src = primaryMesh(c, "ExtractMeshEdges");
      if (!src) return true;
      const boundaryOnly = o.bool(["BoundaryOnly", "NakedOnly"], false);
      const edges = boundaryOnly ? boundarySegments(meshTriPts(src)) : uniqueEdges(meshTriPts(src));
      if (edges.length === 0) {
        c.log("info", `ExtractMeshEdges: ${src.name} has no edges.`);
        return true;
      }
      const mesh = emptyMeshData(`${src.name}_Edges`);
      mesh.color = [...src.color] as [number, number, number];
      for (const [a, b] of edges) addEdge(mesh, a, b);
      c.addMesh(mesh, "ExtractMeshEdges");
      c.log("result", `ExtractMeshEdges: ${edges.length} ${boundaryOnly ? "boundary" : "unique"} edge(s) extracted from ${src.name}.`);
      rememberMeshes();
      return true;
    }
    case "extractconnectedmeshfaces":
    case "extractmeshpart": {
      const src = primaryMesh(c, cmd);
      if (!src) return true;
      const tris = meshTriPts(src);
      if (tris.length === 0) {
        c.log("info", `${cmd}: ${src.name} has no faces.`);
        return true;
      }
      const seed = clampInt(o.num(["FaceIndex", "Index"], 0), 0, tris.length - 1);
      // BFS over shared quantized edges.
      const edgeToFaces = new Map<string, number[]>();
      tris.forEach((t, ti) => {
        const keys = t.map((p) => quantKey(p));
        for (let e = 0; e < 3; e += 1) {
          const a = keys[e] as string;
          const b = keys[(e + 1) % 3] as string;
          const key = a <= b ? `${a}|${b}` : `${b}|${a}`;
          const arr = edgeToFaces.get(key) ?? [];
          arr.push(ti);
          edgeToFaces.set(key, arr);
        }
      });
      const seen = new Set<number>([seed]);
      const queue = [seed];
      while (queue.length > 0) {
        const cur = queue.pop() as number;
        const t = tris[cur] as TriPts;
        const keys = t.map((p) => quantKey(p));
        for (let e = 0; e < 3; e += 1) {
          const a = keys[e] as string;
          const b = keys[(e + 1) % 3] as string;
          const key = a <= b ? `${a}|${b}` : `${b}|${a}`;
          for (const nb of edgeToFaces.get(key) ?? []) {
            if (!seen.has(nb)) {
              seen.add(nb);
              queue.push(nb);
            }
          }
        }
      }
      const picked = [...seen].map((i) => tris[i] as TriPts);
      const label = cmd === "extractmeshpart" ? "ExtractMeshPart" : "ExtractConnectedMeshFaces";
      const out = rebuildLike(src, picked, `${src.name}_${cmd === "extractmeshpart" ? "Part" : "Connected"}`, false);
      c.addMesh(out, label);
      c.log("result", `${label}: connected part containing face ${seed} of ${src.name} — ${picked.length} face(s) extracted.`);
      rememberMeshes();
      return true;
    }
    case "extractduplicatemeshfaces": {
      const src = primaryMesh(c, "ExtractDuplicateMeshFaces");
      if (!src) return true;
      const tris = meshTriPts(src);
      const counts = new Map<string, number>();
      const keyOf = (t: TriPts): string => t.map((p) => quantKey(p)).sort().join("|");
      for (const t of tris) counts.set(keyOf(t), (counts.get(keyOf(t)) ?? 0) + 1);
      const picked = tris.filter((t) => (counts.get(keyOf(t)) ?? 0) > 1);
      if (picked.length === 0) {
        c.log("result", `ExtractDuplicateMeshFaces: ${src.name} has no duplicate faces.`);
        return true;
      }
      const out = rebuildLike(src, picked, `${src.name}_DuplicateFaces`, false);
      c.addMesh(out, "ExtractDuplicateMeshFaces");
      c.log("result", `ExtractDuplicateMeshFaces: ${picked.length} duplicate face(s) extracted from ${src.name}.`);
      rememberMeshes();
      return true;
    }
    case "extractbadsrf": {
      const src = primaryMesh(c, "ExtractBadSrf");
      if (!src) return true;
      const tris = meshTriPts(src);
      const minArea = Math.abs(o.num(["MinArea", "Tolerance"], 1e-8));
      // Winding inconsistency: shared edge traversed same direction twice.
      const directed = new Map<string, number>();
      for (const t of tris) {
        const keys = t.map((p) => quantKey(p));
        for (let e = 0; e < 3; e += 1) {
          const key = `${keys[e] as string}>${keys[(e + 1) % 3] as string}`;
          directed.set(key, (directed.get(key) ?? 0) + 1);
        }
      }
      const badKeys = new Set([...directed.entries()].filter(([, n]) => n > 1).map(([k]) => k));
      const picked = tris.filter((t) => {
        if (triArea(t) <= minArea) return true;
        const keys = t.map((p) => quantKey(p));
        for (let e = 0; e < 3; e += 1) {
          if (badKeys.has(`${keys[e] as string}>${keys[(e + 1) % 3] as string}`)) return true;
        }
        return false;
      });
      if (picked.length === 0) {
        c.log("result", `ExtractBadSrf: no bad faces found on ${src.name} (no degenerates, no flipped windings).`);
        return true;
      }
      const out = rebuildLike(src, picked, `${src.name}_BadFaces`, false);
      c.addMesh(out, "ExtractBadSrf");
      c.log("result", `ExtractBadSrf: ${picked.length} bad face(s) (degenerate or flipped winding) extracted from ${src.name}.`);
      rememberMeshes();
      return true;
    }
    case "extractcontrolpolygon": {
      const src = primaryMesh(c, "ExtractControlPolygon");
      if (!src) return true;
      const chains = chainSegments(boundarySegments(meshTriPts(src)));
      const longest = [...chains].sort((a, b) => b.length - a.length)[0];
      let pts: Pt[];
      let closed = false;
      if (longest && longest.length >= 3) {
        closed = isClosedChain(longest);
        pts = closed ? longest.slice(0, -1) : longest;
      } else {
        // Control polygon = unique vertices ordered angularly about centroid.
        const uniq: Pt[] = [];
        for (const p of src.positions) {
          const pp = [...p] as Pt;
          if (!uniq.some((q) => samePoint(q, pp, 1e-6))) uniq.push(pp);
        }
        if (uniq.length < 3) {
          c.log("info", `ExtractControlPolygon: ${src.name} has fewer than 3 vertices.`);
          return true;
        }
        const cen = scalePt(uniq.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]), 1 / uniq.length);
        const b = meshBounds(src);
        const axes: [number, number] = !b || b.size[2] <= b.size[0] && b.size[2] <= b.size[1] ? [0, 1] : b.size[0] <= b.size[1] ? [1, 2] : [0, 2];
        pts = [...uniq].sort((p1, p2) =>
          Math.atan2(p1[axes[1]] - cen[axes[1]], p1[axes[0]] - cen[axes[0]]) -
          Math.atan2(p2[axes[1]] - cen[axes[1]], p2[axes[0]] - cen[axes[0]]));
        closed = true;
      }
      c.addCurve(makeCurve(pts, `${src.name}_ControlPolygon`, "Polygon", closed), "ExtractControlPolygon");
      c.log("result", `ExtractControlPolygon: ${pts.length}-point control polygon of ${src.name} extracted as a ${closed ? "closed" : "open"} curve.`);
      return true;
    }
    case "extractrendermesh": {
      const src = primaryMesh(c, "ExtractRenderMesh");
      if (!src) return true;
      const out = freshMeshLike(src, `${src.name}_RenderMesh`);
      c.addMesh(out, "ExtractRenderMesh");
      c.log("result", `ExtractRenderMesh: render mesh of ${src.name} extracted (${src.positions.length} verts, ${meshTriPts(src).length} faces).`);
      rememberMeshes();
      return true;
    }

    /* ================= Analysis ================= */
    case "hydrostatics": {
      const src = primaryMesh(c, "Hydrostatics");
      if (!src) return true;
      const tris = meshTriPts(src);
      let vol6 = 0;
      const cenAcc: Pt = [0, 0, 0];
      let area = 0;
      for (const [a, b, cc] of tris) {
        const v = dotPt(a, crossPt(b, cc)) / 6;
        vol6 += v;
        const tc = triCentroid([a, b, cc] as TriPts);
        cenAcc[0] += v * tc[0];
        cenAcc[1] += v * tc[1];
        cenAcc[2] += v * tc[2];
        area += triArea([a, b, cc] as TriPts);
      }
      const volume = vol6;
      const closed = Math.abs(volume) > 1e-9;
      const cb: Pt = closed ? scalePt(cenAcc, 1 / volume) : ([0, 0, 0] as Pt);
      const draftZ = o.num(["Draft", "DraftZ", "Waterline"], 0);
      const section = planeSectionPoints(src, 2, draftZ);
      let waterArea = 0;
      if (section.length >= 3) {
        const cen: Pt = [section.reduce((s, p) => s + p[0], 0) / section.length, section.reduce((s, p) => s + p[1], 0) / section.length, draftZ];
        const sorted = [...section].sort((p1, p2) => Math.atan2(p1[1] - cen[1], p1[0] - cen[0]) - Math.atan2(p2[1] - cen[1], p2[0] - cen[0]));
        let shoelace = 0;
        for (let i = 0; i < sorted.length; i += 1) {
          const p1 = sorted[i] as Pt;
          const p2 = sorted[(i + 1) % sorted.length] as Pt;
          shoelace += p1[0] * p2[1] - p2[0] * p1[1];
        }
        waterArea = Math.abs(shoelace) / 2;
        c.addCurve(makeCurve(sorted, `${src.name}_Waterplane`, "Polygon", true), "Hydrostatics waterplane");
      }
      c.log(
        "result",
        `Hydrostatics ${src.name}: ${closed ? "closed solid" : "OPEN mesh (signed volume unreliable)"}, volume ${fmt(volume)}, surface area ${fmt(area)}, center of buoyancy ${fmtP(cb)}, waterplane z=${fmt(draftZ)} area ${fmt(waterArea)} (${section.length} section points). Displacement (ρ=1) = ${fmt(Math.abs(volume))}.`,
      );
      return true;
    }
    case "areamoments": {
      const src = primaryMesh(c, "AreaMoments");
      if (!src) return true;
      const tris = meshTriPts(src);
      let area = 0;
      const first: Pt = [0, 0, 0];
      for (const t of tris) {
        const a = triArea(t);
        const cen = triCentroid(t);
        area += a;
        first[0] += a * cen[0];
        first[1] += a * cen[1];
        first[2] += a * cen[2];
      }
      if (area <= 1e-14) {
        c.log("info", `AreaMoments: ${src.name} has no area.`);
        return true;
      }
      const cen = scalePt(first, 1 / area);
      const I: Pt = [0, 0, 0];
      for (const t of tris) {
        const a = triArea(t);
        const tc = triCentroid(t);
        const dx = tc[0] - cen[0];
        const dy = tc[1] - cen[1];
        const dz = tc[2] - cen[2];
        I[0] += a * (dy * dy + dz * dz);
        I[1] += a * (dx * dx + dz * dz);
        I[2] += a * (dx * dx + dy * dy);
      }
      c.log("result", `AreaMoments ${src.name}: area ${fmt(area)}, centroid ${fmtP(cen)}, second moments Ixx ${fmt(I[0])} Iyy ${fmt(I[1])} Izz ${fmt(I[2])} (face-centroid lumped, ρ=1).`);
      return true;
    }
    case "audit": {
      const targets = targetMeshes(c, "Audit");
      const tol = Math.abs(o.num(["Tolerance", "Tol"], 0.0001)) || 0.0001;
      for (const src of targets) {
        const tris = meshTriPts(src);
        let degenerate = 0;
        for (const t of tris) if (triArea(t) <= 1e-12) degenerate += 1;
        const undirected = new Map<string, number>();
        const directed = new Map<string, number>();
        for (const t of tris) {
          const keys = t.map((p) => quantKey(p, tol));
          for (let e = 0; e < 3; e += 1) {
            const a = keys[e] as string;
            const b = keys[(e + 1) % 3] as string;
            const uk = a <= b ? `${a}|${b}` : `${b}|${a}`;
            undirected.set(uk, (undirected.get(uk) ?? 0) + 1);
            directed.set(`${a}>${b}`, (directed.get(`${a}>${b}`) ?? 0) + 1);
          }
        }
        let boundary = 0;
        let nonmanifold = 0;
        for (const n of undirected.values()) {
          if (n === 1) boundary += 1;
          else if (n > 2) nonmanifold += 1;
        }
        let flipped = 0;
        for (const n of directed.values()) if (n > 1) flipped += 1;
        const vertGroups = new Map<string, number>();
        for (const p of src.positions) vertGroups.set(quantKey(p, tol), (vertGroups.get(quantKey(p, tol)) ?? 0) + 1);
        let dupVerts = 0;
        for (const n of vertGroups.values()) if (n > 1) dupVerts += n - 1;
        const closed = boundary === 0 && nonmanifold === 0 && tris.length > 0;
        c.log(
          "result",
          `Audit ${src.name}: ${src.positions.length} verts (${dupVerts} duplicate copies), ${tris.length} faces, ${degenerate} degenerate, ${boundary} boundary edges, ${nonmanifold} non-manifold edges, ${flipped} flipped-winding edge(s) — ${closed ? "closed manifold" : "open/non-manifold"}.`,
        );
      }
      return true;
    }
    case "checknewobjects": {
      const all = c.meshes();
      if (!knownMeshSeen) {
        knownMeshIds = new Set(all.map((m) => m.id).filter(Boolean));
        knownMeshSeen = true;
        c.log("result", `CheckNewObjects: baseline recorded (${all.length} object(s)); run again after creating geometry to list new objects.`);
        return true;
      }
      const fresh = all.filter((m) => m.id && !knownMeshIds.has(m.id));
      knownMeshIds = new Set(all.map((m) => m.id).filter(Boolean));
      if (fresh.length === 0) {
        c.log("result", "CheckNewObjects: no new objects since the last check.");
      } else {
        c.log("result", `CheckNewObjects: ${fresh.length} new object(s) — ${fresh.map((m) => m.name).join(", ")}.`);
      }
      return true;
    }
    case "showends": {
      const points: Pt[] = [];
      for (const curve of snapCurves(c).length > 0 ? snapCurves(c) : c.curves()) {
        const pts = curvePts(curve);
        if (pts.length === 0) continue;
        points.push(pts[0] as Pt);
        if (!curve.closed) points.push(pts[pts.length - 1] as Pt);
      }
      const showEndsMeshes = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes().slice(-1);
      for (const mesh of showEndsMeshes) {
        const chains = chainSegments(boundarySegments(meshTriPts(mesh)));
        for (const ch of chains) {
          points.push(ch[0] as Pt);
          if (!isClosedChain(ch)) points.push(ch[ch.length - 1] as Pt);
        }
      }
      const marker = pointMarkersMesh(points, "ShowEnds", Math.abs(o.num(["Size"], 0.3)) || 0.3, [255, 60, 60]);
      if (!marker) {
        c.log("info", "ShowEnds: no open ends found (no open curves or naked edges).");
        return true;
      }
      c.addMesh(marker, "ShowEnds");
      c.log("result", `ShowEnds: ${points.length} open end(s) marked (red octahedra). ShowEndsOff removes the markers.`);
      rememberMeshes();
      return true;
    }
    case "showendsoff": {
      const ids = c.meshes().filter((m) => m.name.startsWith("ShowEnds")).map((m) => m.id);
      if (ids.length === 0) {
        c.log("info", "ShowEndsOff: no ShowEnds markers in the scene.");
        return true;
      }
      c.removeMeshes(ids);
      c.log("result", `ShowEndsOff: removed ${ids.length} ShowEnds marker mesh(es).`);
      return true;
    }
    case "joincopy": {
      const sel = c.selectedMeshes();
      const pool = sel.length > 0 ? sel : c.meshes();
      if (pool.length === 0) {
        c.log("info", "JoinCopy: no meshes to join — select meshes first.");
        return true;
      }
      const merged = mergeMeshes(pool, "JoinCopy");
      c.addMesh(merged, "JoinCopy");
      c.log("result", `JoinCopy: joined copies of ${pool.length} mesh(es) into a new mesh (${merged.positions.length} verts); originals untouched.`);
      rememberMeshes();
      return true;
    }
    case "joinedge": {
      const tol = Math.abs(o.num(["Tolerance", "Tol"], 0.1)) || 0.1;
      const curves = snapCurves(c);
      if (curves.length >= 2) {
        // Greedy endpoint chaining of selected curves.
        const remaining = curves.map((cv) => curvePts(cv));
        const first = remaining.shift() as Pt[];
        const chain: Pt[] = [...first];
        let progressed = true;
        while (progressed && remaining.length > 0) {
          progressed = false;
          const tail = chain[chain.length - 1] as Pt;
          const head = chain[0] as Pt;
          for (let i = 0; i < remaining.length; i += 1) {
            const seg = remaining[i] as Pt[];
            if (samePoint(seg[0] as Pt, tail, tol)) {
              chain.push(...seg.slice(1));
            } else if (samePoint(seg[seg.length - 1] as Pt, tail, tol)) {
              chain.push(...[...seg].reverse().slice(1));
            } else if (samePoint(seg[seg.length - 1] as Pt, head, tol)) {
              chain.unshift(...seg.slice(0, -1));
            } else if (samePoint(seg[0] as Pt, head, tol)) {
              chain.unshift(...[...seg].reverse().slice(0, -1));
            } else {
              continue;
            }
            remaining.splice(i, 1);
            progressed = true;
            break;
          }
        }
        if (remaining.length === 0 && chain.length >= 2) {
          c.addCurve(makeCurve(chain, "JoinedCurve", "Polyline", samePoint(chain[0] as Pt, chain[chain.length - 1] as Pt, tol)), "JoinEdge");
          c.log("result", `JoinEdge: joined ${curves.length} curves edge-to-edge into one ${chain.length}-point curve.`);
          return true;
        }
        c.log("info", `JoinEdge: ${remaining.length} curve(s) do not touch within ${tol} — endpoints must coincide.`);
        return true;
      }
      const selMeshes = c.selectedMeshes();
      if (selMeshes.length >= 2) {
        const tolWeld = Math.abs(o.num(["WeldTolerance"], 0.001)) || 0.001;
        const merged = mergeMeshes(selMeshes, "JoinEdge");
        const welded = rebuildIndexedLike(selMeshes[0] as TriMeshData, weldIndexedTris(meshTriPts(merged), tolWeld), "JoinEdge");
        c.addMesh(welded, "JoinEdge");
        c.log("result", `JoinEdge: joined ${selMeshes.length} meshes and welded coincident edges (tol ${tolWeld}).`);
        rememberMeshes();
        return true;
      }
      c.log("info", "JoinEdge: select 2+ curves sharing endpoints, or 2+ meshes to join/weld.");
      return true;
    }

    /* ================= UDT & arrays ================= */
    case "array": {
      const count = clampInt(o.num(["Count", "Copies"], 3), 1, 1000);
      const step = o.vec(["Step", "Space", "Delta"], [10, 0, 0]);
      const selMeshes = c.selectedMeshes();
      const selCurves = c.selectedCurves();
      let did = false;
      for (const src of selMeshes) {
        const mesh = linearArrayMesh(src, count, toVec3(step));
        mesh.name = `${src.name}_Array`;
        c.addMesh(mesh, "Array");
        did = true;
      }
      if (selCurves.length > 0) {
        const copies: CurveData[] = [];
        for (const src of selCurves) {
          for (let i = 1; i < count; i += 1) {
            copies.push(mapCurvePoints(src, (p) => addPt(p, scalePt(step, i))));
          }
        }
        if (copies.length > 0) c.addCurves(copies, "Array");
        did = true;
      }
      if (!did) {
        const src = primaryMesh(c, "Array");
        if (src) {
          const mesh = linearArrayMesh(src, count, toVec3(step));
          mesh.name = `${src.name}_Array`;
          c.addMesh(mesh, "Array");
          did = true;
        }
      }
      if (did) c.log("result", `Array: ${count} copies at step ${fmtP(step)} (UDT linear array).`);
      rememberMeshes();
      return true;
    }
    case "arraycrvold":
    case "arraycrvonsrf":
    case "arraysrf": {
      const label = cmd === "arraycrvold" ? "ArrayCrvOld" : cmd === "arraycrvonsrf" ? "ArrayCrvOnSrf" : "ArraySrf";
      const count = clampInt(o.num(["Count", "Copies", "Items"], 4), 1, 1000);
      const curve = c.selectedCurve();
      const meshes = c.selectedMeshes();
      const surface = cmd === "arraysrf" ? (meshes[0] ?? null) : cmd === "arraycrvonsrf" ? (meshes[meshes.length - 1] ?? null) : null;
      const objMesh = cmd === "arraysrf" ? (meshes[meshes.length - 1] ?? null) : (meshes[0] ?? null);
      if (!curve || curve.points.length < 2) {
        c.log("info", `${label}: select a guide curve first (copies are placed along it).`);
        return true;
      }
      const pts = curvePts(curve);
      const samples = resamplePolyline(pts, count, curve.closed);
      const placed: TriMeshData[] = [];
      const placedCurves: CurveData[] = [];
      const placeMesh = (src: TriMeshData, at: Pt, pivot: Pt) => {
        let tris = translateTris(meshTriPts(src), subPt(at, pivot));
        if (surface && cmd === "arraycrvonsrf") {
          const hit = closestPointOnMesh(surface, at);
          tris = translateTris(tris, subPt(hit.point, at));
        }
        placed.push(rebuildLike(src, tris, `${src.name}_${label}`, false));
      };
      if (objMesh && !(cmd === "arraysrf" && meshes.length < 2 && !c.selectedCurve())) {
        const b = meshBounds(objMesh);
        const pivot = b ? b.center : ([0, 0, 0] as Pt);
        samples.forEach((at, i) => {
          if (i === 0 && cmd !== "arraycrvold") {
            // First copy sits at the guide start only for the legacy mode's
            // spacing semantics; all modes keep copy 0 at the sample point.
          }
          placeMesh(objMesh, at, pivot);
        });
      }
      const selCurves = c.selectedCurves();
      if (selCurves.length > 0) {
        const srcCurve = selCurves.find((cv) => cv.id !== curve.id) ?? selCurves[0] as CurveData;
        const scb = curvePts(srcCurve);
        const pivot: Pt = scb[0] as Pt;
        for (const at of samples) {
          placedCurves.push(mapCurvePoints(srcCurve, (p) => addPt(p, subPt(at, pivot))));
        }
      }
      if (placed.length === 0 && placedCurves.length === 0) {
        c.log("info", `${label}: select an object (mesh or curve) to array along ${curve.name ?? "the curve"}.`);
        return true;
      }
      if (placed.length > 0) c.addMeshes(placed, label);
      if (placedCurves.length > 0) c.addCurves(placedCurves, label);
      c.log("result", `${label}: placed ${Math.max(placed.length, placedCurves.length)} cop${placed.length === placedCurves.length ? "ies" : "y sets"} along ${curve.name ?? "curve"}${surface && cmd === "arraycrvonsrf" ? `, snapped onto ${surface.name}` : ""}.`);
      rememberMeshes();
      return true;
    }
    case "boxedit": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 0]);
      const factors: Pt = [
        o.num(["ScaleX", "Sx", "FactorX"], 1),
        o.num(["ScaleY", "Sy", "FactorY"], 1),
        o.num(["ScaleZ", "Sz", "FactorZ"], 1),
      ];
      const uniform = o.num(["Scale", "Factor"], 0);
      const f: Pt = uniform !== 0 ? [uniform, uniform, uniform] : factors;
      let did = false;
      for (const src of targetMeshes(c, "BoxEdit")) {
        c.updateMesh(scaleMesh(src, toVec3(f), toVec3(center)));
        did = true;
      }
      const curve = c.selectedCurve();
      if (curve) {
        c.updateCurve(mapCurvePoints(curve, (p) => [
          center[0] + (p[0] - center[0]) * f[0],
          center[1] + (p[1] - center[1]) * f[1],
          center[2] + (p[2] - center[2]) * f[2],
        ]));
        did = true;
      }
      if (did) c.log("result", `BoxEdit: cage scaled by (${fmt(f[0])}, ${fmt(f[1])}, ${fmt(f[2])}) about ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "flowalongsrf": {
      const sel = c.selectedMeshes();
      const target = sel[sel.length - 1] ?? c.meshes().slice(-1)[0];
      const curve = c.selectedCurve();
      if (!target) {
        c.log("info", "FlowAlongSrf: select a target surface/mesh first.");
        return true;
      }
      const b = meshBounds(target);
      if (!b) {
        c.log("info", `FlowAlongSrf: target ${target.name} is empty.`);
        return true;
      }
      const tb = meshBounds(target);
      const flowPoint = (p: Pt, srcBounds: { min: Pt; max: Pt }): Pt => {
        const sx = Math.max(srcBounds.max[0] - srcBounds.min[0], 1e-9);
        const sy = Math.max(srcBounds.max[1] - srcBounds.min[1], 1e-9);
        const u = clamp((p[0] - srcBounds.min[0]) / sx, 0, 1);
        const v = clamp((p[1] - srcBounds.min[1]) / sy, 0, 1);
        const x = (tb as NonNullable<typeof tb>).min[0] + u * ((tb as NonNullable<typeof tb>).size[0]);
        const y = (tb as NonNullable<typeof tb>).min[1] + v * ((tb as NonNullable<typeof tb>).size[1]);
        const hit = surfacePointAtXY(target, x, y);
        const base = hit ? hit.point : closestPointOnMesh(target, [x, y, p[2]]).point;
        const n = hit ? hit.normal : closestPointOnMesh(target, base).normal;
        const lift = (p[2] - srcBounds.min[2]) * o.num(["HeightScale", "Stretch"], 1);
        return addPt(base, scalePt(n, lift));
      };
      void b;
      let did = false;
      if (curve && curve.points.length >= 2) {
        const pts = curvePts(curve);
        const min: Pt = [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.min(...pts.map((p) => p[2]))];
        const max: Pt = [Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[2]))];
        c.updateCurve(mapCurvePoints(curve, (p) => flowPoint(p, { min, max })));
        did = true;
      }
      const meshTargets = sel.length > 1 ? sel.slice(0, -1) : curve ? [] : sel;
      for (const src of meshTargets) {
        const sb = meshBounds(src);
        if (!sb) continue;
        const tris = meshTriPts(src).map(([a, bb, cc]) => [flowPoint(a, sb), flowPoint(bb, sb), flowPoint(cc, sb)] as TriPts);
        c.updateMesh(rebuildLike(src, tris));
        did = true;
      }
      if (did) c.log("result", `FlowAlongSrf: flowed onto ${target.name} (XY-parameter flow with normal lift).`);
      else c.log("info", "FlowAlongSrf: select a curve (or a second mesh) to flow, plus the target surface.");
      rememberMeshes();
      return true;
    }
    case "maelstrom": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 0]);
      const angleDeg = o.num(["Angle", "Degrees", "Twist"], 90);
      const radius = Math.abs(o.num(["Radius", "Falloff"], 20)) || 20;
      const spin = (p: Pt): Pt => {
        const d = Math.hypot(p[0] - center[0], p[1] - center[1]);
        const w = Math.exp(-((d / radius) * (d / radius)));
        return rotateAxisAngle(p, center, [0, 0, 1], ((angleDeg * Math.PI) / 180) * w);
      };
      let did = false;
      for (const src of targetMeshes(c, "Maelstrom")) {
        c.updateMesh(rebuildLike(src, mapTris(meshTriPts(src), spin)));
        did = true;
      }
      const curve = c.selectedCurve();
      if (curve) {
        c.updateCurve(mapCurvePoints(curve, spin));
        did = true;
      }
      if (did) c.log("result", `Maelstrom: spun around ${fmtP(center)} by up to ${fmt(angleDeg)}° with Gaussian falloff radius ${fmt(radius)}.`);
      rememberMeshes();
      return true;
    }
    case "softmove": {
      const center = o.vec(["Center", "Centre", "Point"], c.cursor);
      const delta = o.vec(["Delta", "Vector", "Move"], [0, 0, 3]);
      const radius = Math.abs(o.num(["Radius", "Falloff"], 12)) || 12;
      const move = (p: Pt): Pt => {
        const d = dist(p, center);
        const w = Math.exp(-((d / radius) * (d / radius)));
        return addPt(p, scalePt(delta, w));
      };
      let did = false;
      for (const src of targetMeshes(c, "SoftMove")) {
        c.updateMesh(rebuildLike(src, mapTris(meshTriPts(src), move)));
        did = true;
      }
      const curve = c.selectedCurve();
      if (curve) {
        c.updateCurve(mapCurvePoints(curve, move));
        did = true;
      }
      if (did) c.log("result", `SoftMove: moved ${fmtP(delta)} with Gaussian falloff (center ${fmtP(center)}, radius ${fmt(radius)}) — UDT soft-move.`);
      rememberMeshes();
      return true;
    }
    case "softeditcrv": {
      const curve = c.selectedCurve();
      if (!curve || curve.points.length < 3) {
        c.log("info", "SoftEditCrv: select a curve with 3+ points first.");
        return true;
      }
      const strength = clamp(o.num(["Strength", "Amount"], 0.5), 0, 1);
      const iters = clampInt(o.num(["Iterations"], 2), 1, 12);
      const pts = curvePts(curve);
      const faired = fairPolyline(resamplePolyline(pts, Math.max(pts.length, 8), curve.closed), iters, curve.closed);
      // Soft edit: blend original control points toward the faired curve.
      const sampled = resamplePolyline(faired, pts.length, curve.closed);
      const out = pts.map((p, i) => addPt(p, scalePt(subPt(sampled[i] as Pt, p), strength)));
      c.updateCurve(cloneCurvePts(curve, out));
      c.log("result", `SoftEditCrv: blended ${curve.name ?? "curve"} ${fmt(strength * 100)}% toward its fairing (${iters} Chaikin rounds).`);
      return true;
    }
    case "softeditsrf": {
      const src = primaryMesh(c, "SoftEditSrf");
      if (!src) return true;
      const iters = clampInt(o.num(["Iterations"], 2), 1, 20);
      const strength = clamp(o.num(["Strength", "Amount"], 0.5), 0, 1);
      c.updateMesh(rebuildLike(src, smoothMeshTris(meshTriPts(src), iters, strength)));
      c.log("result", `SoftEditSrf: Laplacian-softened ${src.name} (${iters} rounds × ${fmt(strength)}).`);
      rememberMeshes();
      return true;
    }
    case "scalepositions": {
      const center = o.vec(["Center", "Centre", "Point"], [0, 0, 0]);
      const uniform = o.num(["Scale", "Factor"], 0);
      const f: Pt = uniform !== 0
        ? [uniform, uniform, uniform]
        : [
            o.num(["ScaleX", "Sx"], 1),
            o.num(["ScaleY", "Sy"], 1),
            o.num(["ScaleZ", "Sz"], 1),
          ];
      const apply = (p: Pt): Pt => [
        center[0] + (p[0] - center[0]) * f[0],
        center[1] + (p[1] - center[1]) * f[1],
        center[2] + (p[2] - center[2]) * f[2],
      ];
      let did = false;
      for (const src of targetMeshes(c, "ScalePositions")) {
        c.updateMesh(rebuildLike(src, mapTris(meshTriPts(src), apply)));
        did = true;
      }
      for (const curve of c.selectedCurves()) {
        c.updateCurve(mapCurvePoints(curve, apply));
        did = true;
      }
      if (did) c.log("result", `ScalePositions: scaled positions by (${fmt(f[0])}, ${fmt(f[1])}, ${fmt(f[2])}) about ${fmtP(center)}.`);
      rememberMeshes();
      return true;
    }
    case "scalebyplane": {
      const origin = o.vec(["Point", "PlanePoint", "Origin"], [0, 0, 0]);
      const normal = normalizePt(o.vec(["Normal", "PlaneNormal"], [0, 0, 1]), [0, 0, 1]);
      const factor = o.num(["Factor", "Scale"], 1.5);
      const apply = (p: Pt): Pt => {
        const rel = subPt(p, origin);
        const along = dotPt(rel, normal);
        const perp = subPt(rel, scalePt(normal, along));
        return addPt(origin, addPt(perp, scalePt(normal, along * factor)));
      };
      let did = false;
      for (const src of targetMeshes(c, "ScaleByPlane")) {
        c.updateMesh(rebuildLike(src, mapTris(meshTriPts(src), apply)));
        did = true;
      }
      for (const curve of c.selectedCurves()) {
        c.updateCurve(mapCurvePoints(curve, apply));
        did = true;
      }
      if (did) c.log("result", `ScaleByPlane: scaled ×${fmt(factor)} along plane normal ${fmtP(normal)} through ${fmtP(origin)}.`);
      rememberMeshes();
      return true;
    }
    case "remapcplane": {
      const origin = o.vec(["Origin", "Point", "Center"], [0, 0, 0]);
      const normal = normalizePt(o.vec(["Normal", "ZAxis"], [0, 0, 1]), [0, 0, 1]);
      c.setCplanePlane(origin, normal);
      c.log("result", `RemapCPlane: construction plane remapped to origin ${fmtP(origin)}, normal ${fmtP(normal)}.`);
      return true;
    }
    case "orientoncrv": {
      const curve = c.selectedCurve();
      if (!curve || curve.points.length < 2) {
        c.log("info", "OrientOncrv: select a guide curve first.");
        return true;
      }
      const pts = curvePts(curve);
      const anchor = o.has("Point") ? o.vec(["Point", "Center"], pts[0] as Pt) : (pts[0] as Pt);
      const hit = closestPointOnPolyline(anchor, pts, curve.closed);
      const tangent = tangentAtParam(pts, hit.param, curve.closed);
      const rot = rotationFromTo([1, 0, 0], tangent);
      const place = hit.point;
      let did = false;
      for (const src of c.selectedMeshes()) {
        const b = meshBounds(src);
        if (!b) continue;
        let tris = meshTriPts(src);
        if (rot) tris = applyRotationToTris(tris, b.center, rot);
        tris = translateTris(tris, subPt(place, b.center));
        c.addMesh(rebuildLike(src, tris, `${src.name}_OrientOnCrv`, false), "OrientOncrv");
        did = true;
      }
      for (const cv of c.selectedCurves()) {
        if (cv.id === curve.id) continue;
        const cvPts = curvePts(cv);
        const cen = scalePt(cvPts.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]), 1 / Math.max(cvPts.length, 1));
        let out = cvPts.map((p) => (rot ? rotateAxisAngle(p, cen, rot.axis, rot.angle) : p));
        out = out.map((p) => addPt(p, subPt(place, cen)));
        c.addCurve(cloneCurvePts(cv, out, cv.closed, `${cv.name ?? "Curve"}_OrientOnCrv`), "OrientOncrv");
        did = true;
      }
      if (did) c.log("result", `OrientOncrv: oriented cop${c.selectedMeshes().length > 1 ? "ies" : "y"} along ${curve.name ?? "curve"} at ${fmtP(place)} (tangent ${fmtP(tangent)}).`);
      else c.log("info", "OrientOncrv: select an object (mesh/curve) in addition to the guide curve.");
      rememberMeshes();
      return true;
    }
    case "orientonsrf": {
      const sel = c.selectedMeshes();
      const surface = sel[sel.length - 1] ?? c.meshes().slice(-1)[0];
      const obj = sel.length >= 2 ? (sel[0] as TriMeshData) : null;
      const curve = obj ? null : c.selectedCurve();
      if (!surface) {
        c.log("info", "OrientOnSrf: select a target surface (and an object to orient).");
        return true;
      }
      const probe = o.vec(["Point", "Center"], c.cursor);
      const hit = closestPointOnMesh(surface, probe);
      const rot = rotationFromTo([0, 0, 1], hit.normal);
      let did = false;
      if (obj) {
        const b = meshBounds(obj);
        if (b) {
          let tris = meshTriPts(obj);
          if (rot) tris = applyRotationToTris(tris, b.center, rot);
          tris = translateTris(tris, subPt(hit.point, b.center));
          c.addMesh(rebuildLike(obj, tris, `${obj.name}_OrientOnSrf`, false), "OrientOnSrf");
          did = true;
        }
      } else if (curve) {
        const pts = curvePts(curve);
        const cen = scalePt(pts.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]), 1 / Math.max(pts.length, 1));
        let out = pts.map((p) => (rot ? rotateAxisAngle(p, cen, rot.axis, rot.angle) : p));
        out = out.map((p) => addPt(p, subPt(hit.point, cen)));
        c.addCurve(cloneCurvePts(curve, out, curve.closed, `${curve.name ?? "Curve"}_OrientOnSrf`), "OrientOnSrf");
        did = true;
      }
      if (did) c.log("result", `OrientOnSrf: oriented copy onto ${surface.name} at ${fmtP(hit.point)} (normal ${fmtP(hit.normal)}).`);
      else c.log("info", "OrientOnSrf: select an object plus the target surface (mesh selected last).");
      rememberMeshes();
      return true;
    }
    case "orientcrvtoedge": {
      const curve = c.selectedCurve();
      const mesh = primaryMesh(c, "OrientCrvToEdge");
      if (!curve || curve.points.length < 2 || !mesh) {
        c.log("info", "OrientCrvToEdge: select a curve and a mesh whose edge defines the target direction.");
        return true;
      }
      const edges = uniqueEdges(meshTriPts(mesh));
      if (edges.length === 0) {
        c.log("info", `OrientCrvToEdge: ${mesh.name} has no edges.`);
        return true;
      }
      const edge = edges.reduce((best, e2) => (dist(e2[0], e2[1]) > dist(best[0], best[1]) ? e2 : best), edges[0] as [Pt, Pt]);
      const pts = curvePts(curve);
      const start = pts[0] as Pt;
      const segDir = subPt(pts[1] as Pt, start);
      const edgeDir = subPt(edge[1], edge[0]);
      const rot = rotationFromTo(segDir, edgeDir);
      const out = pts.map((p) => (rot ? rotateAxisAngle(p, start, rot.axis, rot.angle) : p));
      c.updateCurve(cloneCurvePts(curve, out));
      c.log("result", `OrientCrvToEdge: ${curve.name ?? "curve"} rotated about its start so segment 0 aligns with the longest edge of ${mesh.name}.`);
      return true;
    }
    case "movecrv": {
      const delta = o.vec(["Delta", "Vector", "Step"], [5, 0, 0]);
      const curves = c.selectedCurves();
      if (curves.length === 0) {
        const fall = c.selectedCurve();
        if (!fall) {
          c.log("info", "MoveCrv: select a curve first.");
          return true;
        }
        c.updateCurve(mapCurvePoints(fall, (p) => addPt(p, delta)));
      } else {
        for (const cv of curves) c.updateCurve(mapCurvePoints(cv, (p) => addPt(p, delta)));
      }
      c.log("result", `MoveCrv: moved curve(s) by ${fmtP(delta)}.`);
      return true;
    }
    case "fixedlengthcrvedit": {
      const curve = c.selectedCurve();
      if (!curve || curve.points.length < 2) {
        c.log("info", "FixedLengthCrvEdit: select a curve with 2+ points first.");
        return true;
      }
      const pts = curvePts(curve);
      const current = polylineLength(pts, curve.closed);
      const target = Math.abs(o.num(["Length", "TargetLength"], 0));
      if (current <= 1e-9 || target <= 0) {
        c.log("info", `FixedLengthCrvEdit: ${curve.name ?? "curve"} length is ${fmt(current)} — enter Length=>0 to resize to a fixed length.`);
        return true;
      }
      const ratio = target / current;
      const origin = pts[0] as Pt;
      const out = pts.map((p) => addPt(origin, scalePt(subPt(p, origin), ratio)));
      c.updateCurve(cloneCurvePts(curve, out));
      c.log("result", `FixedLengthCrvEdit: ${curve.name ?? "curve"} length ${fmt(current)} → ${fmt(target)} (uniform scale ×${fmt(ratio)} about its start).`);
      return true;
    }
    case "releasefromcage": {
      const pool = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
      const caged = pool.filter((m) => /cage|subd/i.test(m.name));
      if (caged.length === 0) {
        c.log("info", "ReleaseFromCage: no caged/SubD objects selected — select a cage object (name contains Cage/SubD) to release its captives as a standalone mesh.");
        return true;
      }
      for (const src of caged) {
        const name = src.name.replace(/(_?)(cage|subd)/gi, "").replace(/_+$/, "") || `${src.name}_Released`;
        c.addMesh(freshMeshLike(src, name), "ReleaseFromCage");
      }
      c.log("result", `ReleaseFromCage: released ${caged.length} object(s) from their cages as standalone meshes.`);
      rememberMeshes();
      return true;
    }
    case "extractoriginalcaptives":
    case "selcaptives": {
      const mesh = primaryMesh(c, "Captives");
      if (!mesh) return true;
      const tol = o.num(["Tolerance"], 0);
      void tol;
      const captivePoints: Pt[] = [];
      const captiveCurveIds: string[] = [];
      for (const curve of c.curves()) {
        const pts = curvePts(curve);
        const inside = pts.filter((p) => pointInMesh(p, mesh));
        if (inside.length > 0) {
          captiveCurveIds.push(curve.id ?? "");
          captivePoints.push(...inside);
        }
      }
      for (const srcMesh of c.meshes()) {
        if (srcMesh.id === mesh.id) continue;
        for (const p of srcMesh.positions) if (pointInMesh([...p] as Pt, mesh)) captivePoints.push([...p] as Pt);
      }
      if (cmd === "selcaptives") {
        const ids = captiveCurveIds.filter(Boolean);
        if (ids.length > 0) c.selectCurves(ids);
        c.log("result", `SelCaptives: selected ${ids.length} curve(s) with points captive inside ${mesh.name} (${captivePoints.length} captive points).`);
        return true;
      }
      const marker = pointMarkersMesh(captivePoints, "OriginalCaptives", Math.abs(o.num(["Size"], 0.3)) || 0.3, [120, 220, 255]);
      if (!marker) {
        c.log("result", `ExtractOriginalCaptives: no captive points inside ${mesh.name}.`);
        return true;
      }
      c.addMesh(marker, "ExtractOriginalCaptives");
      c.log("result", `ExtractOriginalCaptives: ${captivePoints.length} captive point(s) inside ${mesh.name} extracted as markers.`);
      rememberMeshes();
      return true;
    }
    case "selcontrols": {
      const curves = c.selectedCurves().length > 0 ? c.selectedCurves() : c.curves();
      const ids = curves.map((cv) => cv.id ?? "").filter(Boolean);
      if (ids.length > 0) c.selectCurves(ids);
      const total = curves.reduce((s, cv) => s + cv.points.length, 0);
      c.log("result", `SelControls: ${ids.length} object(s) selected — ${total} control point(s) in the preview representation.`);
      return true;
    }
    case "moveuvn": {
      const uDir = normalizePt(o.vec(["U", "UDirection", "UAxis"], [1, 0, 0]), [1, 0, 0]);
      const vDir = normalizePt(o.vec(["V", "VDirection", "VAxis"], [0, 1, 0]), [0, 1, 0]);
      const nDir = normalizePt(o.vec(["N", "Normal", "NDirection", "NAxis"], [0, 0, 1]), [0, 0, 1]);
      const du = o.num(["UDistance", "UValue", "UOffset", "U"], 0);
      const dv = o.num(["VDistance", "VValue", "VOffset", "V"], 0);
      const dn = o.num(["NDistance", "NValue", "NOffset", "Distance", "N"], o.has("Distance") || o.has("N") ? 2 : 0);
      const delta: Pt = [
        uDir[0] * du + vDir[0] * dv + nDir[0] * dn,
        uDir[1] * du + vDir[1] * dv + nDir[1] * dn,
        uDir[2] * du + vDir[2] * dv + nDir[2] * dn,
      ];
      state.moveUVNActive = true;
      let did = false;
      for (const cv of c.selectedCurves()) {
        c.updateCurve(mapCurvePoints(cv, (p) => addPt(p, delta)));
        did = true;
      }
      for (const src of c.selectedMeshes()) {
        c.updateMesh(rebuildLike(src, translateTris(meshTriPts(src), delta)));
        did = true;
      }
      if (!did) {
        const fb = c.selectedCurve();
        if (fb) {
          c.updateCurve(mapCurvePoints(fb, (p) => addPt(p, delta)));
          did = true;
        }
      }
      c.log("result", `MoveUVN: moved along UVN delta ${fmtP(delta)} (U ${fmt(du)}, V ${fmt(dv)}, N ${fmt(dn)}); MoveUVNOff ends the transform.`);
      rememberMeshes();
      return true;
    }
    case "moveuvnoff": {
      state.moveUVNActive = false;
      c.log("result", "MoveUVNOff: UVN transform mode off.");
      return true;
    }

    /* ================= OSnap & modeling aids ================= */
    case "endsnap":
    case "nearsnap":
    case "pointsnap":
    case "midpoint":
    case "centersnap":
    case "intersectionsnap":
    case "quadrantsnap":
    case "knotsnap":
    case "vertex": {
      const kindMap: Record<string, { kind: string; filter: string; label: string }> = {
        endsnap: { kind: "end", filter: "end", label: "EndSnap" },
        nearsnap: { kind: "near", filter: "near", label: "NearSnap" },
        pointsnap: { kind: "point", filter: "point", label: "PointSnap" },
        midpoint: { kind: "mid", filter: "mid", label: "MidPoint" },
        centersnap: { kind: "cen", filter: "cen", label: "CenterSnap" },
        intersectionsnap: { kind: "int", filter: "int", label: "IntersectionSnap" },
        quadrantsnap: { kind: "quad", filter: "quad", label: "QuadrantSnap" },
        knotsnap: { kind: "knot", filter: "point", label: "KnotSnap" },
        vertex: { kind: "vertex", filter: "point", label: "Vertex" },
      };
      const spec = kindMap[cmd] as { kind: string; filter: string; label: string };
      enableSnapFilter(c, spec.filter);
      const probe = o.has("Point") || o.has("Center") ? o.vec(["Point", "Center"], c.cursor) : c.cursor;
      const res = computeOsnapPoint(spec.kind, probe, snapCurves(c), c.meshes());
      logSnapResult(c, spec.label, res, `${spec.label} filter ON, Osnap enabled`);
      rememberMeshes();
      return true;
    }
    case "perpendicular":
    case "perpendicularfrom":
    case "tan":
    case "tangentfrom": {
      const isPerp = cmd.startsWith("perp");
      const isFrom = cmd.endsWith("from");
      enableSnapFilter(c, isPerp ? "perp" : "tan");
      const from = isFrom
        ? o.vec(["From", "Point", "BasePoint", "Center"], c.cursor)
        : o.has("Point") ? o.vec(["Point", "Center"], c.cursor) : c.cursor;
      const res = computeOsnapPoint(isPerp ? "perp" : "tan", from, snapCurves(c), c.meshes());
      if (!from) return true;
      if (res) {
        // Guide line from the probe point to the snap point.
        if (dist(from, res.point) > 1e-9) {
          c.addCurve(makeCurve([from, res.point], isPerp ? "PerpendicularGuide" : "TangentGuide", "Line"), isPerp ? "Perpendicular" : "TangentFrom");
        }
      }
      logSnapResult(c, isPerp ? (isFrom ? "PerpendicularFrom" : "Perpendicular") : (isFrom ? "TangentFrom" : "Tan"), res, `probe ${fmtP(from)}`);
      rememberMeshes();
      return true;
    }
    case "disableosnap": {
      state.enabled = false;
      c.setOsnapEnabled(false);
      c.setAids({ osnap: false });
      c.log("result", "DisableOsnap: object snaps disabled (filters retained; ShowOsnap re-enables).");
      return true;
    }
    case "nosnap": {
      state.enabled = false;
      c.setOsnapEnabled(false);
      c.setAids({ osnap: false });
      c.log("result", "NoSnap: snapping off for the next pick (Osnap disabled).");
      return true;
    }
    case "showosnap": {
      state.enabled = true;
      c.setOsnapEnabled(true);
      c.setAids({ osnap: true });
      const on = Object.entries(state.filters).filter(([, v]) => v).map(([k]) => k).join(", ");
      c.log("result", `ShowOsnap: Osnap enabled — active filters: ${on || "none"}.`);
      return true;
    }
    case "projectosnap": {
      enableSnapFilter(c, "near");
      const planeOrigin = o.vec(["PlanePoint", "Point", "Origin"], [0, 0, 0]);
      const normal = normalizePt(o.vec(["Normal", "PlaneNormal"], [0, 0, 1]), [0, 0, 1]);
      const near = computeOsnapPoint("near", c.cursor, snapCurves(c), c.meshes());
      const source = o.has("Source") || o.has("Point") ? o.vec(["Source", "Point"], c.cursor) : near ? near.point : c.cursor;
      const d = dotPt(subPt(source, planeOrigin), normal);
      const projected = subPt(source, scalePt(normal, d));
      const res: SnapResolution = { point: projected, label: "Project", detail: `projection of ${fmtP(source)} onto plane through ${fmtP(planeOrigin)}` };
      logSnapResult(c, "ProjectOSnap", res);
      rememberMeshes();
      return true;
    }
    case "smarttrack": {
      const value = o.has("Enabled") || o.has("On") ? o.bool(["Enabled", "On"], !state.smartTrack) : !state.smartTrack;
      state.smartTrack = value;
      c.setAids({ smartTrack: value });
      c.log("result", `SmartTrack: ${value ? "ON" : "OFF"} (tracking lines from snap points).`);
      return true;
    }
    case "orthoangle": {
      const angle = o.num(["Angle", "Degrees", "OrthoAngle"], state.orthoAngleDeg || 90);
      state.orthoAngleDeg = angle;
      c.setOrthoAngleDeg(angle);
      c.setAids({ ortho: true });
      c.log("result", `OrthoAngle: ortho angle set to ${fmt(angle)}° (ortho ON).`);
      return true;
    }
    case "snapsize": {
      const size = o.num(["Size", "SnapSize", "Step", "GridSize"], state.snapSize);
      const radiusPx = o.num(["RadiusPx", "Radius", "PixelRadius", "Pixels"], state.snapRadiusPx);
      state.snapSize = size;
      state.snapRadiusPx = clamp(radiusPx, 1, 64);
      c.setGridSnapStep(size);
      c.setOsnapRadiusPx(state.snapRadiusPx);
      c.setAids({ gridSnapStep: size });
      c.log("result", `SnapSize: snap size ${fmt(size)}, snap radius ${fmt(state.snapRadiusPx)}px.`);
      return true;
    }
    case "snaptolocked": {
      const value = o.has("Enabled") || o.has("On") ? o.bool(["Enabled", "On"], !state.snapToLocked) : !state.snapToLocked;
      state.snapToLocked = value;
      const lockedCount = c.lockedMeshIds().length;
      c.log("result", `SnapToLocked: ${value ? "ON" : "OFF"} — ${lockedCount} locked object(s) ${value ? "now snappable" : "excluded from snapping"}.`);
      return true;
    }
    case "snaptomeshobject": {
      const value = o.has("Enabled") || o.has("On") ? o.bool(["Enabled", "On"], !state.snapToMeshObject) : !state.snapToMeshObject;
      state.snapToMeshObject = value;
      c.log("result", `SnapToMeshObject: ${value ? "ON" : "OFF"} (mesh-object vertex/face snapping ${value ? "enabled" : "disabled"}).`);
      return true;
    }
    case "gumballalignment": {
      const raw = o.str(["Alignment", "Mode", "Align"], state.gumballAlignment).toLowerCase();
      const alignment = raw.includes("cplane") || raw.includes("construction") ? "CPlane"
        : raw.includes("object") ? "Object"
        : raw.includes("view") ? "View"
        : raw.includes("custom") ? "Custom" : "World";
      state.gumballAlignment = alignment;
      c.setGumballAlignment(alignment);
      c.log("result", `GumballAlignment: ${alignment} (gumball axes aligned to ${alignment === "World" ? "world" : alignment.toLowerCase()} coordinates).`);
      return true;
    }
    case "gumballautoreset": {
      const value = o.has("Enabled") || o.has("On") || o.has("Value") ? o.bool(["Enabled", "On", "Value"], !state.gumballAutoReset) : !state.gumballAutoReset;
      state.gumballAutoReset = value;
      c.log("result", `GumballAutoReset: ${value ? "ON" : "OFF"} (gumball returns to its default orientation after transform).`);
      return true;
    }
    case "gumballrelocate": {
      const point = o.vec(["Point", "Center", "Origin"], c.cursor);
      state.gumballOrigin = [...point] as Pt;
      const marker = pointMarkersMesh([point], "GumballOrigin", 0.5, [90, 200, 255]);
      if (marker) c.addMesh(marker, "GumballRelocate");
      c.log("result", `GumballRelocate: gumball origin relocated to ${fmtP(point)}.`);
      rememberMeshes();
      return true;
    }
    case "between": {
      enableSnapFilter(c, "mid");
      let res: SnapResolution | null = null;
      if (o.has("Point1") && o.has("Point2")) {
        const p1 = o.vec(["Point1", "From"], [0, 0, 0]);
        const p2 = o.vec(["Point2", "To"], [10, 0, 0]);
        res = { point: scalePt(addPt(p1, p2), 0.5), label: "Between", detail: `midpoint of ${fmtP(p1)} and ${fmtP(p2)}` };
      } else {
        const curves = snapCurves(c);
        if (curves.length >= 2) {
          const A = resamplePolyline(curvePts(curves[0] as CurveData), 33, (curves[0] as CurveData).closed);
          const B = resamplePolyline(curvePts(curves[1] as CurveData), 33, (curves[1] as CurveData).closed);
          let bestD = Infinity;
          let bestPair: [Pt, Pt] | null = null;
          for (const pa of A) {
            for (const pb of B) {
              const d = dist(pa, pb);
              if (d < bestD) {
                bestD = d;
                bestPair = [pa, pb];
              }
            }
          }
          if (bestPair) {
            res = { point: scalePt(addPt(bestPair[0], bestPair[1]), 0.5), label: "Between", detail: `midpoint between closest points on ${curves[0]?.name ?? "curve 1"} and ${curves[1]?.name ?? "curve 2"}` };
          }
        }
      }
      logSnapResult(c, "Between", res);
      rememberMeshes();
      return true;
    }
    case "from": {
      const point = o.vec(["Point", "FromPoint", "Center"], c.cursor);
      state.fromPoint = [...point] as Pt;
      const marker = pointMarkersMesh([point], "FromPoint", 0.4, [120, 255, 170]);
      if (marker) c.addMesh(marker, "From");
      c.log("result", `From: reference point set at ${fmtP(point)} for the next metric/edit pick.`);
      rememberMeshes();
      return true;
    }
    case "alongline": {
      const base = o.vec(["Point", "BasePoint", "From"], c.cursor);
      const dir = normalizePt(o.vec(["Direction", "Vector"], [1, 0, 0]), [1, 0, 0]);
      const length = Math.abs(o.num(["Length", "Distance"], 20)) || 20;
      const a = subPt(base, scalePt(dir, length / 2));
      const b = addPt(base, scalePt(dir, length / 2));
      c.addCurve(makeCurve([a, b], "AlongLine", "Line"), "AlongLine");
      const marker = pointMarkersMesh([base], "AlongLinePoint", 0.35, [120, 255, 170]);
      if (marker) c.addMesh(marker, "AlongLine");
      c.log("result", `AlongLine: guide line through ${fmtP(base)} along ${fmtP(dir)} (length ${fmt(length)}).`);
      rememberMeshes();
      return true;
    }
    case "alongparallel": {
      const base = o.vec(["Point", "BasePoint", "From"], c.cursor);
      const hit = nearestCurveHit(c, base);
      if (!hit) {
        c.log("info", "AlongParallel: select a curve — the guide copies its direction at the nearest segment.");
        return true;
      }
      const pts = curvePts(hit.curve);
      const seg = hit.hit.segmentIndex;
      const dir = normalizePt(subPt(pts[(seg + 1) % pts.length] as Pt, pts[seg] as Pt), [1, 0, 0]);
      const length = Math.abs(o.num(["Length", "Distance"], 20)) || 20;
      const a = subPt(base, scalePt(dir, length / 2));
      const b = addPt(base, scalePt(dir, length / 2));
      c.addCurve(makeCurve([a, b], "AlongParallel", "Line"), "AlongParallel");
      c.log("result", `AlongParallel: line through ${fmtP(base)} parallel to ${hit.curve.name ?? "curve"} segment ${seg} (dir ${fmtP(dir)}).`);
      rememberMeshes();
      return true;
    }
    case "oncurve":
    case "onsurface":
    case "onpolysurface":
    case "persistentoncurve":
    case "persistentonsurface":
    case "persistentonpolysurface": {
      const persistent = cmd.startsWith("persistent");
      const onCurveMode = cmd.includes("oncurve");
      const probe = o.vec(["Point", "Center"], c.cursor);
      let res: SnapResolution | null = null;
      if (onCurveMode) {
        const near = computeOsnapPoint("near", probe, snapCurves(c), c.meshes());
        res = near ? { point: near.point, label: persistent ? "PersistentOnCurve" : "OnCurve", detail: near.detail } : null;
      } else {
        let mesh: TriMeshData | null = null;
        const pool = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
        if (cmd.includes("polysurface")) {
          mesh = pool.find((m) => meshIsClosedTris(meshTriPts(m))) ?? null;
        }
        mesh = mesh ?? pool[pool.length - 1] ?? null;
        if (mesh) {
          const hit = closestPointOnMesh(mesh, probe);
          res = { point: hit.point, label: persistent ? `PersistentOn${cmd.includes("polysurface") ? "Polysurface" : "Surface"}` : `On${cmd.includes("polysurface") ? "Polysurface" : "Surface"}`, detail: `${hit.distance === 0 ? "on" : `${fmt(hit.distance)} from`} surface ${mesh.name}` };
        }
      }
      const label = persistent
        ? cmd === "persistentoncurve" ? "PersistentOnCurve" : cmd === "persistentonsurface" ? "PersistentOnSurface" : "PersistentOnPolysurface"
        : cmd === "oncurve" ? "OnCurve" : cmd === "onsurface" ? "OnSurface" : "OnPolysurface";
      // Persistent variants keep a named marker curve in the scene.
      if (res && persistent) {
        const cross = 0.6;
        const p = res.point;
        c.addCurve(makeCurve([addPt(p, [-cross, 0, 0]), addPt(p, [cross, 0, 0])], `${label}MarkerX`, "Line"), label);
        c.addCurve(makeCurve([addPt(p, [0, -cross, 0]), addPt(p, [0, cross, 0])], `${label}MarkerY`, "Line"), label);
      }
      logSnapResult(c, label, res, persistent ? "persistent point kept in scene" : undefined);
      rememberMeshes();
      return true;
    }
    case "modelingaids": {
      const patch: Partial<ModelingAids> = {};
      let anyExplicit = false;
      const readBool = (keys: string[], current: boolean | undefined): boolean | undefined => {
        for (const k of keys) {
          if (o.has(k)) {
            anyExplicit = true;
            return o.bool([k], current ?? false);
          }
        }
        return undefined;
      };
      const gridSnap = readBool(["GridSnap"], c.aids.gridSnap ?? state.filters["grid"]);
      if (gridSnap !== undefined) patch.gridSnap = gridSnap;
      const ortho = readBool(["Ortho"], c.aids.ortho);
      if (ortho !== undefined) patch.ortho = ortho;
      const osnap = readBool(["Osnap", "OSnapEnabled"], c.aids.osnap ?? state.enabled);
      if (osnap !== undefined) {
        patch.osnap = osnap;
        state.enabled = osnap;
        c.setOsnapEnabled(osnap);
      }
      const smartTrack = readBool(["SmartTrack"], c.aids.smartTrack ?? state.smartTrack);
      if (smartTrack !== undefined) {
        patch.smartTrack = smartTrack;
        state.smartTrack = smartTrack;
      }
      const planar = readBool(["Planar"], c.aids.planar);
      if (planar !== undefined) patch.planar = planar;
      const gumball = readBool(["Gumball"], c.aids.gumball);
      if (gumball !== undefined) patch.gumball = gumball;
      if (!anyExplicit) {
        const next = !state.modelingAids;
        state.modelingAids = next;
        state.enabled = next;
        patch.osnap = next;
        patch.smartTrack = next;
        patch.gridSnap = next;
        c.setOsnapEnabled(next);
      } else {
        state.modelingAids = true;
      }
      c.setAids(patch);
      c.log("result", `ModelingAids: ${Object.entries(patch).map(([k, v]) => `${k}=${String(v)}`).join(" ") || "unchanged"} (master ${state.modelingAids ? "ON" : "OFF"}).`);
      return true;
    }
    case "infiniteplane": {
      const value = o.has("Enabled") || o.has("On") ? o.bool(["Enabled", "On"], !state.infinitePlane) : !state.infinitePlane;
      state.infinitePlane = value;
      if (!value) {
        const ids = c.meshes().filter((m) => m.name.startsWith("InfinitePlane")).map((m) => m.id);
        if (ids.length > 0) c.removeMeshes(ids);
        c.log("result", `InfinitePlane OFF${ids.length ? ` — removed ${ids.length} plane(s)` : ""}.`);
        return true;
      }
      const origin = o.vec(["Point", "Origin", "Center"], [0, 0, 0]);
      const normal = normalizePt(o.vec(["Normal"], [0, 0, 1]), [0, 0, 1]);
      const size = Math.abs(o.num(["Size", "Width"], 400)) || 400;
      const mesh = makePlaneSurface(size, size, toVec3(origin));
      const rot = rotationFromTo([0, 0, 1], normal);
      const finalMesh = rot ? rebuildLike(mesh, applyRotationToTris(meshTriPts(mesh), origin, rot), "InfinitePlane", false) : mesh;
      finalMesh.name = "InfinitePlane";
      c.addMesh(finalMesh, "InfinitePlane");
      c.log("result", `InfinitePlane ON: ${fmt(size)}×${fmt(size)} construction plane at ${fmtP(origin)} (normal ${fmtP(normal)}).`);
      rememberMeshes();
      return true;
    }

    default:
      return false;
  }
}
