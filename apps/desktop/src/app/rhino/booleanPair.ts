import { captureMeshTargets, type MeshTargetScope } from "./meshTargets";

/** Legacy Difference consumes scene A minus scene B, not click order or
 * lexicographic IDs. Verify membership separately from assigning roles. */
export function captureBooleanPair(start:MeshTargetScope) {
  if(start.selectedMeshIds.length!==2) return null;
  const request=captureMeshTargets(start);
  if(!request) return null;
  const [a,b]=start.sceneMeshes.filter(m=>request.picked.includes(m));
  if(!a || !b) return null;
  return {a,b,matches:request.matches};
}
