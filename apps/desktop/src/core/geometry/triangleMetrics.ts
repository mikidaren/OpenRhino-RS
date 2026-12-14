import type { TriMeshData } from "../../types/blueprint";

/** Raw arithmetic only. Callers choose the triangle soup fallback (null),
 * count policy and closure gate. Scale area per face to retain CSV rounding. */
export function triangleMetrics(
  positions: TriMeshData["positions"],
  indices: TriMeshData["indices"] | null,
  areaFactor = 1,
) {
  // Local tetrahedron apex avoids cancellation at survey coordinates.
  const origin = positions[0] ?? [0, 0, 0] as const;
  const count = indices ? indices.length : positions.length;
  let validTriangles = 0;
  let surfaceArea = 0;
  let volume6 = 0;
  for (let i = 0; i + 2 < count; i += 3) {
    const a = positions[indices ? indices[i]! : i];
    const b = positions[indices ? indices[i + 1]! : i + 1];
    const c = positions[indices ? indices[i + 2]! : i + 2];
    if (!a || !b || !c) continue;
    validTriangles += 1;
    const ux = (b[0]) - (a[0]);
    const uy = (b[1]) - (a[1]);
    const uz = (b[2]) - (a[2]);
    const vx = (c[0]) - (a[0]);
    const vy = (c[1]) - (a[1]);
    const vz = (c[2]) - (a[2]);
    const cx = uy * vz - uz * vy;
    const cy = uz * vx - ux * vz;
    const cz = ux * vy - uy * vx;
    surfaceArea += (Math.hypot(cx, cy, cz) / 2) * areaFactor;
    volume6 += (a[0] - origin[0]) * cx + (a[1] - origin[1]) * cy + (a[2] - origin[2]) * cz;
  }
  return { validTriangles, triangles: Math.floor(count / 3), surfaceArea, signedVolume: volume6 / 6 };
}
