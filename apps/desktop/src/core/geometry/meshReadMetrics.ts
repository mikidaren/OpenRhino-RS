// Read-only metrics for legacy and imported mesh buffers; not exact B-Rep measurement.
import type { TriMeshData } from "../../types/blueprint";
import { copyPt, type Pt } from "./math";
import { triangleMetrics } from "./triangleMetrics";

export function computeMeshStats(mesh: TriMeshData): {
  vertices: number;
  triangles: number;
  volume: number;
  area: number;
  min: [number, number, number];
  max: [number, number, number];
  center: [number, number, number];
} {
  // Match meshTriangles: incomplete index buffers use sequential triples.
  const { triangles, signedVolume, surfaceArea } = triangleMetrics(
    mesh.positions, mesh.indices.length >= 3 ? mesh.indices : null,
  );
  let min: Pt = [0, 0, 0];
  let max: Pt = [0, 0, 0];
  if (mesh.positions.length > 0) {
    min = [Infinity, Infinity, Infinity];
    max = [-Infinity, -Infinity, -Infinity];
    mesh.positions.forEach((p) => {
      for (let axis = 0; axis < 3; axis += 1) {
        const v = p[axis] as number;
        if (v < (min[axis] as number)) min[axis] = v;
        if (v > (max[axis] as number)) max[axis] = v;
      }
    });
  }
  const center: Pt = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2];
  return {
    vertices: mesh.positions.length,
    triangles,
    volume: signedVolume,
    area: surfaceArea,
    min: copyPt(min),
    max: copyPt(max),
    center: copyPt(center),
  };
}

