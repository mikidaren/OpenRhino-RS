import { sameCadSelection } from "./captureCadSelection";

type Selection = { selectedMeshIds: string[]; selectedCurveIds: string[] };
type Candidates = {
  meshes: readonly { id: string }[];
  curves: readonly { id?: string }[];
  hiddenMeshes: readonly string[];
  hiddenCurves: readonly string[];
  lockedMeshes: readonly string[];
  lockedCurves: readonly string[];
};

/** SelAll takes the visible, unlocked objects in source order; SelNone
 * requires no scene enumeration. Even a repeat publishes fresh selection
 * identities to revoke pending picks, but it must not checkpoint the whole
 * model or erase Redo. Component/annotation transitions stay undoable. */
export function planGlobalSelection(current: Selection, transient: boolean, all: Candidates | null) {
  const patch: Selection = { selectedMeshIds: [], selectedCurveIds: [] };
  if (all) {
    const blockedMeshes = new Set([...all.hiddenMeshes, ...all.lockedMeshes]);
    const blockedCurves = new Set([...all.hiddenCurves, ...all.lockedCurves]);
    for (const m of all.meshes) if (!blockedMeshes.has(m.id)) patch.selectedMeshIds.push(m.id);
    for (const c of all.curves) if (c.id && !blockedCurves.has(c.id)) patch.selectedCurveIds.push(c.id);
  }
  const record = transient || !sameCadSelection(current.selectedMeshIds, current.selectedCurveIds,
    patch.selectedMeshIds, patch.selectedCurveIds);
  return { patch, record };
}
