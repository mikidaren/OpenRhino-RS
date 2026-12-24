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
  return (["origin","xAxis","yAxis"] as const).every(key=>raw[key].every((v,i)=>v===WORLD_TOP_CPLANE[key][i]));
}
export function effectiveCPlaneForPane(raw:CPlaneState,preset?:import("../types/blueprint").CameraPreset):CPlaneState {
  if(!isDefaultWorldTopCPlane(raw))return raw;
  if(preset==="front"||preset==="back")return WORLD_FRONT_CPLANE;
  if(preset==="right"||preset==="left")return WORLD_RIGHT_CPLANE;
  return raw;
}

export function dotPt(a: CPlanePt, b: CPlanePt): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

export function crossPt(a: CPlanePt, b: CPlanePt): CPlanePt {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

export function normalizePt(v: CPlanePt): CPlanePt {
  const len = Math.hypot(v[0], v[1], v[2]);
  if (!Number.isFinite(len) || len < 1e-12) return [1, 0, 0];
  return [v[0] / len, v[1] / len, v[2] / len];
}

export function cplaneZAxis(cp: CPlaneState): CPlanePt {
  return normalizePt(crossPt(cp.xAxis, cp.yAxis));
}

/** Orthonormalize the basis so X ⟂ Y exactly and both are unit length. */
export function normalizeCPlane(cp: CPlaneState): CPlaneState {
  const x = normalizePt(cp.xAxis);
  const z = normalizePt(crossPt(x, cp.yAxis));
  const y = normalizePt(crossPt(z, x));
  const origin = cp.origin.map((v) => (Number.isFinite(v) ? v : 0)) as CPlanePt;
  return { name: cp.name, origin, xAxis: x, yAxis: y };
}

/** Plane through three points: origin, a point on +X, a point on +Y. */
export function cplaneFromPoints(
  origin: CPlanePt,
  xPoint: CPlanePt,
  yPoint: CPlanePt,
  name = "3-Point",
): CPlaneState | null {
  const xRaw: CPlanePt = [xPoint[0] - origin[0], xPoint[1] - origin[1], xPoint[2] - origin[2]];
  const yRaw: CPlanePt = [yPoint[0] - origin[0], yPoint[1] - origin[1], yPoint[2] - origin[2]];
  const z = crossPt(xRaw, yRaw);
  // Long survey guides amplify rounding in the cross product. Keep the original
  // area floor and reject near-parallel directions before normalizing the plane.
  const area = Math.hypot(...z);
  const scale = Math.hypot(...xRaw) * Math.hypot(...yRaw);
  if (!Number.isFinite(area) || area < Math.max(1e-9, scale * 1e-12)) return null;
  return normalizeCPlane({ name, origin, xAxis: xRaw, yAxis: yRaw });
}

/** CPlane from a plane origin + normal, choosing a stable X direction. */
export function cplaneFromNormal(
  origin: CPlanePt,
  normal: CPlanePt,
  name = "Object",
): CPlaneState {
  const z = normalizePt(normal);
  const hint: CPlanePt = Math.abs(z[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
  const x = normalizePt(crossPt(hint, z));
  const y = normalizePt(crossPt(z, x));
  return { name, origin, xAxis: x, yAxis: y };
}

/** Project a world point onto the CPlane (returns plane-local u/v). */
export function projectToCPlane(cp: CPlaneState, point: CPlanePt): { u: number; v: number } {
  const d: CPlanePt = [point[0] - cp.origin[0], point[1] - cp.origin[1], point[2] - cp.origin[2]];
  return { u: dotPt(d, cp.xAxis), v: dotPt(d, cp.yAxis) };
}

/** World point on the CPlane at plane-local u/v. */
export function cplanePointToWorld(cp: CPlaneState, u: number, v: number): CPlanePt {
  return [
    cp.origin[0] + cp.xAxis[0] * u + cp.yAxis[0] * v,
    cp.origin[1] + cp.xAxis[1] * u + cp.yAxis[1] * v,
    cp.origin[2] + cp.xAxis[2] * u + cp.yAxis[2] * v,
  ];
}

export function sameCPlane(a: CPlaneState, b: CPlaneState): boolean {
  const close = (p: CPlanePt, q: CPlanePt) =>
    Math.abs(p[0] - q[0]) < 1e-6 && Math.abs(p[1] - q[1]) < 1e-6 && Math.abs(p[2] - q[2]) < 1e-6;
  return close(a.origin, b.origin) && close(a.xAxis, b.xAxis) && close(a.yAxis, b.yAxis);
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
