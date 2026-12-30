import type { RhinoOptionsState } from "../types/blueprint";

/* ===================================================================== */
/* Construction plane (CPlane) math                                       */
/*                                                                       */
/* A CPlane is an oriented plane: origin + X axis + Y axis. The Z axis is  */
/* the cross product X × Y and is what the viewport grid, cursor picking  */
/* and camera views are aligned to.                                       */
/* ===================================================================== */

export type CPlanePt = [number, number, number];

export interface CPlaneState {
  /** Display name (e.g. "World Top", "3-Point", a named CPlane). */
  name: string;
  origin: CPlanePt;
  xAxis: CPlanePt;
  yAxis: CPlanePt;
}

export const WORLD_TOP_CPLANE: CPlaneState = {
  name: "World Top",
  origin: [0, 0, 0],
  xAxis: [1, 0, 0],
  yAxis: [0, 1, 0],
};

export const WORLD_FRONT_CPLANE: CPlaneState = {
  name: "World Front",
  origin: [0, 0, 0],
  xAxis: [1, 0, 0],
  yAxis: [0, 0, 1],
};

export const WORLD_RIGHT_CPLANE: CPlaneState = {
  name: "World Right",
  origin: [0, 0, 0],
  xAxis: [0, 1, 0],
  yAxis: [0, 0, 1],
};

/** Default orthogonal views use their visible plane; explicitly changed
 * planes retain their chart, even when the change is sub-micrometre. */
export function isDefaultWorldTopCPlane(raw:CPlaneState):boolean {
  if(!raw||typeof raw!=="object")return false;
  return (["origin","xAxis","yAxis"] as const).every(key=>{
    const v=raw[key];
    if(!Array.isArray(v)||v.length!==3)return false;
    return v.every((n,i)=>Number.isFinite(n)&&n===WORLD_TOP_CPLANE[key][i]);
  });
}
export function effectiveCPlaneForPane(raw:CPlaneState,preset?:import("../types/blueprint").CameraPreset):CPlaneState {
  if(!isDefaultWorldTopCPlane(raw))return raw;
  if(preset==="front"||preset==="back")return WORLD_FRONT_CPLANE;
  if(preset==="right"||preset==="left")return WORLD_RIGHT_CPLANE;
  return raw;
}

export function dotPt(a: CPlanePt, b: CPlanePt): number {
  const ax = Array.isArray(a) && Number.isFinite(a[0]) ? a[0] : 0;
  const ay = Array.isArray(a) && Number.isFinite(a[1]) ? a[1] : 0;
  const az = Array.isArray(a) && Number.isFinite(a[2]) ? a[2] : 0;
  const bx = Array.isArray(b) && Number.isFinite(b[0]) ? b[0] : 0;
  const by = Array.isArray(b) && Number.isFinite(b[1]) ? b[1] : 0;
  const bz = Array.isArray(b) && Number.isFinite(b[2]) ? b[2] : 0;
  const r = ax * bx + ay * by + az * bz;
  return Number.isFinite(r) ? r : 0;
}

export function crossPt(a: CPlanePt, b: CPlanePt): CPlanePt {
  const ax = Array.isArray(a) && Number.isFinite(a[0]) ? a[0] : 0;
  const ay = Array.isArray(a) && Number.isFinite(a[1]) ? a[1] : 0;
  const az = Array.isArray(a) && Number.isFinite(a[2]) ? a[2] : 0;
  const bx = Array.isArray(b) && Number.isFinite(b[0]) ? b[0] : 0;
  const by = Array.isArray(b) && Number.isFinite(b[1]) ? b[1] : 0;
  const bz = Array.isArray(b) && Number.isFinite(b[2]) ? b[2] : 0;
  const r: CPlanePt = [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx];
  return r.map((v) => (Number.isFinite(v) ? v : 0)) as CPlanePt;
}

export function normalizePt(v: CPlanePt): CPlanePt {
  if (!Array.isArray(v) || v.length < 3) return [1, 0, 0];
  const x = Number.isFinite(v[0]) ? v[0] : 0;
  const y = Number.isFinite(v[1]) ? v[1] : 0;
  const z = Number.isFinite(v[2]) ? v[2] : 0;
  const len = Math.hypot(x, y, z);
  if (!Number.isFinite(len) || len < 1e-12) return [1, 0, 0];
  return [x / len, y / len, z / len];
}

export function cplaneZAxis(cp: CPlaneState): CPlanePt {
  const x = normalizePt(cp?.xAxis ?? [1, 0, 0]);
  const y = cp?.yAxis ?? [0, 1, 0];
  let z = crossPt(x, y);
  const len = Math.hypot(z[0], z[1], z[2]);
  if (!Number.isFinite(len) || len < 1e-12) {
    const arbitrary: CPlanePt = Math.abs(x[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
    z = crossPt(x, arbitrary);
  }
  return normalizePt(z);
}

/** Orthonormalize the basis so X ⟂ Y exactly and both are unit length. */
export function normalizeCPlane(cp: CPlaneState): CPlaneState {
  const x = normalizePt(cp?.xAxis ?? [1, 0, 0]);
  let cross = crossPt(x, cp?.yAxis ?? [0, 1, 0]);
  let len = Math.hypot(cross[0], cross[1], cross[2]);
  if (!Number.isFinite(len) || len < 1e-12) {
    const arbitrary: CPlanePt = Math.abs(x[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
    cross = crossPt(x, arbitrary);
    len = Math.hypot(cross[0], cross[1], cross[2]);
  }
  const z = len >= 1e-12 ? normalizePt(cross) : [0, 0, 1] as CPlanePt;
  const y = normalizePt(crossPt(z, x));
  const origin = (cp?.origin ?? [0, 0, 0]).map((v) => (Number.isFinite(v) ? v : 0)) as CPlanePt;
  const name = typeof cp?.name === "string" ? cp.name : "CPlane";
  return { name, origin, xAxis: x, yAxis: y };
}

/** Plane through three points: origin, a point on +X, a point on +Y. */
export function cplaneFromPoints(
  origin: CPlanePt,
  xPoint: CPlanePt,
  yPoint: CPlanePt,
  name = "3-Point",
): CPlaneState | null {
  const toVec = (p: unknown): CPlanePt | null =>
    Array.isArray(p) && p.length === 3 && p.every(Number.isFinite) ? [p[0], p[1], p[2]] : null;
  const o = toVec(origin);
  const x = toVec(xPoint);
  const y = toVec(yPoint);
  if (!o || !x || !y) return null;
  const xRaw: CPlanePt = [x[0] - o[0], x[1] - o[1], x[2] - o[2]];
  const yRaw: CPlanePt = [y[0] - o[0], y[1] - o[1], y[2] - o[2]];
  const z = crossPt(xRaw, yRaw);
  // Long survey guides amplify rounding in the cross product. Keep the original
  // area floor and reject near-parallel directions before normalizing the plane.
  const area = Math.hypot(...z);
  const scale = Math.hypot(...xRaw) * Math.hypot(...yRaw);
  if (!Number.isFinite(area) || area < Math.max(1e-9, scale * 1e-12)) return null;
  return normalizeCPlane({ name, origin: o, xAxis: xRaw, yAxis: yRaw });
}

/** CPlane from a plane origin + normal, choosing a stable X direction. */
export function cplaneFromNormal(
  origin: CPlanePt,
  normal: CPlanePt,
  name = "Object",
): CPlaneState {
  const z = normalizePt(normal ?? [0, 0, 1]);
  const hint: CPlanePt = Math.abs(z[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
  const x = normalizePt(crossPt(hint, z));
  const y = normalizePt(crossPt(z, x));
  const safeOrigin: CPlanePt = [
    Number.isFinite(origin?.[0]) ? origin[0] : 0,
    Number.isFinite(origin?.[1]) ? origin[1] : 0,
    Number.isFinite(origin?.[2]) ? origin[2] : 0,
  ];
  return { name, origin: safeOrigin, xAxis: x, yAxis: y };
}

/** Project a world point onto the CPlane (returns plane-local u/v). */
export function projectToCPlane(cp: CPlaneState, point: CPlanePt): { u: number; v: number } {
  const origin: CPlanePt = [
    Number.isFinite(cp?.origin?.[0]) ? cp.origin[0] : 0,
    Number.isFinite(cp?.origin?.[1]) ? cp.origin[1] : 0,
    Number.isFinite(cp?.origin?.[2]) ? cp.origin[2] : 0,
  ];
  const xAxis: CPlanePt = [
    Number.isFinite(cp?.xAxis?.[0]) ? cp.xAxis[0] : 0,
    Number.isFinite(cp?.xAxis?.[1]) ? cp.xAxis[1] : 0,
    Number.isFinite(cp?.xAxis?.[2]) ? cp.xAxis[2] : 0,
  ];
  const yAxis: CPlanePt = [
    Number.isFinite(cp?.yAxis?.[0]) ? cp.yAxis[0] : 0,
    Number.isFinite(cp?.yAxis?.[1]) ? cp.yAxis[1] : 0,
    Number.isFinite(cp?.yAxis?.[2]) ? cp.yAxis[2] : 0,
  ];
  const p: CPlanePt = [
    Number.isFinite(point?.[0]) ? point[0] : 0,
    Number.isFinite(point?.[1]) ? point[1] : 0,
    Number.isFinite(point?.[2]) ? point[2] : 0,
  ];
  const d: CPlanePt = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
  const u = dotPt(d, xAxis);
  const v = dotPt(d, yAxis);
  return { u: Number.isFinite(u) ? u : 0, v: Number.isFinite(v) ? v : 0 };
}

/** World point on the CPlane at plane-local u/v. */
export function cplanePointToWorld(cp: CPlaneState, u: number, v: number): CPlanePt {
  const origin: CPlanePt = [
    Number.isFinite(cp?.origin?.[0]) ? cp.origin[0] : 0,
    Number.isFinite(cp?.origin?.[1]) ? cp.origin[1] : 0,
    Number.isFinite(cp?.origin?.[2]) ? cp.origin[2] : 0,
  ];
  const xAxis: CPlanePt = [
    Number.isFinite(cp?.xAxis?.[0]) ? cp.xAxis[0] : 0,
    Number.isFinite(cp?.xAxis?.[1]) ? cp.xAxis[1] : 0,
    Number.isFinite(cp?.xAxis?.[2]) ? cp.xAxis[2] : 0,
  ];
  const yAxis: CPlanePt = [
    Number.isFinite(cp?.yAxis?.[0]) ? cp.yAxis[0] : 0,
    Number.isFinite(cp?.yAxis?.[1]) ? cp.yAxis[1] : 0,
    Number.isFinite(cp?.yAxis?.[2]) ? cp.yAxis[2] : 0,
  ];
  const uu = Number.isFinite(u) ? u : 0;
  const vv = Number.isFinite(v) ? v : 0;
  return [
    origin[0] + xAxis[0] * uu + yAxis[0] * vv,
    origin[1] + xAxis[1] * uu + yAxis[1] * vv,
    origin[2] + xAxis[2] * uu + yAxis[2] * vv,
  ];
}

export function sameCPlane(a: CPlaneState, b: CPlaneState): boolean {
  const toVec = (p: unknown): CPlanePt =>
    Array.isArray(p) && p.length === 3
      ? [Number.isFinite(p[0])?p[0]:0, Number.isFinite(p[1])?p[1]:0, Number.isFinite(p[2])?p[2]:0]
      : [0,0,0];
  const close = (p: CPlanePt, q: CPlanePt) =>
    Math.abs(p[0] - q[0]) < 1e-6 && Math.abs(p[1] - q[1]) < 1e-6 && Math.abs(p[2] - q[2]) < 1e-6;
  if (!a || !b) return false;
  return close(toVec(a.origin), toVec(b.origin)) && close(toVec(a.xAxis), toVec(b.xAxis)) && close(toVec(a.yAxis), toVec(b.yAxis));
}

/** JSON-safe validation for named CPlanes persisted in localStorage. */
export function isCPlaneState(value: unknown): value is CPlaneState {
  if (!value || typeof value !== "object") return false;
  const v = value as Record<string, unknown>;
  const isVec = (p: unknown): p is CPlanePt =>
    Array.isArray(p) && p.length === 3 && p.every((n) => typeof n === "number" && Number.isFinite(n));
  return typeof v["name"] === "string" && isVec(v["origin"]) && isVec(v["xAxis"]) && isVec(v["yAxis"]);
}

/** Grid spacing of the active CPlane (used for snap candidates). */
export function cplaneGridStep(options: RhinoOptionsState | undefined): number {
  const step = options?.modelingAids.gridSnapStep;
  return typeof step === "number" && Number.isFinite(step) && step > 0 ? step : 0;
}
