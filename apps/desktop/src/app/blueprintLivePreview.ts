import type { EvaluationResult } from "../types/blueprint";

/** Only fresh, declared Rust output addresses may identify a graph node from a visual. */
export function blueprintPreviewNodes(visible: EvaluationResult | null, current: EvaluationResult | null) {
  const byEntity = new Map<string,string>();
  if (!visible || current !== visible || !visible.exactBlueprint?.complete) return byEntity;
  const meshIds = new Set(visible.meshes.map(mesh => mesh.id));
  const ambiguous = new Set<string>();
  for (const {entityId,node} of visible.exactBlueprint.visuals ?? []) {
    if (!meshIds.has(entityId) || ambiguous.has(entityId)) continue;
    if (byEntity.has(entityId)) { byEntity.delete(entityId); ambiguous.add(entityId); }
    else byEntity.set(entityId,node);
  }
  return byEntity;
}

export function accentBlueprintPreview(
  result: EvaluationResult | null, sources: ReadonlyMap<string,string>, selectedNode: string | null,
) {
  if (!result || !selectedNode) return result;
  let changed = false;
  const meshes = result.meshes.map(mesh => {
    if (sources.get(mesh.id) !== selectedNode || mesh.vertexColors?.length) return mesh;
    changed = true;
    return {...mesh,color:[46,213,115] as [number,number,number],opacity:0.9};
  });
  const blueprintVisuals=result.blueprintVisuals?.map(visual=>{
    if(visual.node!==selectedNode)return visual;
    changed=true;return {...visual,accent:true};
  });
  return changed ? {...result,meshes,...(blueprintVisuals&&{blueprintVisuals})} : result;
}
