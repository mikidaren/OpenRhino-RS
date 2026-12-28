import * as THREE from "three";
import type { ReferenceImage } from "../core/referenceImage";

const rotation: Record<ReferenceImage["plane"], [number, number, number]> = {
  top: [0, 0, 0], front: [Math.PI / 2, 0, 0], right: [Math.PI / 2, 0, Math.PI / 2],
};

export function referenceBox(image: ReferenceImage): THREE.Box3 {
  const { x, y, z } = image.origin;
  const w = image.width / 2, h = image.height / 2;
  const angle=image.rotationRad??0,c=Math.abs(Math.cos(angle)),s=Math.abs(Math.sin(angle));
  const extents = image.plane === "top" ? [w*c+h*s, w*s+h*c, 0] : image.plane === "front" ? [w, 0, h] : [0, w, h];
  return new THREE.Box3(new THREE.Vector3(x - extents[0], y - extents[1], z - extents[2]), new THREE.Vector3(x + extents[0], y + extents[1], z + extents[2]));
}

interface Entry {
  source: string;
  mesh: THREE.Mesh<THREE.PlaneGeometry, THREE.MeshBasicMaterial>;
  shared: SharedSheet;
  visible: boolean;
}

interface SharedSheet {
  texture: THREE.Texture;
  loaded: boolean;
  users: number;
}

export function createReferencePlanes(scene: THREE.Scene, invalidate?: () => void) {
  const group = new THREE.Group();
  group.name = "Locked raster references";
  scene.add(group);
  const records = new Map<string, Entry>();
  const geometry = new THREE.PlaneGeometry(1, 1);
  const loader = new THREE.TextureLoader();
  // Different placements of a sheet keep separate transforms/materials. Only the
  // immutable image and texture are shared, never across viewport lifetimes.
  // Sampling and sRGB are uniform; flips use mesh scale, not texture UVs.
  const sheets = new Map<string, SharedSheet>();
  const acquire = (source: string): SharedSheet => {
    const existing = sheets.get(source);
    if (existing) {
      existing.users++;
      return existing;
    }
    const texture = loader.load(source, loaded => {
      const sheet = sheets.get(source);
      if (!sheet || sheet.texture !== loaded) {
        // Last placement already disposed this texture. TextureLoader cannot
        // cancel in flight; drop the newly attached image without waking a new document.
        loaded.image = null;
        return;
      }
      sheet.loaded = true;
      for (const entry of records.values()) {
        if (entry.shared === sheet) entry.mesh.visible = entry.visible;
      }
      invalidate?.();
    });
    texture.colorSpace = THREE.SRGBColorSpace;
    const sheet = { texture, loaded: false, users: 1 };
    sheets.set(source, sheet);
    return sheet;
  };
  const remove = (id: string, entry: Entry) => {
    group.remove(entry.mesh);
    entry.mesh.material.dispose();
    if (--entry.shared.users === 0) {
      sheets.delete(entry.source);
      entry.shared.texture.dispose();
    }
    records.delete(id);
  };
  return {
    update(images: readonly ReferenceImage[]) {
      const seen = new Set<string>();
      for (const image of images) {
        // A bound floor is persisted but only the currently shown floor requires a GPU texture.
        if(image.dwgFloorBinding&&!image.visible)continue;
        if (!/^data:image\/(?:png|jpeg);base64,/.test(image.dataUrl)) continue;
        seen.add(image.id);
        let entry = records.get(image.id);
        if (entry && entry.source !== image.dataUrl) { remove(image.id, entry); entry = undefined; }
        if (!entry) {
          const material = new THREE.MeshBasicMaterial({
            transparent: true, depthWrite: false, toneMapped: false,
            polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1,
            side: THREE.FrontSide,
          });
          const mesh = new THREE.Mesh(geometry, material);
          mesh.visible = false;
          mesh.renderOrder = -10;
          mesh.raycast = () => {}; // Underlay, not selectable geometry.
          const shared = acquire(image.dataUrl);
          material.map = shared.texture;
          entry = { source: image.dataUrl, mesh, shared, visible: false };
          records.set(image.id, entry);
          group.add(mesh);
        }
        entry.visible = image.visible;
        entry.mesh.visible = entry.shared.loaded && image.visible;
        entry.mesh.material.opacity = image.opacity;
        entry.mesh.position.set(image.origin.x, image.origin.y, image.origin.z);
        entry.mesh.scale.set(image.flipHorizontal ? -image.width : image.width, image.height, 1);
        entry.mesh.rotation.set(...rotation[image.plane], "ZYX");
        if(image.plane==="top")entry.mesh.rotation.z=image.rotationRad??0;
      }
      for (const [id, entry] of records) if (!seen.has(id)) remove(id, entry);
    },
    dispose() {
      for (const [id, entry] of records) remove(id, entry);
      geometry.dispose();
      scene.remove(group);
    },
  };
}
