export function computeLayerIsolation(
  targetLayers: ReadonlySet<string>,
  allLayerNames: string[],
): { visibleLayers: string[]; hiddenLayers: string[] } {
  const visibleLayers: string[] = [];
  const hiddenLayers: string[] = [];
  for (const name of allLayerNames ?? []) {
    if (targetLayers.has(name)) visibleLayers.push(name);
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

function without(ids: readonly string[], owned: readonly string[]) {
  const mask = new Set(owned);
  return ids.filter(id => !mask.has(id));
}

/** Remove only hides introduced by this isolation, not earlier/later other hides. */
export function releaseLayerIsolation(current: LayerVisibilityMask, owned: LayerVisibilityMask) {
  return {meshIds:without(current.meshIds,owned.meshIds),curveIds:without(current.curveIds,owned.curveIds)};
}

export function stageLayerIsolation(current: LayerVisibilityMask, excluded: LayerVisibilityMask, previous?: LayerVisibilityMask) {
  const base=previous ? releaseLayerIsolation(current,previous) : current;
  function own(baseIds:readonly string[], excludedIds:readonly string[]) {
    const alreadyHidden=new Set(baseIds);
    return [...new Set(excludedIds.filter(id=>!alreadyHidden.has(id)))];
  }
  const owned={meshIds:own(base.meshIds,excluded.meshIds),curveIds:own(base.curveIds,excluded.curveIds)};
  return {
    owned,
    hidden:{meshIds:[...base.meshIds,...owned.meshIds],curveIds:[...base.curveIds,...owned.curveIds]},
  };
}
