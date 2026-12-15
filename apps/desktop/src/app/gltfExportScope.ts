/** glTF/GLB are mesh-only. Never widen an empty or ineligible explicit selection. */
export function gltfExportScope<T extends { id: string }>(
  all: readonly T[], hiddenIds: readonly string[], selectedMeshIds: readonly string[],
  hasCurveSelection: boolean, lockedIds: readonly string[],
): T[] {
  const hidden = new Set(hiddenIds);
  const visible = all.filter(mesh => !hidden.has(mesh.id));
  if (!selectedMeshIds.length && !hasCurveSelection) return visible;
  const selected = new Set(selectedMeshIds), locked = new Set(lockedIds);
  return visible.filter(mesh => selected.has(mesh.id) && !locked.has(mesh.id));
}
