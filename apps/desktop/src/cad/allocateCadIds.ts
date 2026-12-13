import type { CadSceneImportResult } from "./tomoCad";

// The DXF reader already flattens INSERTs. Only assign identities to incoming
// primitives; never rekey the existing scene, block members or group references.
export function allocateCadIds(batch: CadSceneImportResult, reserved: Iterable<string | undefined>) {
  const used = new Set(reserved);
  function assign<T extends { id?: string; name?: string }>(item: T): T {
    if (!item.id) throw new Error("Missing imported CAD object ID");
    const base = item.id;
    let id = base;
    for (let i = 2; used.has(id); i++) id = base + "-" + i;
    used.add(id);
    if (id === base) return item;
    return item.name === base ? { ...item, id, name: id } : { ...item, id };
  }
  return {
    ...batch,
    curves: batch.curves.map(assign),
    meshes: batch.meshes.map(assign),
    annotations: batch.annotations.map(assign),
  };
}
