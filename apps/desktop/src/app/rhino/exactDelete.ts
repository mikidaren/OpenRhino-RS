import type { DocSnapshot } from "../types";
import type { ExactDocumentRegistry } from "./exactDocument";
import { exactOwnedTarget, exactTargets } from "./exactTargets";
import { captureMeshTargets, type MeshTargetScope } from "./meshTargets";

export type ExactDeleteScope = MeshTargetScope & Pick<DocSnapshot,"archPropsMap">;

/** Synchronous preflight and one patch. A protected member invalidates the
 * entire request; unselected owners and display caches retain identity. */
export function stageExactDelete(registry: ExactDocumentRegistry, scope: ExactDeleteScope) {
  const {sceneMeshes,layers} = scope;
  const targets = captureMeshTargets(scope);
  if (!targets || targets.picked.some(mesh=>!layers.some(layer=>layer.name===mesh.layer))) return null;
  if (registry.scope==="mixed") {
    // The caller has captured the complete live selection. Unselected peers
    // are not targets: do not grant whole-scene mixed deletion or batch it.
    const [mesh]=targets.picked;
    if (!mesh || targets.picked.length!==1 || layers.filter(l=>l.name===mesh.layer).length!==1) return null;
    const target=exactOwnedTarget(registry,sceneMeshes,mesh.id);
    if (!target.eligible || target.source!==mesh || target.owner?.archive.version!=="canonical") return null;
  } else if (!exactTargets(registry,sceneMeshes).eligible) return null;
  const ids = new Set(targets.picked.map(m=>m.id));
  const archPropsMap = {...scope.archPropsMap};
  for (const id of ids) delete archPropsMap[id];
  return {
    exactRegistry: registry.without(ids),
    sceneMeshes: sceneMeshes.filter(m=>!ids.has(m.id)),
    selectedMeshIds: [], selectedCurveIds: [], archPropsMap,
  };
}
