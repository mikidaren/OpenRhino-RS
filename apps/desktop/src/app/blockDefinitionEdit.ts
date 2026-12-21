import { bindBlockInstanceSlots } from "./blockInstanceAliases";
import {transformMeshLocal} from "../api/bridge";
import type {CurveData,TriMeshData} from "../types/blueprint";
import type {BlockDef, BlockInstance} from "./appHelpers";
import {curveTransform} from "./curveAffine";
import type {CurveTransformOptions, Pt} from "./types";

type Geometry={sceneMeshes:TriMeshData[];sceneCurves:CurveData[]};
type Scene=Geometry & {blocks:BlockDef[];blockInstances:BlockInstance[]};
type GeometryById={kind:"mesh";value:TriMeshData}|{kind:"curve";value:CurveData};
const indexOf = ({sceneMeshes,sceneCurves}:Geometry) => new Map<string,GeometryById>([
  ...sceneMeshes.map((value) => [value.id,{kind:"mesh",value}] as const),
  ...sceneCurves.flatMap((value) => value.id ? [[value.id,{kind:"curve",value}] as const] : []),
]);
const stagePlacement = (def:BlockDef, instance:BlockInstance, invert:boolean):CurveTransformOptions => {
  const src = invert ? instance.insertion : def.basePoint, dst = invert ? def.basePoint : instance.insertion;
  const k = invert ? 1/instance.scale : instance.scale;
  const translate = src.map((p,i) => dst[i]! - p) as Pt;
  return {pivot:src,translate,scale:[k,k,k],rotateDeg:[0,0,invert ? -instance.angleDeg : instance.angleDeg]};
};
function transform(entry:GeometryById, options:CurveTransformOptions):GeometryById {
  return entry.kind === "mesh"
    ? {kind:"mesh",value:transformMeshLocal(entry.value,options)}
    : {kind:"curve",value:curveTransform(entry.value,options)};
}

/** Apply one already-admitted member edit in definition coordinates, then map
 * corresponding objects back out through each instance's own placement. */
export function stageBlockDefinitionEdit(
  scene:Scene, sourceId:string, next:Geometry, unavailable:ReadonlySet<string> = new Set(),
) {
  const source = scene.blockInstances.find(i => i.id === sourceId);
  const definition = source && scene.blocks.find(b => b.name === source.blockName);
  if (!source || !definition) return null;
  const siblings = scene.blockInstances.filter(i => i.blockName === source.blockName);
  const before = indexOf(scene), after = indexOf(next);
  const members = source.objectIds.map(id => before.get(id));
  if (members.length !== definition.meshes.length+definition.curves.length || members.some(v => !v) ||
      siblings.some(s => s.objectIds.length !== members.length || !Number.isFinite(s.scale) || s.scale <= 0)) return null;
  const changed = source.objectIds.map((id, i) => after.get(id)?.value !== members[i]?.value);
  if (!changed.some(Boolean)) return null;
  const remove = source.objectIds.map(id => !after.has(id));
  if (remove.every(Boolean)) return null;
  const deleted = new Set<string>(), modified = new Map<string,GeometryById>();
  const meshes:TriMeshData[] = [], curves:CurveData[] = [];
  const srcTransform = stagePlacement(definition,source,true);
  for (let i=0;i<members.length;i++) {
    const original=members[i]!;
    const sourceMember = after.get(source.objectIds[i]!);
    if (sourceMember?.kind && original.kind !== sourceMember.kind) return null;
    for (const instance of siblings) {
      const id=instance.objectIds[i]!;
      if (before.get(id)?.kind !== original.kind || (changed[i] && unavailable.has(id))) return null;
    }
    if (!sourceMember) {
      siblings.forEach(inst=>deleted.add(inst.objectIds[i]!));
      continue;
    }
    const local = transform(sourceMember,srcTransform);
    if (local.kind === "mesh") meshes.push(local.value); else curves.push(local.value);
    if (!changed[i]) continue;
    for (const sibling of siblings) {
      if (sibling === source) continue;
      const id = sibling.objectIds[i]!;
      const previous = before.get(id)!;
      const projected = transform(local, stagePlacement(definition,sibling,false));
      const placement = {id,name:previous.value.name ?? projected.value.name ?? id,layer:previous.value.layer ?? projected.value.layer ?? "Default"};
      modified.set(id, projected.kind === "mesh"
        ? {kind: "mesh", value: {...projected.value,...placement}}
        : {kind: "curve", value: {...projected.value,...placement}});
    }
  }
  const sceneMeshes = next.sceneMeshes.filter(m => !deleted.has(m.id)).map(m => {
    const updated=modified.get(m.id); return updated?.kind==="mesh" ? updated.value : m;
  });
  const sceneCurves = next.sceneCurves.filter(c => !c.id || !deleted.has(c.id)).map(c => {
    const updated=c.id ? modified.get(c.id) : undefined;return updated?.kind==="curve" ? updated.value : c;
  });
  return {patch:{
    sceneMeshes,sceneCurves,blocks:scene.blocks.map(d=>d===definition?{...d,meshes,curves}:d),
    blockInstances:scene.blockInstances.map(inst=>siblings.includes(inst)
      ? bindBlockInstanceSlots(inst,inst.id,inst.objectIds.filter((_,i)=>!remove[i])) : inst),
  },deleted};
}

export function stageBlockMemberMove(scene:Scene,sourceId:string,ids:readonly string[],translate:Pt,
  unavailable:ReadonlySet<string>) {
  const source=scene.blockInstances.find(i=>i.id===sourceId), targets=new Set(ids);
  if (!source || !targets.size || [...targets].some(id=>!source.objectIds.includes(id))) return null;
  const delta={translate};
  return stageBlockDefinitionEdit(scene,sourceId,{
    sceneMeshes:scene.sceneMeshes.map(m=>targets.has(m.id)?transformMeshLocal(m,delta):m),
    sceneCurves:scene.sceneCurves.map(c=>c.id&&targets.has(c.id)?curveTransform(c,delta):c),
  },unavailable);
}
