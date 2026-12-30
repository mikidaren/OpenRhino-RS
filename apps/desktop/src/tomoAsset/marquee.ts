import { InstancedMesh, Mesh, Object3D, type Camera, type Vector2 } from "three";
import { meshMarqueeTest } from "../viewport/marqueeMesh";
import type { Instance } from "./archive";

function finite(v: unknown): v is number {
  return typeof v === "number" && Number.isFinite(v);
}

function sanitizePoint(p: Vector2): { x: number; y: number } {
  return {
    x: finite(p?.x) ? p.x : 0,
    y: finite(p?.y) ? p.y : 0,
  };
}

// Work in the originating pane's NDC even when a split pane is resized.
export function marqueeAssets(
  objects: Map<Object3D, Instance[]> | null | undefined,
  camera: Camera,
  start: Vector2,
  end: Vector2,
) {
  const s = sanitizePoint(start as any);
  const e = sanitizePoint(end as any);
  const startV = { x: s.x, y: s.y } as Vector2;
  const endV = { x: e.x, y: e.y } as Vector2;
  const windowSelect = startV.x < endV.x;
  if (!objects || !(objects instanceof Map) || !camera) return [];
  const test = meshMarqueeTest(
    camera,
    { left: -1, top: -1, width: 2, height: 2 },
    {
      left: Math.min(startV.x, endV.x),
      right: Math.max(startV.x, endV.x),
      top: -Math.max(startV.y, endV.y),
      bottom: -Math.min(startV.y, endV.y),
      windowSelect,
    },
  );
  const hits = new Map<string, boolean>();
  // Each batch can represent many occurrences, and several parts can share an owner.
  for (const [root, owners] of objects) {
    if (!(root instanceof Object3D)) continue;
    if (!Array.isArray(owners)) continue;
    try {
      root.updateWorldMatrix(true, true);
    } catch {
      continue;
    }
    root.traverseVisible((mesh) => {
      if (!(mesh instanceof Mesh)) return;
      const geometry = mesh.geometry as any;
      if (!geometry || !geometry.boundingBox && typeof geometry.computeBoundingBox !== "function") return;
      if (!geometry.boundingBox) {
        try {
          geometry.computeBoundingBox();
        } catch {
          return;
        }
      }
      if (!geometry.boundingBox) return;
      const part = mesh instanceof InstancedMesh ? new Mesh(geometry, mesh.material as any) : mesh;
      if (part !== mesh) (part as any).matrixAutoUpdate = false;
      owners.forEach((owner, index) => {
        if (!owner || typeof owner !== "object" || typeof (owner as any).key !== "string") return;
        const key = (owner as any).key;
        if (hits.get(key) === !windowSelect) return;
        if (mesh instanceof InstancedMesh) {
          if (typeof mesh.getMatrixAt !== "function" || index < 0 || index >= mesh.count) return;
          try {
            mesh.getMatrixAt(index, (part as any).matrix);
            (part as any).matrix.premultiply(mesh.matrixWorld);
          } catch {
            return;
          }
        }
        let hit = false;
        try {
          hit = test({ id: key, object: part, box: geometry.boundingBox });
        } catch {
          hit = false;
        }
        hits.set(key, hit);
      });
    });
  }
  return [...hits].filter(([, hit]) => hit).map(([key]) => key);
}