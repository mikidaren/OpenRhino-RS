type CommandInputs = {
  /** Immutable source collection: opening a file replaces it even for reused IDs. */
  source: readonly unknown[];
  curveIds: readonly string[];
  meshIds: readonly string[];
  layer: string;
  units: string;
};

function sameOrder(before: readonly string[], now: readonly string[]) {
  return before.length === now.length && before.every((id, i) => id === now[i]);
}

/** Object order matters for commands such as Loft. */
export function sameCadSelection(
  meshes: readonly string[], curves: readonly string[],
  nextMeshes: readonly string[], nextCurves: readonly string[],
) {
  return sameOrder(meshes, nextMeshes) && sameOrder(curves, nextCurves);
}

/** Call before importing a command, then check synchronously before building.
 * Only the selected ID lists are copied. Eligibility (locks etc.) stays with the caller. */
export function captureCadSelection(read: () => CommandInputs) {
  const { source, curveIds, meshIds, layer, units } = read();
  const curves = [...curveIds], meshes = [...meshIds];
  return () => {
    const now = read();
    return source === now.source && layer === now.layer && units === now.units &&
      sameCadSelection(meshes, curves, now.meshIds, now.curveIds);
  };
}
