import { Matrix4, type LineSegments, type PerspectiveCamera } from "three";
import type { MeshRecord } from "./materials";

// Never change the LOD of a settled view. Only suppress line submissions
// inside this render call; selection, picking and export see the normal model.
const MIN_EDGES = 512;

export function createDenseOrbitPass(records: readonly MeshRecord[]) {
  if (records.length < MIN_EDGES) return;
  const candidates = records.filter(r => r.orbitEdge);
  if (candidates.length < MIN_EDGES) return;
  const identity = new Matrix4();
  const hidden: LineSegments[] = [];
  const selected = new Set<string>();

  return (camera: PerspectiveCamera, height: number, edgePx: number,
          selectedIds: readonly string[], draw: () => void) => {
    // Camera matrices may still describe the previous frame after controls.update().
    camera.updateWorldMatrix(true, false);
    const view = camera.matrixWorldInverse.elements;
    const focal = height * Math.abs(camera.projectionMatrix.elements[5]);
    const limit = Math.min(16, edgePx);
    selected.clear();
    for (const id of selectedIds) selected.add(id);
    try {
      for (const {id,object,orbitEdge:edge} of candidates) {
        if (!edge?.visible || !object.visible || selected.has(id) ||
            !object.matrixWorld.equals(identity) || !edge.matrixWorld.equals(identity)) continue;
        const sphere = object.geometry.boundingSphere;
        if (!sphere) continue;
        const {x,y,z} = sphere.center;
        // Use near-side depth, not radial distance: keep close or zoomed details.
        const depth = -(view[2]*x + view[6]*y + view[10]*z + view[14]) - sphere.radius;
        if (depth > camera.near && sphere.radius * focal < limit * depth) {
          hidden.push(edge);
          edge.visible = false;
        }
      }
      draw();
    } finally {
      for (const edge of hidden) edge.visible = true;
      hidden.length = 0;
    }
  };
}
