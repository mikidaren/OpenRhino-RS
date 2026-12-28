import { InstancedMesh, Mesh, type Camera, type Object3D, type Vector2 } from "three";
import { meshMarqueeTest } from "../viewport/marqueeMesh";
import type { Instance } from "./archive";

// Work in the originating pane's NDC even when a split pane is resized.
export function marqueeAssets(
  objects: Map<Object3D, Instance[]>,
  camera: Camera,
  start: Vector2,
  end: Vector2,
) {
  const windowSelect = start.x < end.x;
  const test = meshMarqueeTest(
    camera,
    { left: -1, top: -1, width: 2, height: 2 },
    {
      left: Math.min(start.x, end.x),
      right: Math.max(start.x, end.x),
      top: -Math.max(start.y, end.y),
      bottom: -Math.min(start.y, end.y),
      windowSelect,
    },
  );
  const hits = new Map<string, boolean>();
  // Each batch can represent many occurrences, and several parts can share an owner.
  for (const [root, owners] of objects) {
    root.updateWorldMatrix(true, true);
    root.traverseVisible((mesh) => {
      if (!(mesh instanceof Mesh)) return;
      const geometry = mesh.geometry;
      if (!geometry.boundingBox) geometry.computeBoundingBox();
      const part = mesh instanceof InstancedMesh ? new Mesh(geometry, mesh.material) : mesh;
      if (part !== mesh) part.matrixAutoUpdate = false;
      owners.forEach(({ key }, index) => {
        if (hits.get(key) === !windowSelect) return;
        if (mesh instanceof InstancedMesh) {
          mesh.getMatrixAt(index, part.matrix);
          part.matrix.premultiply(mesh.matrixWorld);
        }
        hits.set(key, test({ id: key, object: part, box: geometry.boundingBox! }));
      });
    });
  }
  return [...hits].filter(([, hit]) => hit).map(([key]) => key);
}
