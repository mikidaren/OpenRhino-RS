/*
 * Small numeric / vector / plane / clone helpers for the browser-preview
 * geometry fallback. Extracted verbatim from `apps/desktop/src/api/bridge.ts`
 * (Sprint 6 modularization); behaviour is unchanged.
 */
import type { CurveData, Plane, TriMeshData, Vec3 } from "../../types/blueprint";

export function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function finiteOr(value: number, fallback: number): number {
  return Number.isFinite(value) ? value : fallback;
}

export function positiveOr(value: number, fallback: number): number {
  const v = finiteOr(value, fallback);
  return v > 0 ? v : fallback;
}

export function clampInt(value: number, min: number, max: number): number {
  const v = Math.trunc(finiteOr(value, min));
  return Math.min(max, Math.max(min, v));
}

export function emptyCurveData(): CurveData {
  return { points: [], closed: false, kind: "Polyline" };
}

export function emptyMeshData(name = ""): TriMeshData {
  return {
    id: "",
    name,
    layer: "Default",
    color: [190, 195, 205],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };
}

/* ===================================================================== */
/* Vector helpers (tuples internally, Vec3 objects at the boundary)       */
/* ===================================================================== */

export type Pt = [number, number, number];

export const toPt = (v: Vec3): Pt => [v.x, v.y, v.z];
export const toVec3 = (p: Pt): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
export const copyPt = (p: Pt): Pt => [p[0], p[1], p[2]];
export const addPt = (a: Pt, b: Pt): Pt => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const subPt = (a: Pt, b: Pt): Pt => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const scalePt = (a: Pt, s: number): Pt => [a[0] * s, a[1] * s, a[2] * s];
export const dotPt = (a: Pt, b: Pt): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const crossPt = (a: Pt, b: Pt): Pt => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
export function lengthPt(a: Pt): number {
  return Math.hypot(a[0], a[1], a[2]);
}
export function normalizePt(a: Pt, fallback: Pt = [0, 0, 1]): Pt {
  const len = lengthPt(a);
  if (!Number.isFinite(len) || len < 1e-12) return copyPt(fallback);
  return [a[0] / len, a[1] / len, a[2] / len];
}
export function centroidPt(points: Pt[]): Pt {
  if (points.length === 0) return [0, 0, 0];
  const sum = points.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]);
  return scalePt(sum, 1 / points.length);
}
export function rotateZPt(p: Pt, center: Pt, angleRad: number): Pt {
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const dx = p[0] - center[0];
  const dy = p[1] - center[1];
  return [center[0] + dx * cos - dy * sin, center[1] + dx * sin + dy * cos, p[2]];
}
export function rotateZVector(p: Pt, angleRad: number): Pt {
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  return [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]];
}

export function planeFromOriginNormal(origin: Vec3, normal: Vec3): Plane {
  const n = normalizePt(toPt(normal), [0, 0, 1]);
  const helper: Pt = Math.abs(n[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  const xAxis = normalizePt(crossPt(helper, n), [1, 0, 0]);
  const yAxis = normalizePt(crossPt(n, xAxis), [0, 1, 0]);
  return {
    origin: { ...origin },
    x_axis: toVec3(xAxis),
    y_axis: toVec3(yAxis),
    normal: toVec3(n),
  };
}

export function cloneMesh(mesh: TriMeshData): TriMeshData {
  const cloned: TriMeshData = {
    id: mesh.id,
    name: mesh.name,
    layer: mesh.layer,
    color: [mesh.color[0], mesh.color[1], mesh.color[2]],
    positions: mesh.positions.map(copyPt),
    normals: mesh.normals.map(copyPt),
    indices: [...mesh.indices],
    edges: mesh.edges.map(copyPt),
  };
  // Preserve authored material / scientific-colour fields (PBR + heatmap):
  // a clone that dropped vertexColors/heatmapMeta silently broke every
  // heatmap mesh routed through set_color / pbr / output.viewport.
  if (mesh.previewPointCount !== undefined) cloned.previewPointCount=mesh.previewPointCount;
  if (mesh.opacity !== undefined) cloned.opacity = mesh.opacity;
  if (mesh.roughness !== undefined) cloned.roughness = mesh.roughness;
  if (mesh.metalness !== undefined) cloned.metalness = mesh.metalness;
  if (mesh.vertexColors !== undefined) cloned.vertexColors = mesh.vertexColors.map(copyPt);
  if (mesh.heatmapMeta !== undefined) cloned.heatmapMeta = { ...mesh.heatmapMeta };
  return cloned;
}

export function cloneCurve(curve: CurveData): CurveData {
  const cloned: CurveData = {
    points: curve.points.map((p) => ({ x: p.x, y: p.y, z: p.z })),
    closed: curve.closed,
    kind: curve.kind,
  };
  if (curve.id !== undefined) cloned.id = curve.id;
  if (curve.name !== undefined) cloned.name = curve.name;
  if (curve.layer !== undefined) cloned.layer = curve.layer;
  if (curve.color !== undefined) cloned.color = [...curve.color] as [number, number, number];
  return cloned;
}
