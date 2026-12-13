/** A block's saved insertion frame is independent of its render triangulation.
 * The caller excludes group edits and non-object selection. Placement writes
 * still go through the normal definition/instance validation at commit. */
export function blockObjectAxis(
  instances: readonly {objectIds: readonly string[]; angleDeg:number; scale:number}[],
  meshes: readonly string[], curves: readonly string[],
): number | undefined {
  if (meshes.length !== 1 || curves.length) return;
  const block = instances.find(i => i.objectIds.length === 1 && i.objectIds[0] === meshes[0]);
  if (block && Number.isFinite(block.angleDeg) && Number.isFinite(block.scale) && block.scale > 0)
    return block.angleDeg;
}
