import type { EmissiveFinish } from "../materials/emission";
import { ARCH_MATERIALS, defaultArchProps, getArchMaterial } from "../rhino/arch";
import type { ArchMaterialId, ArchObjectProps, TriMeshData } from "../types/blueprint";

export type TrayMaterial = { textureId?:string; materialId: ArchMaterialId; name: string; color: string };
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
  value: TrayObjectBrush | TrayMaterialEdit) {
  const sources = trayEditableMeshes(scope, ids);
  const rgb = hexToRgb(value.color);
  const name = value.name.trim();
  const preset = "materialId" in value ? ARCH_MATERIALS.find(item => item.id === value.materialId) : undefined;
  const captured="appearance" in value?value.appearance:undefined;
  if(captured&&[captured.roughness,captured.metalness,captured.opacity].some(v=>typeof v!=="number"||finiteSurface(v)!==v))return null;
  const finish=captured??preset;
  if (!sources.length || !rgb || !name || name.length > 100 || /[\u0000-\u001f\u007f]/.test(name) ||
      ("materialId" in value && !preset)) return null;
  const picked = new Set(sources);
  const archPropsMap = { ...scope.arch };
  const sceneMeshes = scope.scene.map(mesh => {
    if (!picked.has(mesh)) return mesh;
    const old = scope.arch[mesh.id] ?? defaultArchProps(mesh);
    archPropsMap[mesh.id] = { ...old, customMaterialName: name, customColor: value.color.toLowerCase(),
      ...(preset ? { materialId: preset.id } : {}),
      ...(finish ? { customRoughness: finish.roughness,
        customMetalness: finish.metalness, customOpacity: finish.opacity } : {}) };
    return { ...mesh, color: [...rgb] as [number, number, number],
      ...(finish ? { roughness: finish.roughness, metalness: finish.metalness, opacity: finish.opacity } : {}) };
  });
  return { sceneMeshes, archPropsMap };
}

export type TrayObjectBrush = TrayMaterial & {
  /** Rendered surface overrides captured by the explicit eyedropper. */
  appearance?: { roughness:number; metalness:number; opacity:number };
  emission?: EmissiveFinish;
};

const finiteSurface = (value:number|undefined)=>typeof value==="number" && Number.isFinite(value)
  ? Math.max(0,Math.min(1,value)) : undefined;

export function sampleTrayObjectBrush(scope:TrayMaterialScope,id:string,zh:boolean):TrayObjectBrush|null{
  const [mesh]=trayEditableMeshes(scope,[id]);
  if(!mesh)return null;
  const props=scope.arch[id];
  const preset=getArchMaterial(props?.materialId);
  const meaningful=preset.id==="default"?undefined:preset;
  const display=describeTrayMaterial(mesh,props,zh);
  return {
    materialId:display.materialId,name:display.name,color:display.color,
    appearance:{
      roughness:finiteSurface(props?.customRoughness)??finiteSurface(mesh.roughness)??meaningful?.roughness??0.8,
      metalness:finiteSurface(props?.customMetalness)??finiteSurface(mesh.metalness)??meaningful?.metalness??0,
      opacity:finiteSurface(props?.customOpacity)??finiteSurface(mesh.opacity)??meaningful?.opacity??1,
    },
  };
}

/** One hit, one standalone object. No selection, fallback target, or face
 * material: the project currently persists per-mesh surface properties. */
export function stageTrayObjectBrush(scope:TrayMaterialScope,id:string,brush:TrayObjectBrush){
  return stageTrayMaterial(scope,[id],brush);
}

// The Shaded/Rendered viewport clamps translucent surfaces for compositing.
export function sketchUpSwatchOpacity(value:TrayObjectBrush){
  const alpha=value.appearance?.opacity??getArchMaterial(value.materialId).opacity;
  return alpha<1?Math.max(.08,Math.min(.98,alpha)):1;
}
