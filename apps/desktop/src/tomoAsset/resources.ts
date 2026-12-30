import { Mesh, Texture, type BufferGeometry, type Material } from "three";
import type { Model } from "./model";

// Cloning the scene hierarchy shares buffers and source materials across instances.
export function releaseOverrides(meshes: Mesh[] | null | undefined) {
  if (!Array.isArray(meshes)) return;
  const overrides = new Set<Material>();
  for (const mesh of meshes) {
    if (!(mesh instanceof Mesh)) continue;
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const m of mats) {
      if (m && (m as any).userData?.tomoAssetOverride) overrides.add(m as Material);
    }
  }
  for (const m of overrides) m.dispose();
}

export function releaseDefinition(model: Model | null | undefined) {
  if (!model || typeof model !== "object") return;
  const roots = new Set<any>();
  if (model.root) roots.add(model.root);
  if (model.proxy) roots.add(model.proxy);
  const buffers = new Set<BufferGeometry>(),
    materials = new Set<Material>(),
    textures = new Set<Texture>();
  for (const root of roots) {
    if (!root || typeof root.traverse !== "function") continue;
    root.traverse((node: any) => {
      if (!(node instanceof Mesh)) return;
      if (node.geometry) buffers.add(node.geometry);
      const mats = Array.isArray(node.material) ? node.material : [node.material];
      for (const m of mats) if (m) materials.add(m);
    });
  }
  for (const g of buffers) if (typeof g?.dispose === "function") g.dispose();
  for (const material of materials) {
    if (!material) continue;
    for (const v of Object.values(material)) if (v instanceof Texture) textures.add(v);
    if (typeof material.dispose === "function") material.dispose();
  }
  const images = new Set<ImageBitmap>();
  for (const texture of textures) {
    if ((texture as any)?.image?.close) images.add((texture as any).image);
    if (typeof texture?.dispose === "function") texture.dispose();
  }
  for (const image of images) image.close();
}