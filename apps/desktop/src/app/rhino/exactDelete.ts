import type { DocSnapshot } from "../types";
import type { ExactDocumentRegistry } from "./exactDocument";
import { captureMeshTargets, type MeshTargetScope } from "./meshTargets";

export type ExactDeleteScope = MeshTargetScope & Pick<DocSnapshot,"archPropsMap">;

// Every restored owner must still pair with exactly one live cache. Mixed
// projects may have ordinary peers, but every exact peer remains canonical.
function hasBoundDirectory(registry:ExactDocumentRegistry, meshes:ExactDeleteScope["sceneMeshes"]) {
  const mixed=registry.scope==="mixed", ids=new Set<string>();
  let paired=0;
  for (const mesh of meshes) {
    if (!mesh.id || ids.has(mesh.id)) return false;
    ids.add(mesh.id);
    const owner=registry.get(mesh.id);
    if (!owner) {
      if (!mixed) return false;
      continue;
    }
    if (mesh.bakeSource || (mixed && (owner.archive.version!=="canonical" ||
        owner.triangleFaceIds.length*3!==mesh.indices.length))) return false;
    paired++;
  }
  return paired===registry.size;
}

/** Synchronous preflight and one patch. A protected member invalidates the
 * entire request; unselected owners and display caches retain identity. */
export function stageExactDelete(registry: ExactDocumentRegistry, scope: ExactDeleteScope) {
  const {sceneMeshes,layers} = scope;
  const targets = captureMeshTargets(scope);
  if (!targets || targets.picked.some(mesh=>!layers.some(layer=>layer.name===mesh.layer))) return null;
  if (!hasBoundDirectory(registry,sceneMeshes)) return null;
  if (registry.scope==="mixed") {
    // The caller has captured the complete live selection. Unselected peers
    // are not targets: do not grant whole-scene mixed deletion or batch it.
    const [mesh]=targets.picked;
    if (!mesh || targets.picked.length!==1 || layers.filter(l=>l.name===mesh.layer).length!==1) return null;
    if (registry.get(mesh.id)?.archive.version!=="canonical") return null;
  }
  const ids = new Set(targets.picked.map(m=>m.id));
  const archPropsMap = {...scope.archPropsMap};
  for (const id of ids) delete archPropsMap[id];
  return {
    exactRegistry: registry.without(ids),
    sceneMeshes: sceneMeshes.filter(m=>!ids.has(m.id)),
    selectedMeshIds: [], selectedCurveIds: [], archPropsMap,
  };
}
