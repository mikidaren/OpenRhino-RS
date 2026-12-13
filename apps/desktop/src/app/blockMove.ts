import { stageBlockPlacement } from "./blockPlacement";
import { stageMultiMeshMove } from "./multiMeshMove";
import type { TriMeshData } from "../types/blueprint";

/** Stage whole, single-mesh block translations before pushing any Undo.
 * The ordinary Move bake consumes these world meshes, not a second transform.
 * No owner changes for free geometry, partial edits, copies or group editing. */
export function stageBlockMoves(
  scene: Parameters<typeof stageBlockPlacement>[0], targets: readonly string[],
  translate: [number,number,number], unavailable: ReadonlySet<string>, wholeMove = false,
) {
  const selected = new Set(targets);
  const moved = new Map<string,TriMeshData>();
  let next = scene;
  for (const owner of scene.blockInstances) {
    if (wholeMove && owner.objectIds.length > 1 && owner.objectIds.some(id=>selected.has(id))) {
      const result = stageMultiMeshMove(next,owner,selected,translate,unavailable);
      if (!result.ok) return result;
      next = result.next;
      for (const mesh of result.changed) moved.set(mesh.id,mesh);
      continue;
    }
    const id = owner.objectIds[0];
    if (!id || owner.objectIds.length !== 1 || !selected.has(id)) continue;
    const result = stageBlockPlacement(next, owner.id, {
      mode: "translate", translate, pivot: [0,0,0], scale: [1,1,1], rotateDeg: [0,0,0],
    }, unavailable);
    if (!result.ok) return result;
    next = result.next;
    moved.set(id, next.meshes.find(m => m.id === id)!);
  }
  return { ok: true as const, moved, patch: moved.size ? { blockInstances: next.blockInstances } : {} };
}
