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

function finiteVec3(v: {x:number;y:number;z:number} | undefined): boolean {
  return !!v && Number.isFinite(v.x) && Number.isFinite(v.y) && Number.isFinite(v.z);
}
function exactPartBounds(source: CommittedFitGeometry, scratch: Vector3): Box3 | null {
  const part = new Box3();
  const basis = source.placement;
  if (basis && !(finiteVec3(basis.origin) && finiteVec3(basis.x_axis) && finiteVec3(basis.y_axis) && finiteVec3(basis.normal))) {
    return null;
  }
  for (const points of [source.positions, source.edges ?? []]) {
    if (!Array.isArray(points)) return null;
    for (const pt of points) {
      if (!Array.isArray(pt) || pt.length < 3) return null;
      const [x, y, z] = pt;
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
  const coords = [part.min.x, part.min.y, part.min.z, part.max.x, part.max.y, part.max.z];
  if (!part.isEmpty() && !coords.every(Number.isFinite)) return null;
  return part.isEmpty() ? null : part;
}

/** Display framing bounds, not an authoring or mass-properties result.
 * Derive from committed read packets rather than mutable Three residents:
 * render previews, hidden-for-preview bodies and GPU precision cannot affect them.
 * Reject an invalid record in full without losing valid neighboring bounds. */
export function committedWorldFitBounds(sources: Iterable<CommittedFitGeometry> | null | undefined): Box3 | null {
  if (!sources) return null;
  const world = new Box3();
  const scratch = new Vector3();
  for (const record of sources) {
    const part = exactPartBounds(record, scratch);
    if (part) world.union(part);
  }
  const worldCoords = [world.min.x, world.min.y, world.min.z, world.max.x, world.max.y, world.max.z];
  if (world.isEmpty()) return null;
  if (!worldCoords.every(Number.isFinite)) return null;
  return world;
}
