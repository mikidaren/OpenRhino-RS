export function computeLayerIsolation(
  targetLayers: ReadonlySet<string> | null | undefined,
  allLayerNames: string[] | null | undefined,
): { visibleLayers: string[]; hiddenLayers: string[] } {
  const visibleLayers: string[] = [];
  const hiddenLayers: string[] = [];
  const targets = targetLayers instanceof Set ? targetLayers : new Set<string>();
  for (const name of allLayerNames ?? []) {
    if (targets.has(name)) visibleLayers.push(name);
    else hiddenLayers.push(name);
  }
  return { visibleLayers, hiddenLayers };
}

export interface LayerVisibilityMask {
  readonly meshIds: readonly string[];
  readonly curveIds: readonly string[];
}
export interface LayerIsolationState extends LayerVisibilityMask {
  readonly session: object;
}

function without(ids: readonly string[] | null | undefined, owned: readonly string[] | null | undefined) {
  const mask = new Set(owned ?? []);
  return (ids ?? []).filter((id) => !mask.has(id));
}

/** Remove only hides introduced by this isolation, not earlier/later other hides. */
export function releaseLayerIsolation(current: LayerVisibilityMask | null | undefined, owned: LayerVisibilityMask | null | undefined) {
  return {
    meshIds: without(current?.meshIds, owned?.meshIds),
    curveIds: without(current?.curveIds, owned?.curveIds),
  };
}

export function stageLayerIsolation(current: LayerVisibilityMask | null | undefined, excluded: LayerVisibilityMask | null | undefined, previous?: LayerVisibilityMask | null) {
  const safeCurrent: LayerVisibilityMask = current ?? { meshIds: [], curveIds: [] };
  const safeExcluded: LayerVisibilityMask = excluded ?? { meshIds: [], curveIds: [] };
  const base = previous ? releaseLayerIsolation(safeCurrent, previous) : safeCurrent;
  function own(baseIds: readonly string[] | null | undefined, excludedIds: readonly string[] | null | undefined) {
    const alreadyHidden = new Set(baseIds ?? []);
    return [...new Set((excludedIds ?? []).filter((id) => !alreadyHidden.has(id)))];
  }
  const owned = {
    meshIds: own(base.meshIds, safeExcluded.meshIds),
    curveIds: own(base.curveIds, safeExcluded.curveIds),
  };
  return {
    owned,
    hidden: { meshIds: [...(base.meshIds ?? []), ...owned.meshIds], curveIds: [...(base.curveIds ?? []), ...owned.curveIds] },
  };
}
