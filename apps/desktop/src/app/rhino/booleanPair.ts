import { conformBoxShell } from "../../core/geometry/conformBoxShell";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { hasClosedTriangleShell } from "../../core/meshVolumeGate";
import type { TriMeshData } from "../../types/blueprint";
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

/** Solid-command publication gate, not an arbitrary CSG verification. A
 * renderable triangle set can still be open after the bounded seam repair. */
export function verifiedSolidBooleanResult(raw: TriMeshData): TriMeshData | null {
  const candidate = conformBoxShell(raw) ?? raw;
  if (!hasClosedTriangleShell(candidate)) return null;
  const {signedVolume} = triangleMetrics(candidate.positions, candidate.indices);
  return Number.isFinite(signedVolume) && signedVolume > 0 ? candidate : null;
}
