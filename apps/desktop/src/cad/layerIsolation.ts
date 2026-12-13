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
