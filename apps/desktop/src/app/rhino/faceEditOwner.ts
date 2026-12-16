type FacePick = {meshId:string; kind:string; controlComponent?:unknown};
type Owner = {shellId:string; archive:{version:number|string}};
type Registry = {scope?:string; get:(id:string)=>Owner|undefined};

/** A v9 registry authorizes only its own display meshes, not the whole
 * document. Invalid/mismatched ownership must never fall through to mesh edits. */
export function rhinoFaceEditOwner(face:FacePick|null, registry:Registry|null) {
  if (!face || face.kind !== "face" || face.controlComponent || !face.meshId) return "no-face";
  if (!registry) return "ordinary";
  const owner = registry.get(face.meshId);
  if (!owner) return registry.scope === "mixed" ? "ordinary" : "ineligible";
  if (owner.shellId !== face.meshId) return "ineligible";
  return owner.archive.version === "canonical" ? "canonical" : "legacy-exact";
}
