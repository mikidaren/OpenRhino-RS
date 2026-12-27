import { Mesh, Texture, type BufferGeometry, type Material } from "three";
import type { Model } from "./model";

// Cloning the scene hierarchy shares buffers and source materials across instances.
export function releaseOverrides(meshes: Mesh[]) {
  const overrides = new Set<Material>();
  for (const mesh of meshes) {
    const m = mesh.material as Material;
    if (m.userData.tomoAssetOverride) overrides.add(m);
  }
  overrides.forEach((m) => m.dispose());
}

export function releaseDefinition(model: Model) {
  const buffers = new Set<BufferGeometry>(),
    materials = new Set<Material>(),
    textures = new Set<Texture>();
  for (const root of new Set([model.root, model.proxy])) {
    root.traverse((node) => {
      if (!(node instanceof Mesh)) return;
      buffers.add(node.geometry);
      materials.add(node.material);
    });
  }
  buffers.forEach((g) => g.dispose());
  for (const material of materials) {
    for (const v of Object.values(material)) if (v instanceof Texture) textures.add(v);
    material.dispose();
  }
  const images = new Set<ImageBitmap>();
  for (const texture of textures) {
    if (texture.image?.close) images.add(texture.image);
    texture.dispose();
  }
  images.forEach((image) => image.close());
}
