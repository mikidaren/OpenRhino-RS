import type { CadSceneImportResult } from "./tomoCad";

// Assign collision-free identities to incoming primitives and remap any
// imported block instance / group member references to the final IDs.
export function allocateCadIds(batch: CadSceneImportResult, reserved: Iterable<string | undefined>) {
  const used = new Set(reserved);
  const idMap = new Map<string, string>();
  function assign<T extends { id?: string; name?: string }>(item: T): T {
    if (!item.id) throw new Error("Missing imported CAD object ID");
    const base = item.id;
    let id = base;
    for (let i = 2; used.has(id); i++) id = base + "-" + i;
    used.add(id);
    idMap.set(base, id);
    if (id === base) return item;
    return item.name === base ? { ...item, id, name: id } : { ...item, id };
  }
  const curves = batch.curves.map(assign);
  const meshes = batch.meshes.map(assign);
  const annotations = batch.annotations.map(assign);
  const importedBlockInstances = batch.importedBlockInstances?.map((inst) => {
    let id = inst.id;
    for (let i = 2; used.has(id); i++) id = inst.id + "-" + i;
    used.add(id);
    const objectIds = inst.objectIds.map((oid) => idMap.get(oid) ?? oid);
    return { ...inst, id, instanceId: id, objectIds, memberIds: objectIds };
  });
  const importedGroups = batch.importedGroups?.map((g) => {
    const ids = g.ids.map((oid) => idMap.get(oid) ?? oid);
    return { ...g, ids, memberIds: ids };
  });
  return {
    ...batch,
    curves,
    meshes,
    annotations,
    ...(importedBlockInstances ? { importedBlockInstances } : {}),
    ...(importedGroups ? { importedGroups } : {}),
  };
}
