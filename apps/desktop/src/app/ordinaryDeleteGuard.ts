import type { LayerState } from "./types";

type ObjectMask = {
  hiddenMeshIds: readonly string[];
  lockedMeshIds: readonly string[];
  hiddenCurveIds: readonly string[];
  lockedCurveIds: readonly string[];
  layers: readonly LayerState[];
};

/** Treat legacy selections as untrusted. Only actual blocked IDs matter:
 * a partially masked layer need not make its other objects undeletable. */
export function stageOrdinaryDelete(
  selectedIds: ReadonlySet<string>, mask: ObjectMask,
) {
  const unavailable = new Set([
    ...mask.hiddenMeshIds, ...mask.lockedMeshIds,
    ...mask.hiddenCurveIds, ...mask.lockedCurveIds,
  ]);
  for (const layer of mask.layers) {
    for (const owner of [layer.layerHidden, layer.layerLocked]) {
      for (const id of owner?.meshIds ?? []) unavailable.add(id);
      for (const id of owner?.curveIds ?? []) unavailable.add(id);
    }
  }
  for (const id of selectedIds) {
    if (unavailable.has(id)) return {ok:false as const};
  }
  return {ok:true as const,unavailable};
}
