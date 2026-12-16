import type { TriMeshData } from "../../types/blueprint";
import type { DocumentOwner as ExactOwner } from "./canonicalArchive";
import { ExactDocumentRegistry } from "./exactDocument";

type Candidate = { placedAddition?:boolean|"separatedRect"; owner:ExactOwner; mesh:TriMeshData };

/** Legacy whole-scene commands keep their existing exclusive scope. */
export function exactTargets(registry:ExactDocumentRegistry|null, meshes:TriMeshData[], resizeId?:string, rectLayer?:string) {
  return targets(registry,meshes,resizeId,rectLayer,false);
}

/** A mixed edit can bind only to one unique owner/display pair. Check the
 * full registry pairing before handing the caller this canonical target. */
export function exactOwnedTarget(registry:ExactDocumentRegistry|null, meshes:TriMeshData[], id?:string) {
  return targets(registry,meshes,id,undefined,!!id);
}

export const exactResizeTarget=exactOwnedTarget;

function targets(registry:ExactDocumentRegistry|null,meshes:TriMeshData[],resizeId:string|undefined,
    rectLayer:string|undefined,allowMixed:boolean) {
  const source=resizeId ? meshes.find(m=>m.id===resizeId) : undefined;
  const owner=resizeId ? registry?.get(resizeId) : undefined;
  const mixed=registry?.scope==="mixed";
  const ids=new Set<string>();
  let paired=0;
  const consistent=(!mixed || allowMixed) && meshes.every(m=>{
    if (!m.id || ids.has(m.id)) return false;
    ids.add(m.id);
    const member=registry?.get(m.id);
    if (!member) return mixed;
    paired++;
    return !m.bakeSource && (!mixed || (member.archive.version==="canonical" &&
      member.triangleFaceIds.length*3===m.indices.length));
  }) && paired===(registry?.size ?? 0);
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
