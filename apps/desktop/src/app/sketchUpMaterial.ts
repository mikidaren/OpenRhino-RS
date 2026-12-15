import { ARCH_MATERIALS, defaultArchProps, getArchMaterial } from "../rhino/arch";
import type { ArchMaterialId, ArchObjectProps, TriMeshData } from "../types/blueprint";

export type TrayMaterial = { materialId: ArchMaterialId; name: string; color: string };
export type TrayMaterialEdit = Pick<TrayMaterial, "name" | "color">;
export type TrayMaterialTarget = TrayMaterial & { meshId: string };
type LayerMask = { name: string; layerLocked?: boolean; layerHidden?: boolean };
export type TrayMaterialScope = {
  scene: readonly TriMeshData[];
  arch: Readonly<Record<string, ArchObjectProps>>;
  layers: readonly LayerMask[];
  blocked: ReadonlySet<string>;
};

export function trayEditableMeshes(scope: TrayMaterialScope, ids: readonly string[]): TriMeshData[] {
  if (!ids.length) return [];
  const requested = new Set(ids);
  if (requested.size !== ids.length) return [];
  const unavailable = new Set(scope.layers.filter(l => l.layerHidden || l.layerLocked).map(l => l.name));
  const found = scope.scene.filter(mesh => requested.has(mesh.id));
  if (found.length !== requested.size || new Set(found.map(mesh => mesh.id)).size !== requested.size ||
      found.some(mesh => scope.blocked.has(mesh.id) || unavailable.has(mesh.layer) ||
        mesh.bakeSource || mesh.vertexColors?.length || mesh.heatmapMeta)) return [];
  return found;
}

function hexToRgb(color: string): [number, number, number] | null {
  if (!/^#[0-9a-f]{6}$/i.test(color)) return null;
  return [1, 3, 5].map(i => Number.parseInt(color.slice(i, i + 2), 16)) as [number, number, number];
}

export function describeTrayMaterial(mesh: TriMeshData, props: ArchObjectProps | undefined, zh: boolean): TrayMaterialTarget {
  const preset = getArchMaterial(props?.materialId);
  const visibleHex = "#" + mesh.color.map(v => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0")).join("");
  return { meshId: mesh.id, materialId: preset.id, name: props?.customMaterialName || (zh ? preset.nameZh : preset.name),
    color: props?.customColor && hexToRgb(props.customColor) ? props.customColor : visibleHex };
}

export function stageTrayMaterial(scope: TrayMaterialScope, ids: readonly string[],
  value: TrayMaterial | TrayMaterialEdit) {
  const sources = trayEditableMeshes(scope, ids);
  const rgb = hexToRgb(value.color);
  const name = value.name.trim();
  const preset = "materialId" in value ? ARCH_MATERIALS.find(item => item.id === value.materialId) : undefined;
  if (!sources.length || !rgb || !name || name.length > 100 || /[\u0000-\u001f\u007f]/.test(name) ||
      ("materialId" in value && !preset)) return null;
  const picked = new Set(sources);
  const archPropsMap = { ...scope.arch };
  const sceneMeshes = scope.scene.map(mesh => {
    if (!picked.has(mesh)) return mesh;
    const old = scope.arch[mesh.id] ?? defaultArchProps(mesh);
    archPropsMap[mesh.id] = { ...old, customMaterialName: name, customColor: value.color.toLowerCase(),
      ...(preset ? { materialId: preset.id, customRoughness: preset.roughness,
        customMetalness: preset.metalness, customOpacity: preset.opacity } : {}) };
    return { ...mesh, color: [...rgb] as [number, number, number],
      ...(preset ? { roughness: preset.roughness, metalness: preset.metalness, opacity: preset.opacity } : {}) };
  });
  return { sceneMeshes, archPropsMap };
}
