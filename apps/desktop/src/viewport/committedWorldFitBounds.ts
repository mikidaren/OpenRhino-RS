import { Box3, Vector3 } from "three";
import type { KernelDisplayPlacementV2 } from "../app/kernelReadProjectionV2";

type Point = readonly [number, number, number];

/** Renderer points from a single immutable, committed read record only.
 * World-space curves and v1 caches omit placement. V2 bodies supply it. */
export interface CommittedFitGeometry {
  readonly positions: readonly Point[];
  readonly edges?: readonly Point[];
  readonly placement?: KernelDisplayPlacementV2;
}

function exactPartBounds(source: CommittedFitGeometry, scratch: Vector3): Box3 | null {
  const part = new Box3();
  const basis = source.placement;
  for (const points of [source.positions, source.edges ?? []]) {
    for (const [x, y, z] of points) {
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) return null;
      if (basis) {
        const {origin, x_axis: u, y_axis: v, normal: w} = basis;
        // Apply world translation last, once. Never pack the result in Float32.
        scratch.set(
          origin.x + (x*u.x + y*v.x + z*w.x),
          origin.y + (x*u.y + y*v.y + z*w.y),
          origin.z + (x*u.z + y*v.z + z*w.z),
        );
      } else {
        scratch.set(x, y, z);
      }
      if (!Number.isFinite(scratch.x) || !Number.isFinite(scratch.y) || !Number.isFinite(scratch.z)) return null;
      part.expandByPoint(scratch);
    }
  }
  return part.isEmpty() ? null : part;
}

/** Display framing bounds, not an authoring or mass-properties result.
 * Derive from committed read packets rather than mutable Three residents:
 * render previews, hidden-for-preview bodies and GPU precision cannot affect them.
 * Reject an invalid record in full without losing valid neighboring bounds. */
export function committedWorldFitBounds(sources: Iterable<CommittedFitGeometry>): Box3 | null {
  const world = new Box3();
  const scratch = new Vector3();
  for (const record of sources) {
    const part = exactPartBounds(record, scratch);
    if (part) world.union(part);
  }
  return world.isEmpty() ? null : world;
}
