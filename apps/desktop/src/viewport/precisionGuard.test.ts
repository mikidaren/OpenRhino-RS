import { describe, expect, it } from "vitest";
import * as THREE from "three";
import {
  canonicalizeDirection,
  canonicalizeQuaternion,
  cleanCoord,
  cleanPoint,
  DEFAULT_PRECISION_GUARD_ANGLE_DEG,
  DIRECTIONAL_GUARD_COMMANDS,
  GUMBALL_SCALE_UNIT_DEADZONE,
  NEAR_SEGMENT_END_SNAP_FRACTION,
  resolvePrecisionGuard,
  snapGuardRotationAngle,
  snapGuardScaleFactor,
  snapNearSegmentParam,
  stabilizePickedPoint,
  type PrecisionGuardConfig,
} from "./precisionGuard";
import type { CPlaneState } from "./cplane";
import type { SnapHit } from "../types/blueprint";

const RAD = Math.PI / 180;
const GUARD: PrecisionGuardConfig = { enabled: true, angleDeg: DEFAULT_PRECISION_GUARD_ANGLE_DEG };

const snap = (kind: SnapHit["kind"], point: [number, number, number]): SnapHit => ({
  kind,
  point,
});

const pick = (
  overrides: Partial<Parameters<typeof stabilizePickedPoint>[0]> = {},
) =>
  stabilizePickedPoint({
    point: [0, 0, 0],
    snap: null,
    anchor: null,
    commandName: "Line",
    pickedCount: 1,
    guard: GUARD,
    orthoActive: false,
    ...overrides,
  });

describe("constants", () => {
  it("exports the documented defaults and directional command set", () => {
    expect(DEFAULT_PRECISION_GUARD_ANGLE_DEG).toBe(2);
    expect(NEAR_SEGMENT_END_SNAP_FRACTION).toBe(0.015);
    expect(GUMBALL_SCALE_UNIT_DEADZONE).toBe(0.005);
    expect(DIRECTIONAL_GUARD_COMMANDS.has("Line")).toBe(true);
    expect(DIRECTIONAL_GUARD_COMMANDS.has("Angle")).toBe(true);
    expect(DIRECTIONAL_GUARD_COMMANDS.has("Rectangle")).toBe(false);
  });
});

describe("resolvePrecisionGuard", () => {
  it("disables the guard when options are undefined", () => {
    expect(resolvePrecisionGuard(undefined)).toEqual({ enabled: false, angleDeg: 2 });
  });

  it("stays disabled when precisionGuard is false or missing", () => {
    expect(
      resolvePrecisionGuard({ modelingAids: { precisionGuard: false } as never }),
    ).toEqual({ enabled: false, angleDeg: 2 });
    expect(resolvePrecisionGuard({ modelingAids: {} as never })).toEqual({
      enabled: false,
      angleDeg: 2,
    });
  });

  it("enables the guard and reads a valid custom angle", () => {
    expect(
      resolvePrecisionGuard({
        modelingAids: { precisionGuard: true, precisionGuardAngleDeg: 3.5 } as never,
      }),
    ).toEqual({ enabled: true, angleDeg: 3.5 });
  });

  it("clamps the angle to [0.25, 5]", () => {
    const cfg = (angleDeg: number) =>
      resolvePrecisionGuard({
        modelingAids: { precisionGuard: true, precisionGuardAngleDeg: angleDeg } as never,
      });
    expect(cfg(0).angleDeg).toBe(0.25);
    expect(cfg(-10).angleDeg).toBe(0.25);
    expect(cfg(12).angleDeg).toBe(5);
    expect(cfg(0.25).angleDeg).toBe(0.25);
    expect(cfg(5).angleDeg).toBe(5);
  });

  it("falls back to the default angle on NaN", () => {
    expect(
      resolvePrecisionGuard({
        modelingAids: { precisionGuard: true, precisionGuardAngleDeg: NaN } as never,
      }),
    ).toEqual({ enabled: true, angleDeg: DEFAULT_PRECISION_GUARD_ANGLE_DEG });
  });
});

describe("cleanCoord / cleanPoint", () => {
  it("normalizes -0, sub-1e-11 dust and tiny values", () => {
    expect(Object.is(cleanCoord(-0), 0)).toBe(true);
    expect(cleanCoord(-0)).toBe(0);
    expect(cleanCoord(1e-13)).toBe(0);
    expect(cleanCoord(-1e-12)).toBe(0);
    expect(cleanCoord(0.0004)).toBe(0.0004);
  });

  it("passes non-finite numbers through unchanged", () => {
    expect(cleanCoord(Infinity)).toBe(Infinity);
    expect(cleanCoord(-Infinity)).toBe(-Infinity);
    expect(Number.isNaN(cleanCoord(NaN))).toBe(true);
  });

  it("cleans all three coordinates of a point", () => {
    expect(cleanPoint([-0, 1e-13, 0.0004])).toEqual([0, 0, 0.0004]);
    expect(Object.is(cleanPoint([-0, 0, 0])[0], -0)).toBe(false);
  });
});

describe("canonicalizeDirection", () => {
  it("snaps 1° off X, Y and Z to exact cardinal axes", () => {
    expect(canonicalizeDirection([1, Math.tan(RAD), 0], 2)).toEqual([1, 0, 0]);
    expect(canonicalizeDirection([Math.tan(RAD), 1, 0], 2)).toEqual([0, 1, 0]);
    expect(canonicalizeDirection([0, Math.tan(RAD), 1], 2)).toEqual([0, 0, 1]);
    expect(canonicalizeDirection([-1, -Math.tan(RAD), 0], 2)).toEqual([-1, 0, 0]);
  });

  it("leaves a 5° oblique direction as a cleaned unit vector", () => {
    const dir: [number, number, number] = [1, Math.tan(5 * RAD), 0];
    const out = canonicalizeDirection(dir, 2);
    const len = Math.hypot(...dir);
    expect(out[0]).toBeCloseTo(dir[0] / len, 12);
    expect(out[1]).toBeCloseTo(dir[1] / len, 12);
    expect(out[2]).toBe(0);
  });

  it("snaps to a custom tilted CPlane axis", () => {
    const cplane: CPlaneState = {
      name: "Tilted",
      origin: [0, 0, 0],
      xAxis: [1, 0, 0],
      yAxis: [0, Math.cos(45 * RAD), Math.sin(45 * RAD)],
    };
    const axisY: [number, number, number] = [0, Math.cos(45 * RAD), Math.sin(45 * RAD)];
    const perturbed: [number, number, number] = [
      Math.sin(RAD),
      axisY[1] * Math.cos(RAD),
      axisY[2] * Math.cos(RAD),
    ];
    const out = canonicalizeDirection(perturbed, 2, cplane);
    expect(out[0]).toBe(0);
    expect(out[1]).toBeCloseTo(axisY[1], 12);
    expect(out[2]).toBeCloseTo(axisY[2], 12);
  });

  it("handles zero and non-finite vectors safely", () => {
    expect(canonicalizeDirection([0, 0, 0], 2)).toEqual([0, 0, 0]);
    expect(canonicalizeDirection([0, 0, 0], 2)).toEqual([0, 0, 0]);
    expect(canonicalizeDirection([1e-20, 0, 0], 2)).toEqual([1e-20, 0, 0]);
  });
});

describe("canonicalizeQuaternion", () => {
  it("snaps a 1° tilted box to exact identity", () => {
    const q = new THREE.Quaternion().setFromEuler(
      new THREE.Euler(1 * RAD, 1 * RAD, 0, "XYZ"),
    );
    const out = canonicalizeQuaternion(q, 2);
    expect(out.x).toBeCloseTo(0, 12);
    expect(out.y).toBeCloseTo(0, 12);
    expect(out.z).toBeCloseTo(0, 12);
    expect(out.w).toBeCloseTo(1, 12);
    expect(out.equals(new THREE.Quaternion())).toBe(true);
  });

  it("snaps Z to [0,0,1] while preserving a 30° plan rotation", () => {
    const q = new THREE.Quaternion()
      .setFromAxisAngle(new THREE.Vector3(0, 0, 1), 30 * RAD)
      .multiply(new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1, 0, 0), 1 * RAD));
    const out = canonicalizeQuaternion(q, 2);
    const m = new THREE.Matrix4().makeRotationFromQuaternion(out);
    const z = new THREE.Vector3().setFromMatrixColumn(m, 2);
    const x = new THREE.Vector3().setFromMatrixColumn(m, 0);
    expect(z.x).toBe(0);
    expect(z.y).toBe(0);
    expect(z.z).toBe(1);
    expect(Math.atan2(x.y, x.x) / RAD).toBeCloseTo(30, 9);
  });

  it("leaves an intentional 3D tilt untouched", () => {
    const q = new THREE.Quaternion().setFromEuler(
      new THREE.Euler(30 * RAD, 30 * RAD, 0, "XYZ"),
    );
    const out = canonicalizeQuaternion(q, 2);
    expect(out.equals(q)).toBe(true);
  });
});

describe("snapGuardRotationAngle", () => {
  it("snaps 1° off 0°/45°/90°/-90° and cleans -0", () => {
    expect(snapGuardRotationAngle(1 * RAD, 2)).toBe(0);
    expect(snapGuardRotationAngle(-1 * RAD, 2)).toBe(0);
    expect(Object.is(snapGuardRotationAngle(-1 * RAD, 2), -0)).toBe(false);
    expect(snapGuardRotationAngle(46 * RAD, 2)).toBeCloseTo(45 * RAD, 12);
    expect(snapGuardRotationAngle(89 * RAD, 2)).toBeCloseTo(90 * RAD, 12);
    expect(snapGuardRotationAngle(-91 * RAD, 2)).toBeCloseTo(-90 * RAD, 12);
  });

  it("leaves 5° off unchanged and passes non-finite through", () => {
    expect(snapGuardRotationAngle(5 * RAD, 2)).toBeCloseTo(5 * RAD, 12);
    expect(Number.isNaN(snapGuardRotationAngle(NaN, 2))).toBe(true);
    expect(snapGuardRotationAngle(Infinity, 2)).toBe(Infinity);
  });
});

describe("snapGuardScaleFactor", () => {
  it("snaps within the unit deadzone and leaves other factors alone", () => {
    expect(snapGuardScaleFactor(1.003)).toBe(1);
    expect(snapGuardScaleFactor(0.996)).toBe(1);
    expect(snapGuardScaleFactor(1.02)).toBe(1.02);
    expect(snapGuardScaleFactor(0.5)).toBe(0.5);
    expect(Number.isNaN(snapGuardScaleFactor(NaN))).toBe(true);
  });
});

describe("snapNearSegmentParam", () => {
  it("snaps near endpoints and midpoint", () => {
    expect(snapNearSegmentParam(0.01, true, true)).toBe(0);
    expect(snapNearSegmentParam(0.99, true, true)).toBe(1);
    expect(snapNearSegmentParam(0.51, true, true)).toBe(0.5);
    expect(snapNearSegmentParam(0.25, true, true)).toBe(0.25);
  });

  it("respects the endEnabled and midEnabled flags", () => {
    expect(snapNearSegmentParam(0.01, false, true)).toBe(0.01);
    expect(snapNearSegmentParam(0.99, false, false)).toBe(0.99);
    expect(snapNearSegmentParam(0.51, true, false)).toBe(0.51);
    expect(Number.isNaN(snapNearSegmentParam(NaN, true, true))).toBe(true);
  });
});

describe("stabilizePickedPoint", () => {
  it("leaves the point untouched when the guard is disabled", () => {
    const raw: [number, number, number] = [10, 0.15, 0.1];
    const result = pick({
      point: raw,
      anchor: [0, 0, 0],
      guard: { enabled: false, angleDeg: 2 },
      snap: snap("Near", raw),
    });
    expect(result.point).toEqual(raw);
    expect(result.adjusted).toBe(false);
    expect(result.snap?.point).toEqual(raw);
  });

  it("preserves an exact discrete End snap on an ordinary Line", () => {
    const pt: [number, number, number] = [10.001, 0.002, 0.0005];
    const endSnap = snap("End", pt);
    const result = pick({ point: pt, snap: endSnap, anchor: [0, 0, 0], commandName: "Line" });
    expect(result.point).toEqual(pt);
    expect(result.adjusted).toBe(false);
    expect(result.snap).toBe(endSnap);
  });

  it("snaps a Scale1D near-axis End reference pick onto the exact axis", () => {
    const pt: [number, number, number] = [10, 0.15, 0];
    const result = pick({
      point: pt,
      snap: snap("End", pt),
      anchor: [0, 0, 0],
      commandName: "Scale1D",
      pickedCount: 1,
    });
    expect(result.point).toEqual([10, 0, 0]);
    expect(result.adjusted).toBe(true);
    expect(result.snap?.point).toEqual([10, 0, 0]);
  });

  it("locks near-coplanar Z drift for both Line and Rectangle soft picks", () => {
    for (const commandName of ["Line", "Rectangle"]) {
      const pt: [number, number, number] = [10, 0, 0.1];
      const result = pick({ point: pt, anchor: [0, 0, 0], commandName, snap: null });
      expect(result.point).toEqual([10, 0, 0]);
      expect(result.adjusted).toBe(true);
    }
  });

  it("locks near-axis soft picks for directional commands", () => {
    const result = pick({
      point: [10, 0.15, 0],
      anchor: [0, 0, 0],
      commandName: "Line",
      snap: snap("Near", [10, 0.15, 0]),
    });
    expect(result.point).toEqual([10, 0, 0]);
    expect(result.adjusted).toBe(true);
    expect(result.snap?.point).toEqual([10, 0, 0]);
  });

  it("does not collapse a Rectangle diagonal", () => {
    const diagonal: [number, number, number] = [10, 5, 0];
    expect(pick({ point: diagonal, anchor: [0, 0, 0], commandName: "Rectangle" }).point).toEqual(
      diagonal,
    );
    const nearAxis: [number, number, number] = [10, 0.15, 0];
    expect(pick({ point: nearAxis, anchor: [0, 0, 0], commandName: "Rectangle" }).point).toEqual(
      nearAxis,
    );
  });

  it("skips near-axis lock when ortho is active", () => {
    const pt: [number, number, number] = [10, 0.15, 0];
    const result = pick({
      point: pt,
      anchor: [0, 0, 0],
      commandName: "Line",
      orthoActive: true,
    });
    expect(result.point).toEqual(pt);
    expect(result.adjusted).toBe(false);
  });

  it("leaves an intentional 5° oblique line untouched", () => {
    const pt: [number, number, number] = [10, 10 * Math.tan(5 * RAD), 0];
    const result = pick({ point: pt, anchor: [0, 0, 0], commandName: "Line" });
    expect(result.point).toEqual(pt);
    expect(result.adjusted).toBe(false);
  });

  it("locks sub-0.1mm plane dust on a Near surface hit without an anchor", () => {
    const dusty: [number, number, number] = [10, 4, 0.00005];
    const snapped = pick({ point: dusty, anchor: null, snap: snap("Near", dusty) });
    expect(snapped.point).toEqual([10, 4, 0]);
    expect(snapped.adjusted).toBe(true);
    expect(snapped.snap?.point).toEqual([10, 4, 0]);

    const dustyNeg: [number, number, number] = [10, 4, -0.00005];
    expect(pick({ point: dustyNeg, anchor: null, snap: snap("Near", dustyNeg) }).point).toEqual([
      10, 4, 0,
    ]);

    const surface: [number, number, number] = [10, 4, 0.5];
    const kept = pick({ point: surface, anchor: null, snap: snap("Near", surface) });
    expect(kept.point).toEqual(surface);
    expect(kept.adjusted).toBe(false);
  });
});
