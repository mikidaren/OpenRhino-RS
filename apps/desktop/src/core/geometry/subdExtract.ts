import type { TriMeshData } from "../../types/blueprint";
import { copyPt } from "./math";
import { subdCageToMesh, subdivisionEdgeKey, type SubDCage } from "./subd";

export interface SubDExtractionOptions {
  /** App resolves Rhino-style current/input layer before calling. Defaults to input layer. */
  layer?: string;
}

/**
 * Extract the original control vertices as a connected editable mesh. The
 * renderer stores triangles, so retain source polygon edges separately and
 * never expose a triangulation diagonal as an authored control edge.
 */
export function extractSubDControlPolygon(
  cage: SubDCage,
  id: string,
  options: SubDExtractionOptions = {},
): TriMeshData {
  const mesh = subdCageToMesh({ ...cage, smooth: true, level: 0 }, id);
  const seen = new Set<string>();
  for (const face of cage.faces) {
    if (face.length < 3) continue;
    for (let i = 0; i < face.length; i += 1) {
      const a = face[i], b = face[(i + 1) % face.length];
      const key = subdivisionEdgeKey(a, b);
      if (seen.has(key)) continue;
      seen.add(key);
      mesh.edges.push(copyPt(cage.vertices[a]), copyPt(cage.vertices[b]));
    }
  }
  mesh.name = `Control polygon of ${cage.name}`;
  mesh.layer = options.layer ?? cage.layer;
  return mesh;
}

/** Bake TOMO3D's smooth SubD render mesh, independent of box-display mode. */
export function extractSubDRenderMesh(
  cage: SubDCage,
  id: string,
  options: SubDExtractionOptions = {},
): TriMeshData {
  const mesh = subdCageToMesh({ ...cage, smooth: true }, id);
  mesh.name = `Render mesh of ${cage.name}`;
  mesh.layer = options.layer ?? cage.layer;
  return mesh;
}
