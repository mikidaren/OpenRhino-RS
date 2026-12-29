import * as T from "three";
import { ARCH_MATERIALS } from "../rhino/arch";
import { mapSurface } from "../materials/mapping";
import { textureById } from "../materials/textures";
import type { Instance } from "./archive";

export type Zone = { label: string; color: string };
// A GLB primitive references one material. Number by first occurrence in the
// immutable definition, never by the random UUIDs of a loaded Three scene.
export function indexZones(meshes: T.Mesh[]) {
  if (!Array.isArray(meshes)) return [];
  const indices = new Map<T.Material, number>();
  const zones: Zone[] = [];
  for (const mesh of meshes) {
    if (!(mesh instanceof T.Mesh)) continue;
    const material = Array.isArray(mesh.material) ? mesh.material[0] : mesh.material;
    if (!(material instanceof T.Material)) continue;
    const m = material as T.MeshStandardMaterial;
    if (typeof m.color?.getHexString !== "function") continue;
    if (!indices.has(m)) {
      indices.set(m, zones.length);
      zones.push({
        label: String(m.name || (mesh.userData && mesh.userData.name) || mesh.name || mesh.parent?.name || "材质"),
        color: "#" + m.color.getHexString(),
      });
    }
    if (!mesh.userData || typeof mesh.userData !== "object") mesh.userData = {};
    mesh.userData.zone = indices.get(m);
  }
  return zones;
}

export function applyFinishes(shape: T.Group, i: Instance, unit: number) {
  if (!shape || !i) return;
  if (!i.finish && !i.color && !i.zones) return;
  if (!Number.isFinite(unit) || unit <= 0) return;
  const overrides = new Map<string, T.MeshStandardMaterial>();
  shape.traverse((child) => {
    if (!(child instanceof T.Mesh)) return;
    const zoneKey = child.userData && child.userData.zone;
    let value: unknown;
    if (i.zones && typeof i.zones === "object" && !Array.isArray(i.zones) && Object.prototype.hasOwnProperty.call(i.zones, zoneKey)) {
      value = (i.zones as any)[zoneKey];
    } else {
      value = i.finish ?? i.color;
    }
    if (typeof value !== "string" || !value) return;
    let mat = overrides.get(value);
    if (!mat) {
      const tile = textureById(value);
      const arch = ARCH_MATERIALS.find((f) => !!f && f.id === value);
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
      if (tile) mapSurface(mat, { ...tile, metresPerUnit: unit });
      overrides.set(value, mat);
    }
    child.material = mat;
  });
}