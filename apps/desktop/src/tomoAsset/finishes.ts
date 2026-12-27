import * as T from "three";
import { ARCH_MATERIALS } from "../rhino/arch";
import { mapSurface } from "../materials/mapping";
import { textureById } from "../materials/textures";
import type { Instance } from "./archive";

export type Zone = { label: string; color: string };
// A GLB primitive references one material. Number by first occurrence in the
// immutable definition, never by the random UUIDs of a loaded Three scene.
export function indexZones(meshes: T.Mesh[]) {
  const indices = new Map<T.Material, number>();
  const zones: Zone[] = [];
  for (const mesh of meshes) {
    const m = mesh.material as T.MeshStandardMaterial;
    if (!indices.has(m)) {
      indices.set(m, zones.length);
      zones.push({
        label: m.name || mesh.userData.name || mesh.name || mesh.parent?.name || "材质",
        color: "#" + m.color.getHexString(),
      });
    }
    mesh.userData.zone = indices.get(m);
  }
  return zones;
}

export function applyFinishes(shape: T.Group, i: Instance, unit: number) {
  if (!i.finish && !i.color && !i.zones) return;
  const overrides = new Map<string, T.MeshStandardMaterial>();
  shape.traverse((child) => {
    if (!(child instanceof T.Mesh)) return;
    const value = i.zones?.[child.userData.zone] ?? i.finish ?? i.color;
    if (!value) return;
    let mat = overrides.get(value);
    if (!mat) {
      const tile = textureById(value);
      const arch = ARCH_MATERIALS.find((f) => f.id === value);
      if (!tile && !arch && !value.startsWith("#")) return;
      mat = new T.MeshStandardMaterial({
        color: tile?.color ?? arch?.color ?? value,
        roughness: tile?.roughness ?? arch?.roughness ?? 0.55,
        metalness: tile?.metalness ?? arch?.metalness ?? 0,
        opacity: arch?.opacity ?? 1,
        transparent: !!arch?.transparent,
        side: T.DoubleSide,
      });
      mat.userData.tomoAssetOverride = true;
      if (tile) mapSurface(mat, { ...tile, metres: tile.metres / unit });
      overrides.set(value, mat);
    }
    child.material = mat;
  });
}
