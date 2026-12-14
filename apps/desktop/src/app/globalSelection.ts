import { sameCadSelection } from "./captureCadSelection";

type Selection = { selectedMeshIds: string[]; selectedCurveIds: string[] };
type Candidates = {
  meshes: readonly { id: string; layer?: string }[];
  curves: readonly { id?: string; layer?: string }[];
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

/** SelLast is an all-or-nothing creation receipt, not the last scene item.
 * Resolve the ordered IDs against both collections before routing by kind.
 * A missing, ambiguous, locked or hidden member invalidates the whole pick. */
export function planLastSelection(
  current: Selection, transient: boolean, all: Candidates,
  receipt: readonly string[], layers: readonly import("./types").LayerState[],
) {
  const wanted = new Set(receipt);
  if (!receipt.length || wanted.size !== receipt.length) return null;
  const blockedLayers = new Set(layers.filter(l => l.layerHidden || l.layerLocked).map(l => l.name));
  const kinds = new Map<string, "mesh" | "curve">();
  for (const kind of ["mesh", "curve"] as const) {
    for (const item of kind === "mesh" ? all.meshes : all.curves) {
      if (!item.id || !wanted.has(item.id)) continue;
      if (kinds.has(item.id) || (item.layer && blockedLayers.has(item.layer))) return null;
      kinds.set(item.id, kind);
    }
  }
  const meshes: { id: string }[] = [], curves: { id: string }[] = [];
  for (const id of receipt) {
    const kind = kinds.get(id);
    if (!kind) return null;
    (kind === "mesh" ? meshes : curves).push({ id });
  }
  const plan = planGlobalSelection(current, transient, { ...all, meshes, curves });
  return plan.patch.selectedMeshIds.length + plan.patch.selectedCurveIds.length === receipt.length ? plan : null;
}
