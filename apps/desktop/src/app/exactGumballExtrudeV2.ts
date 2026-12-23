import type { Pt } from "../core/geometry/math";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { ExactBatchSelectionV2 } from "./exactBatchTargetsV2";
import type { ExactCurveConstructionRequestV2 } from "./exactCurveConstructionV2";
import type { PreparedSurfaceV2 } from "./exactSurfacePickToolV2";
import type {
  KernelCurveRenderCacheV2,
  KernelDisplayPlacementV2,
  KernelReadProjectionV2,
} from "./kernelReadProjectionV2";

export interface ExactGumballExtrudePortsV2 {
  selection(): ExactBatchSelectionV2 | undefined;
  view(): KernelReadProjectionV2 | undefined;
  lease(): ExactAuthoringLeaseV2 | undefined;
  allowCurve(id: string): boolean;
  prepare(
    lease: ExactAuthoringLeaseV2,
    request: ExactCurveConstructionRequestV2,
  ): Promise<PreparedSurfaceV2>;
  execute(
    lease: ExactAuthoringLeaseV2,
    command: Readonly<Record<string, unknown>>,
  ): Promise<{ kind: string; code?: string; message?: string }>;
  mintId(): string;
  clearIfUnchanged(lease: ExactAuthoringLeaseV2): void;
  log(kind: "info" | "result" | "error", text: string): void;
}

export function exactGumballSingleCurveIdV2(
  selection: ExactBatchSelectionV2 | undefined,
  allowCurve: (id: string) => boolean,
): string | undefined {
  if (!selection || selection.bodies.length !== 0 || selection.curves.length !== 1) {
    return undefined;
  }
  const id = selection.curves[0].entityId;
  return allowCurve(id) ? id : undefined;
}

export function exactCurveWorldPointsV2(cache: KernelCurveRenderCacheV2): Pt[] {
  const { origin, x_axis, y_axis, normal } = cache.placement;
  return cache.positions.map(([x, y, z]) => [
    origin.x + x_axis.x * x + y_axis.x * y + normal.x * z,
    origin.y + x_axis.y * x + y_axis.y * y + normal.y * z,
    origin.z + x_axis.z * x + y_axis.z * y + normal.z * z,
  ]);
}

export function planeFromAxisV2(
  origin: readonly [number, number, number],
  axis: readonly [number, number, number],
): KernelDisplayPlacementV2 | undefined {
  const len = Math.hypot(axis[0], axis[1], axis[2]);
  if (!Number.isFinite(len) || len <= 1e-9) return undefined;
  const nx = axis[0] / len;
  const ny = axis[1] / len;
  const nz = axis[2] / len;
  const sx = Math.abs(nz) < 0.9 ? 0 : 1;
  const sy = 0;
  const sz = Math.abs(nz) < 0.9 ? 1 : 0;
  // x_axis = normalize(seed x normal)
  let xx = sy * nz - sz * ny;
  let xy = sz * nx - sx * nz;
  let xz = sx * ny - sy * nx;
  const xlen = Math.hypot(xx, xy, xz);
  if (!Number.isFinite(xlen) || xlen <= 1e-9) return undefined;
  xx /= xlen;
  xy /= xlen;
  xz /= xlen;
  // y_axis = normal x x_axis
  const yx = ny * xz - nz * xy;
  const yy = nz * xx - nx * xz;
  const yz = nx * xy - ny * xx;
  return {
    origin: { x: origin[0], y: origin[1], z: origin[2] },
    x_axis: { x: xx, y: xy, z: xz },
    y_axis: { x: yx, y: yy, z: yz },
    normal: { x: nx, y: ny, z: nz },
  };
}

export function commitExactGumballCurveExtrudeV2(
  ports: ExactGumballExtrudePortsV2,
  distance: number,
  axis: readonly [number, number, number],
): boolean {
  const curveId = exactGumballSingleCurveIdV2(ports.selection(), ports.allowCurve);
  if (!curveId) return false;
  const view = ports.view();
  const lease = ports.lease();
  if (!view || !lease || view.documentId !== lease.documentId || view.revision !== lease.revision) {
    return false;
  }
  const cache = view.curveCaches?.find((c) => c.entityId === curveId);
  if (!cache || cache.positions.length < 2) return false;
  const worldPts = exactCurveWorldPointsV2(cache);
  const frame = planeFromAxisV2(worldPts[0], axis);
  if (!frame || !Number.isFinite(distance) || Math.abs(distance) <= 1e-4) return false;

  const bodyId = ports.mintId();
  const request: ExactCurveConstructionRequestV2 = {
    type: "extrude_curve",
    bodyId,
    profile: curveId,
    frame,
    distance,
    solid: undefined,
  };
  void (async () => {
    try {
      const prepared = await ports.prepare(lease, request);
      if (prepared.kind !== "prepared") {
        ports.log("error", `ExtrudeCrv: ${prepared.code}. No geometry changed.`);
        return;
      }
      const result = await ports.execute(lease, prepared.command);
      if (result.kind === "published") {
        ports.clearIfUnchanged(lease);
        ports.log("result", "ExtrudeCrv: exact result published.");
      } else {
        ports.log(
          "error",
          `ExtrudeCrv: ${result.message ?? result.code ?? result.kind}. No mesh fallback was used.`,
        );
      }
    } catch {
      ports.log("error", "ExtrudeCrv: could not verify the edit.");
    }
  })();
  return true;
}
