import type {TriMeshData} from "../../types/blueprint";

type Registry = {readonly scope?:"exclusive"|"mixed"; get(id:string):unknown};
export type SketchPullOwner = "ordinary"|"exact"|"denied";

/** Route only the selected render record. Mixed membership is explicit;
 * a missing owner in an exclusive document is not an ordinary mesh. */
export function sketchPullOwner(registry:Registry|null,meshes:readonly TriMeshData[],hit:TriMeshData):SketchPullOwner {
  if(hit.bakeSource)return "denied";
  let found=false;
  for(const mesh of meshes) {
    if(mesh.id!==hit.id)continue;
    if(found||mesh!==hit)return "denied";
    found=true;
  }
  if(!found)return "denied";
  if(registry?.get(hit.id))return "exact";
  return !registry||registry.scope==="mixed"?"ordinary":"denied";
}
