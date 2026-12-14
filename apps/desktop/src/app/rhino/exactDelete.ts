import type { DocSnapshot } from "../types";
import type { ExactDocumentRegistry } from "./exactDocument";
import { exactTargets } from "./exactTargets";
import { captureMeshTargets, type MeshTargetScope } from "./meshTargets";

export type ExactDeleteScope = MeshTargetScope & Pick<DocSnapshot,"archPropsMap">;

/** Synchronous preflight and one patch. A protected member invalidates the
 * entire request; unselected owners and display caches retain identity. */
export function stageExactDelete(registry: ExactDocumentRegistry, scope: ExactDeleteScope) {
  const {sceneMeshes,layers} = scope;
  if (!exactTargets(registry,sceneMeshes).eligible) return null;
  const targets = captureMeshTargets(scope);
  if (!targets || targets.picked.some(mesh=>!layers.some(layer=>layer.name===mesh.layer))) return null;
  const ids = new Set(targets.picked.map(m=>m.id));
  const archPropsMap = {...scope.archPropsMap};
  for (const id of ids) delete archPropsMap[id];
  return {
    exactRegistry: registry.without(ids),
    sceneMeshes: sceneMeshes.filter(m=>!ids.has(m.id)),
    selectedMeshIds: [], selectedCurveIds: [], archPropsMap,
  };
}
