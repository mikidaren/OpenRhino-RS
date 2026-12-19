import type { TriMeshData } from "../../types/blueprint";

type FacePick = {meshId:string; kind:string; controlComponent?:unknown};
type Owner = {shellId:string; archive:{version:number|string}};
type Registry = {scope?:string; get:(id:string)=>Owner|undefined};
export type SketchPullOwner = "ordinary" | "exact" | "denied";

/** Archived v1 registry membership classifies a candidate, never grants a write. */
function archivedFaceOwner(id:string,registry:Registry|null) {
  const owner = registry?.get(id);
  if (!owner) return !registry || registry.scope === "mixed" ? "ordinary" : "ineligible";
  if (owner.shellId !== id) return "ineligible";
  return owner.archive.version === "canonical" ? "canonical" : "legacy-exact";
}

export function rhinoFaceEditOwner(face:FacePick|null,registry:Registry|null) {
  if (!face || face.kind !== "face" || face.controlComponent || !face.meshId) return "no-face";
  return archivedFaceOwner(face.meshId,registry);
}

/** A viewport hit also needs unique current render identity, not just an ID. */
export function sketchPullOwner(registry:Registry|null,meshes:readonly TriMeshData[],hit:TriMeshData):SketchPullOwner {
  if (hit.bakeSource) return "denied";
  let found = false;
  for (const mesh of meshes) {
    if (mesh.id !== hit.id) continue;
    if (found || mesh !== hit) return "denied";
    found = true;
  }
  if (!found) return "denied";
  const owner = archivedFaceOwner(hit.id,registry);
  return owner === "ineligible" ? "denied" : owner === "ordinary" ? "ordinary" : "exact";
}
