import * as THREE from "three";
import {
  cplaneZAxis,
  dotPt,
  isDefaultWorldTopCPlane,
  normalizeCPlane,
  WORLD_TOP_CPLANE,
  type CPlaneState,
} from "./cplane";
import type { RhinoOptionsState, SnapHit } from "../types/blueprint";

export interface PrecisionGuardConfig {
  readonly enabled: boolean;
  readonly angleDeg: number;
}

export const DEFAULT_PRECISION_GUARD_ANGLE_DEG = 2;
export const NEAR_SEGMENT_END_SNAP_FRACTION = 0.015;
export const GUMBALL_SCALE_UNIT_DEADZONE = 0.005;

export const DIRECTIONAL_GUARD_COMMANDS: ReadonlySet<string> = new Set([
  "Line",
  "Polyline",
  "InterpCrv",
  "Move",
  "Copy",
  "Scale1D",
  "Rotate",
  "Rotate3D",
  "Mirror",
  "ArrayLinear",
  "Distance",
  "Angle",
]);

export function resolvePrecisionGuard(
  options: Pick<RhinoOptionsState, "modelingAids"> | undefined,
): PrecisionGuardConfig {
  const raw = options?.modelingAids as
    | { precisionGuard?: boolean; precisionGuardAngleDeg?: number }
    | undefined;
  let angleDeg =
    typeof raw?.precisionGuardAngleDeg === "number" &&
    Number.isFinite(raw.precisionGuardAngleDeg)
      ? raw.precisionGuardAngleDeg
      : DEFAULT_PRECISION_GUARD_ANGLE_DEG;
  angleDeg = Math.min(5, Math.max(0.25, angleDeg));
  return { enabled: raw?.precisionGuard === true, angleDeg };
}

export function cleanCoord(v: any): number {
  if (v === null || v === undefined) return 0;
  if (typeof v !== "number") return v;
  if (!Number.isFinite(v)) return v;
  if (Math.abs(v) < 1e-11) return 0;
  return v === 0 ? 0 : v;
}

export function cleanPoint(p: any): [number, number, number] {
  if (!Array.isArray(p) || p.length < 3) return [0, 0, 0];
  return [cleanCoord(p[0]), cleanCoord(p[1]), cleanCoord(p[2])];
}

export function canonicalizeDirection(
  dir: any,
  angleDeg: number,
  cplane?: CPlaneState,
): [number, number, number] {
  if (!Array.isArray(dir) || dir.length < 3) return [0, 0, 0];
  const x0 = Number(dir[0]), x1 = Number(dir[1]), x2 = Number(dir[2]);
  if (!Number.isFinite(x0) || !Number.isFinite(x1) || !Number.isFinite(x2)) return [dir[0], dir[1], dir[2]];
  const len = Math.hypot(x0, x1, x2);
  if (!Number.isFinite(len) || len <= 1e-12) return [x0, x1, x2];
  const unitDir: [number, number, number] = [dir[0] / len, dir[1] / len, dir[2] / len];

  const axes: Array<[number, number, number]> = [];
  if (cplane && !isDefaultWorldTopCPlane(cplane)) {
    const frame = normalizeCPlane(cplane);
    const zAxis = cplaneZAxis(frame);
    const add = (raw: readonly [number, number, number]) => {
      const l = Math.hypot(raw[0], raw[1], raw[2]);
      if (Number.isFinite(l) && l > 1e-12) {
        axes.push([raw[0] / l, raw[1] / l, raw[2] / l]);
      }
    };
    add(frame.xAxis);
    add(frame.yAxis);
    add(zAxis);
  } else {
    axes.push([1, 0, 0], [0, 1, 0], [0, 0, 1]);
  }

  if (axes.length === 0) return cleanPoint([x0 / len, x1 / len, x2 / len]);
  let bestAxis = axes[0];
  let bestDot = dotPt(unitDir, bestAxis);
  let bestAbsDot = Math.abs(bestDot);
  for (let i = 1; i < axes.length; i += 1) {
    const d = dotPt(unitDir, axes[i]);
    const absD = Math.abs(d);
    if (absD > bestAbsDot) {
      bestAbsDot = absD;
      bestDot = d;
      bestAxis = axes[i];
    }
  }

  const cosTol = Math.cos((angleDeg * Math.PI) / 180);
  if (bestAbsDot >= cosTol) {
    const sign = bestDot < 0 ? -1 : 1;
    return cleanPoint([sign * bestAxis[0], sign * bestAxis[1], sign * bestAxis[2]]);
  }
  return cleanPoint(unitDir);
}

export function canonicalizeQuaternion(q: any, angleDeg: number): THREE.Quaternion {
  if (!q || typeof q !== "object" || !Number.isFinite(q.x) || !Number.isFinite(q.y) || !Number.isFinite(q.z) || !Number.isFinite(q.w)) {
    return new THREE.Quaternion();
  }
  if (q.lengthSq?.() < 1e-30) return new THREE.Quaternion();
  const m = new THREE.Matrix4().makeRotationFromQuaternion(q);
  const e = m.elements;
  const xRaw = new THREE.Vector3(e[0], e[1], e[2]);
  const yRaw = new THREE.Vector3(e[4], e[5], e[6]);
  const zRaw = new THREE.Vector3(e[8], e[9], e[10]);
  if (!Number.isFinite(xRaw.lengthSq()) || !Number.isFinite(yRaw.lengthSq()) || !Number.isFinite(zRaw.lengthSq())) return new THREE.Quaternion(q.x, q.y, q.z, q.w);
  const x = xRaw.lengthSq() > 1e-30 ? xRaw.clone().normalize() : new THREE.Vector3(1, 0, 0);
  const y = yRaw.lengthSq() > 1e-30 ? yRaw.clone().normalize() : new THREE.Vector3(0, 1, 0);
  const z = zRaw.lengthSq() > 1e-30 ? zRaw.clone().normalize() : new THREE.Vector3(0, 0, 1);
  const cosTol = Math.cos((angleDeg * Math.PI) / 180);

  const nearestCardinal = (v: THREE.Vector3, tol: number): THREE.Vector3 | null => {
    const candidates = [
      new THREE.Vector3(1, 0, 0),
      new THREE.Vector3(-1, 0, 0),
      new THREE.Vector3(0, 1, 0),
      new THREE.Vector3(0, -1, 0),
      new THREE.Vector3(0, 0, 1),
      new THREE.Vector3(0, 0, -1),
    ];
    let best: THREE.Vector3 | null = null;
    let bestDot = tol;
    for (const c of candidates) {
      const d = v.dot(c);
      if (d > bestDot) {
        bestDot = d;
        best = c;
      }
    }
    return best;
  };

  const zCard = nearestCardinal(z, cosTol);
  if (zCard) {
    const zNew = zCard.clone();
    const xNew = x.clone().addScaledVector(zNew, -x.dot(zNew));
    if (xNew.lengthSq() <= 1e-12) return new THREE.Quaternion(q.x, q.y, q.z, q.w);
    xNew.normalize();
    const xCard = nearestCardinal(xNew, cosTol);
    if (xCard && Math.abs(xCard.dot(zNew)) < 1e-6) xNew.copy(xCard);
    const yNew = new THREE.Vector3().crossVectors(zNew, xNew).normalize();
    if (
      xNew.x === 1 && xNew.y === 0 && xNew.z === 0 &&
      yNew.x === 0 && yNew.y === 1 && yNew.z === 0 &&
      zNew.x === 0 && zNew.y === 0 && zNew.z === 1
    ) {
      return new THREE.Quaternion();
    }
    return new THREE.Quaternion().setFromRotationMatrix(
      new THREE.Matrix4().makeBasis(xNew, yNew, zNew),
    );
  }

  const xCard = nearestCardinal(x, cosTol);
  if (xCard) {
    const xNew = xCard.clone();
    const zNew = z.clone().addScaledVector(xNew, -z.dot(xNew));
    if (zNew.lengthSq() <= 1e-12) return new THREE.Quaternion(q.x, q.y, q.z, q.w);
    zNew.normalize();
    const yNew = new THREE.Vector3().crossVectors(zNew, xNew).normalize();
    return new THREE.Quaternion().setFromRotationMatrix(
      new THREE.Matrix4().makeBasis(xNew, yNew, zNew),
    );
  }

  const yCard = nearestCardinal(y, cosTol);
  if (yCard) {
    const yNew = yCard.clone();
    const xNew = x.clone().addScaledVector(yNew, -x.dot(yNew));
    if (xNew.lengthSq() <= 1e-12) return new THREE.Quaternion(q.x, q.y, q.z, q.w);
    xNew.normalize();
    const zNew = new THREE.Vector3().crossVectors(xNew, yNew).normalize();
    return new THREE.Quaternion().setFromRotationMatrix(
      new THREE.Matrix4().makeBasis(xNew, yNew, zNew),
    );
  }

  return new THREE.Quaternion(q.x, q.y, q.z, q.w);
}

export function snapGuardRotationAngle(rad: any, angleDeg: any): number {
  if (typeof rad !== "number") return rad;
  if (!Number.isFinite(rad)) return rad;
  const step = Math.PI / 4;
  const tol = (angleDeg * Math.PI) / 180;
  const nearest = Math.round(rad / step) * step;
  const rounding = 4 * Number.EPSILON * Math.max(1, Math.abs(rad));
  return Math.abs(rad - nearest) <= tol + rounding ? cleanCoord(nearest) : cleanCoord(rad);
}

export function snapGuardScaleFactor(factor: any): number {
  if (typeof factor !== "number") return factor;
  if (Number.isFinite(factor) && Math.abs(factor - 1) <= GUMBALL_SCALE_UNIT_DEADZONE) return 1;
  return factor;
}

export function snapNearSegmentParam(
  t: any,
  endEnabled: boolean,
  midEnabled: boolean,
): number {
  if (typeof t !== "number") return t;
  if (!Number.isFinite(t)) return t;
  if (endEnabled && t <= NEAR_SEGMENT_END_SNAP_FRACTION) return 0;
  if (endEnabled && t >= 1 - NEAR_SEGMENT_END_SNAP_FRACTION) return 1;
  if (midEnabled && Math.abs(t - 0.5) <= NEAR_SEGMENT_END_SNAP_FRACTION) return 0.5;
  return t;
}

export function stabilizePickedPoint(args: any): { point: [number, number, number]; snap: SnapHit | null; adjusted: boolean } {
  const a = args ?? {};
  const point = Array.isArray(a.point) && a.point.length >= 3 ? a.point : [0, 0, 0];
  const snap = a.snap ?? null;
  const anchor = Array.isArray(a.anchor) && a.anchor.length >= 3 ? a.anchor : null;
  const cplane = a.cplane;
  const commandName = a.commandName;
  const pickedCount = typeof a.pickedCount === "number" ? a.pickedCount : 0;
  const guard = a.guard ?? { enabled: false, angleDeg: DEFAULT_PRECISION_GUARD_ANGLE_DEG };
  const orthoActive = !!a.orthoActive;
  if (!guard || !guard.enabled) {
    return { point: [point[0], point[1], point[2]], snap, adjusted: false };
  }

  let pt = cleanPoint(point);
  const isSoftPick = snap === null || snap.kind === "Near" || snap.kind === "Grid";
  const isScale1DRef = commandName === "Scale1D" && pickedCount === 1 && anchor !== null;
  const frame = cplane ? normalizeCPlane(cplane) : WORLD_TOP_CPLANE;
  const fz = cplaneZAxis(frame);
  const fo = frame.origin;
  const angleRad = (guard.angleDeg * Math.PI) / 180;

  if (!isSoftPick && !isScale1DRef) {
    // Exact discrete osnap point: keep it untouched apart from numeric cleaning.
  } else if (isScale1DRef && anchor) {
    const d: [number, number, number] = [
      pt[0] - anchor[0],
      pt[1] - anchor[1],
      pt[2] - anchor[2],
    ];
    const len = Math.hypot(d[0], d[1], d[2]);
    if (len > 1e-6) {
      const unitD: [number, number, number] = [d[0] / len, d[1] / len, d[2] / len];
      const axis = canonicalizeDirection(d, guard.angleDeg, cplane);
      if (
        Math.hypot(axis[0] - unitD[0], axis[1] - unitD[1], axis[2] - unitD[2]) > 1e-12
      ) {
        const t = dotPt(d, axis);
        pt = cleanPoint([
          anchor[0] + axis[0] * t,
          anchor[1] + axis[1] * t,
          anchor[2] + axis[2] * t,
        ]);
      }
    }
  } else if (isSoftPick) {
    if (anchor) {
      // 1. Near-coplanar lock (all commands, including Rectangle/Box/SrfPt).
      let d: [number, number, number] = [
        pt[0] - anchor[0],
        pt[1] - anchor[1],
        pt[2] - anchor[2],
      ];
      let len = Math.hypot(d[0], d[1], d[2]);
      const dw = dotPt(d, fz);
      const lenUV = Math.sqrt(Math.max(0, len * len - dw * dw));
      if (
        len > 1e-6 &&
        Math.abs(dw) > 0 &&
        lenUV > 1e-6 &&
        Math.abs(dw) / len <= Math.sin(angleRad)
      ) {
        pt = cleanPoint([
          pt[0] - dw * fz[0],
          pt[1] - dw * fz[1],
          pt[2] - dw * fz[2],
        ]);
      }

      // 2. Near-axis lock only for directional commands when ortho is off.
      if (!orthoActive && DIRECTIONAL_GUARD_COMMANDS.has(commandName)) {
        d = [pt[0] - anchor[0], pt[1] - anchor[1], pt[2] - anchor[2]];
        len = Math.hypot(d[0], d[1], d[2]);
        if (len > 1e-6) {
          const unitD: [number, number, number] = [d[0] / len, d[1] / len, d[2] / len];
          const axis = canonicalizeDirection(d, guard.angleDeg, cplane);
          if (
            Math.hypot(axis[0] - unitD[0], axis[1] - unitD[1], axis[2] - unitD[2]) > 1e-12
          ) {
            const t = dotPt(d, axis);
            pt = cleanPoint([
              anchor[0] + axis[0] * t,
              anchor[1] + axis[1] * t,
              anchor[2] + axis[2] * t,
            ]);
          }
        }
      }
    } else if (snap?.kind === "Near") {
      // Sub-0.1mm plane dust lock.
      const dw = dotPt([pt[0] - fo[0], pt[1] - fo[1], pt[2] - fo[2]], fz);
      if (Math.abs(dw) > 0 && Math.abs(dw) <= 1e-4) {
        pt = cleanPoint([
          pt[0] - dw * fz[0],
          pt[1] - dw * fz[1],
          pt[2] - dw * fz[2],
        ]);
      }
    }
  }

  const adjusted = !Object.is(pt[0], point[0]) || !Object.is(pt[1], point[1]) || !Object.is(pt[2], point[2]);
  return {
    point: pt,
    snap: snap && adjusted ? { ...snap, point: pt } : snap,
    adjusted,
  };
}
