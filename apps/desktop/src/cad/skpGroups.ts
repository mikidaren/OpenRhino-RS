import type { OpenRhinoObjectGroup } from "../core/projectIO";
import type { SkpSceneImportResult } from "./skpExchange";

/** Map each emitted occurrence once, after allocateCadIds. These are ordinary
 * independent groups, not reusable component definitions or local transforms. */
export function skpGroups(
  batch: Pick<SkpSceneImportResult, "meshes" | "curves">,
  owners: SkpSceneImportResult["owners"],
  existing: readonly OpenRhinoObjectGroup[],
): OpenRhinoObjectGroup[] {
  if (!owners?.length) return [];
  const names = new Set(existing.map(g => g.name.trim().toLowerCase()));
  const suffix = new Map<string, number>();
  const paths = new Set<string>();
  const claimed = new Set<string>();
  const groups: OpenRhinoObjectGroup[] = [];
  for (const owner of owners) {
    if (!owner.path || paths.has(owner.path)) throw Error("Duplicate or missing SKP occurrence.");
    paths.add(owner.path);
    const members = new Set<string>();
    const add = (id?: string) => {
      if (!id || claimed.has(id)) throw Error("Missing or overlapping SKP occurrence member.");
      members.add(id);
    };
    for (const i of owner.meshIndices) add(batch.meshes[i]?.id);
    for (const i of owner.curveIndices) add(batch.curves[i]?.id);
    for (const id of members) claimed.add(id);
    if (members.size < 2) continue;
    const base = owner.name.trim() || "SketchUp";
    const key = base.toLowerCase();
    let name = base, n = suffix.get(key) ?? 2;
    while (names.has(name.toLowerCase())) name = base + " (" + n++ + ")";
    names.add(name.toLowerCase());
    suffix.set(key, n);
    groups.push({ name, ids: [...members] });
  }
  return groups;
}
