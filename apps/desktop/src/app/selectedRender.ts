// Imports select the whole batch. Index the selection, not the scene, so
// matching meshes retain render order and duplicate IDs remain visible.
export function selectedRenderMeshes<T extends { id: string }>(meshes: readonly T[], ids: readonly string[]): T[] {
  if (!ids.length || !meshes.length) return [];
  if (ids.length === 1) return meshes.filter(m => m.id === ids[0]);
  const selected = new Set(ids);
  return meshes.filter(m => selected.has(m.id));
}
