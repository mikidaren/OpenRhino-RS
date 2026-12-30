import type { Tomo3DObjectGroup } from "../core/projectIO";
import type { SkpSceneImportResult } from "./skpExchange";

/** Map each emitted occurrence once, after allocateCadIds. These are ordinary
 * independent groups, not reusable component definitions or local transforms. */
export function skpGroups(
  batch: Pick<SkpSceneImportResult, "meshes" | "curves">,
  owners: SkpSceneImportResult["owners"],
  existing: readonly Tomo3DObjectGroup[],
): Tomo3DObjectGroup[] {
  if (!owners?.length) return [];
  const safeExisting = Array.isArray(existing) ? existing : [];
  const meshes = Array.isArray(batch?.meshes) ? batch.meshes : [];
  const curves = Array.isArray(batch?.curves) ? batch.curves : [];
  const names = new Set(safeExisting.map(g => String(g?.name ?? "").trim().toLowerCase()));
  const suffix = new Map<string, number>();
  const paths = new Set<string>();
  const claimed = new Set<string>();
  const groups: Tomo3DObjectGroup[] = [];
  for (const owner of owners) {
    if (!owner || typeof owner !== "object" || !owner.path) throw new Error("Duplicate or missing SKP occurrence.");
    if (paths.has(owner.path)) throw new Error("Duplicate or missing SKP occurrence.");
    paths.add(owner.path);
    const members = new Set<string>();
    const add = (id?: string) => {
      if (!id || claimed.has(id)) throw new Error("Missing or overlapping SKP occurrence member.");
      members.add(id);
    };
    const meshIndices = Array.isArray(owner.meshIndices) ? owner.meshIndices : [];
    const curveIndices = Array.isArray(owner.curveIndices) ? owner.curveIndices : [];
    for (const i of meshIndices) add(meshes[i]?.id);
    for (const i of curveIndices) add(curves[i]?.id);
    for (const id of members) claimed.add(id);
    if (members.size < 2) continue;
    const base = String(owner.name ?? "").trim() || "SketchUp";
    const key = base.toLowerCase();
    let name = base, n = suffix.get(key) ?? 2;
    while (names.has(name.toLowerCase())) name = base + " (" + n++ + ")";
    names.add(name.toLowerCase());
    suffix.set(key, n);
    groups.push({ name, ids: [...members] });
  }
  return groups;
}
