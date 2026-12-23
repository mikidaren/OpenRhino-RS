import { describe, expect, it, vi } from "vitest";
import {
  commitExactGumballCurveExtrudeV2,
  exactCurveWorldPointsV2,
  exactGumballSingleCurveIdV2,
  planeFromAxisV2,
} from "./exactGumballExtrudeV2";
import type { KernelCurveRenderCacheV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";

const xy = {
  origin: { x: 0, y: 0, z: 3.5 },
  x_axis: { x: 1, y: 0, z: 0 },
  y_axis: { x: 0, y: 1, z: 0 },
  normal: { x: 0, y: 0, z: 1 },
};

const curveCache: KernelCurveRenderCacheV2 = {
  entityId: "curve-1",
  representation: "nurbs_polyline",
  placement: xy,
  positions: [
    [0, 0, 0],
    [4, 2, 0],
  ],
};

const curveCache2: KernelCurveRenderCacheV2 = {
  ...curveCache,
  entityId: "curve-2",
};

const view = {
  documentId: "doc-1",
  revision: 2,
  caches: [],
  curveCaches: [curveCache],
  pointCaches: [],
  unavailable: [],
} as unknown as KernelReadProjectionV2;

describe("exactGumballExtrudeV2", () => {
  it("selects only a single unlocked exact curve", () => {
    expect(
      exactGumballSingleCurveIdV2({ targets: [], bodies: [], curves: [curveCache] }, () => true),
    ).toBe("curve-1");
    expect(
      exactGumballSingleCurveIdV2({ targets: [], bodies: [], curves: [curveCache] }, () => false),
    ).toBe(undefined);
    expect(
      exactGumballSingleCurveIdV2(
        { targets: [], bodies: [], curves: [curveCache, curveCache2] },
        () => true,
      ),
    ).toBe(undefined);
    expect(
      exactGumballSingleCurveIdV2(
        { targets: [], bodies: [{ bodyId: "b1" } as never], curves: [curveCache] },
        () => true,
      ),
    ).toBe(undefined);
  });

  it("maps curve points to world space and builds orthonormal extrusion plane at elevated Z", () => {
    expect(exactCurveWorldPointsV2(curveCache)).toEqual([
      [0, 0, 3.5],
      [4, 2, 3.5],
    ]);
    const plane = planeFromAxisV2([0, 0, 3.5], [0, 0, 2])!;
    expect(plane.origin).toEqual({ x: 0, y: 0, z: 3.5 });
    expect(plane.normal).toEqual({ x: 0, y: 0, z: 1 });
    expect(planeFromAxisV2([0, 0, 0], [0, 0, 0])).toBeUndefined();
  });

  it("prepares and executes extrude_curve for a single exact curve and returns false otherwise", async () => {
    const prepare = vi.fn(async () => ({
      kind: "prepared" as const,
      command: { type: "sweep1", id: "out-1" },
    }));
    const execute = vi.fn(async () => ({ kind: "published" }));
    const clearIfUnchanged = vi.fn();
    const log = vi.fn();
    const ok = commitExactGumballCurveExtrudeV2(
      {
        selection: () => ({ targets: [], bodies: [], curves: [curveCache] }),
        view: () => view,
        lease: () => ({ documentId: "doc-1", revision: 2 }),
        allowCurve: () => true,
        prepare,
        execute,
        mintId: () => "out-1",
        clearIfUnchanged,
        log,
      },
      5,
      [0, 0, 1],
    );
    expect(ok).toBe(true);
    await Promise.resolve();
    await Promise.resolve();
    expect(prepare).toHaveBeenCalledWith(
      { documentId: "doc-1", revision: 2 },
      {
        type: "extrude_curve",
        bodyId: "out-1",
        profile: "curve-1",
        frame: expect.objectContaining({ origin: { x: 0, y: 0, z: 3.5 }, normal: { x: 0, y: 0, z: 1 } }),
        distance: 5,
        solid: undefined,
      },
    );
    expect(execute).toHaveBeenCalledWith(
      { documentId: "doc-1", revision: 2 },
      { type: "sweep1", id: "out-1" },
    );
    expect(clearIfUnchanged).toHaveBeenCalledWith({ documentId: "doc-1", revision: 2 });
    expect(log).toHaveBeenCalledWith("result", "ExtrudeCrv: exact result published.");

    const skipMulti = commitExactGumballCurveExtrudeV2(
      {
        selection: () => ({ targets: [], bodies: [], curves: [curveCache, curveCache2] }),
        view: () => view,
        lease: () => ({ documentId: "doc-1", revision: 2 }),
        allowCurve: () => true,
        prepare,
        execute,
        mintId: () => "out-2",
        clearIfUnchanged,
        log,
      },
      5,
      [0, 0, 1],
    );
    expect(skipMulti).toBe(false);
  });
});
