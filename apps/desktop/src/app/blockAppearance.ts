import { ARCH_MATERIALS } from "../rhino/arch";
import { stageBlockMoves } from "./blockMove";
import type { ArchObjectProps, TriMeshData } from "../types/blueprint";

type Appearance = Required<Pick<TriMeshData,"color"|"roughness"|"metalness"|"opacity">>;
type Scene = Parameters<typeof stageBlockMoves>[0] & { archPropsMap: Record<string,ArchObjectProps> };
type Target = {
  editInstanceId:string; selectedMemberId:string; definitionMeshId:string;
  expectedMaterialId:ArchObjectProps["materialId"];
  scope:"all-matching-slot-members";
};
const fail = (error:string) => ({ok:false as const,error});
const unit = (n:number|undefined) => n!==undefined && Number.isFinite(n) && n>=0 && n<=1;
function valid(m:Pick<TriMeshData,keyof Appearance>) {
  return m.color.length===3 && [...m.color].every(v=>Number.isInteger(v)&&v>=0&&v<=255)
    && unit(m.roughness) && unit(m.metalness) && unit(m.opacity) && m.opacity!>=0.02;
}
function unsupported(m:TriMeshData) {
  return !!(m.bakeSource || m.vertexColors || m.heatmapMeta);
}

/** Apply one catalog preset to a confirmed slot and its current members. Run again on
 * the current scene at confirmation. unavailable includes all hidden/locked
 * objects and layers, plus any objects controlled by another live system. */
export function stageBlockAppearance(scene:Scene, target:Target, presetId:ArchObjectProps["materialId"], unavailable:ReadonlySet<string>) {
  const preset = ARCH_MATERIALS.find(m=>m.id===presetId);
  if (!preset || !/^#[a-f0-9]{6}$/i.test(preset.color)) return fail("Unknown material preset.");
  const rgb = parseInt(preset.color.slice(1),16);
  const change:Appearance = {color:[rgb>>16,(rgb>>8)&255,rgb&255],
    opacity:preset.opacity,roughness:preset.roughness,metalness:preset.metalness};
  const active = scene.blockInstances.find(o=>o.id===target.editInstanceId);
  const slot = active?.objectIds.indexOf(target.selectedMemberId) ?? -1;
  const def = scene.blocks.find(d=>d.name===active?.blockName);
  const baseline = def?.meshes[slot];
  if (!ARCH_MATERIALS.some(m=>m.id===target.expectedMaterialId) || target.scope!=="all-matching-slot-members" || !active || !def || def.curves.length || def.meshes.length<2 ||
      !baseline || !baseline.id || baseline.id!==target.definitionMeshId ||
      new Set(def.meshes.map(m=>m.id)).size!==def.meshes.length ||
      def.meshes.some(m=>!m.id || unsupported(m)) || !valid(change) || !valid(baseline))
    return fail("Need an explicit, complete separate mesh slot and full RGB/PBR values.");
  const owners = scene.blockInstances.filter(o=>o.blockName===def.name);
  if (owners.some(o=>o.objectIds.length!==def.meshes.length || unavailable.has(o.id)))
    return fail("Merged, unavailable or unverified block instance.");
  const ids = owners.flatMap(o=>o.objectIds);
  const validated = stageBlockMoves(scene,ids,[0,0,0],unavailable);
  if (!validated.ok) return fail(validated.error);
  const affected = new Set(owners.map(o=>o.objectIds[slot]!));
  for (const id of affected) {
    const m = scene.meshes.find(x=>x.id===id);
    const p = scene.archPropsMap[id];
    if (!m || unsupported(m) || !valid(m) || m.color.some((v,i)=>v!==baseline.color[i]) ||
        m.roughness!==baseline.roughness || m.metalness!==baseline.metalness || m.opacity!==baseline.opacity ||
        !p?.materialId || p.materialId!==target.expectedMaterialId || p.customColor!==undefined ||
        p.customRoughness!==undefined || p.customOpacity!==undefined || p.customMetalness!==undefined)
      return fail("Missing or conflicting appearance, material identity or custom overrides.");
  }
  if (presetId===target.expectedMaterialId && baseline.color.every((v,i)=>v===change.color[i]) && baseline.opacity===change.opacity &&
      baseline.roughness===change.roughness && baseline.metalness===change.metalness)
    return fail("Appearance already matches.");
  const paint = (m:TriMeshData):TriMeshData => ({...m,color:[...change.color],
    opacity:change.opacity,roughness:change.roughness,metalness:change.metalness});
  const blocks = scene.blocks.map(d=>d!==def ? d : {...d,meshes:d.meshes.map((m,i)=>i===slot ? paint(m) : m)});
  const archPropsMap = {...scene.archPropsMap};
  for (const id of affected) archPropsMap[id] = {...archPropsMap[id]!,materialId:preset.id};
  return {ok:true as const,affected:[...affected],preset,change,patch:{blocks,archPropsMap,meshes:scene.meshes.map(m=>affected.has(m.id)?paint(m):m)}};
}
