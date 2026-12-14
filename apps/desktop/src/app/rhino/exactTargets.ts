import type { TriMeshData } from "../../types/blueprint";
import type { DocumentOwner as ExactOwner } from "./canonicalArchive";
import { ExactDocumentRegistry } from "./exactDocument";

type Candidate = { placedAddition?:boolean|"separatedRect"; owner:ExactOwner; mesh:TriMeshData };

/** No index fallback. The document may be ordinary or exact, never partially exact. */
export function exactTargets(registry:ExactDocumentRegistry|null, meshes:TriMeshData[], resizeId?:string, rectLayer?:string) {
  const source=resizeId ? meshes.find(m=>m.id===resizeId) : undefined;
  const owner=resizeId ? registry?.get(resizeId) : undefined;
  const consistent=(registry?.size ?? 0)===meshes.length &&
    new Set(meshes.map(m=>m.id)).size===meshes.length &&
    meshes.every(m=>registry?.get(m.id) && !m.bakeSource);
  return {
    source, owner,
    eligible:consistent && (!resizeId || !!(owner && source)),
    stage({mesh,owner:next,placedAddition}:Candidate,transfer?:"workerAck") {
      if (!consistent || mesh.id!==next.shellId || mesh.indices.length!==next.triangleFaceIds.length*3)
        throw Error("Invalid exact scene.");
      if (resizeId) {
        if (!registry || !source || !owner || source.layer!==mesh.layer) throw Error("Missing exact target.");
        return {
          exactRegistry:registry.withReplaced(resizeId,next,transfer),
          sceneMeshes:replaceExactMesh(meshes,mesh),
        };
      }
      if (placedAddition==="separatedRect") {
        if (!registry || registry.size>2 || next.archive.version!=="canonical" ||
            !rectLayer || mesh.layer!==rectLayer) throw Error("Invalid exact rectangle target.");
      } else if (registry && (registry.size!==1 || (next.archive.version!==2 &&
          !(next.archive.version==="canonical" && placedAddition)))) throw Error("Add only a placed ExactBox.");
      return {
        exactRegistry:registry ? registry.withAdded(next) : ExactDocumentRegistry.from([next]),
        sceneMeshes:[...meshes,mesh],
      };
    },
  };
}

/** The same per-ID projection for preview and commit. No candidate replaces its neighbours. */
export function replaceExactMesh(meshes:TriMeshData[], candidate:TriMeshData) {
  return meshes.map(mesh=>mesh.id===candidate.id ? candidate : mesh);
}
