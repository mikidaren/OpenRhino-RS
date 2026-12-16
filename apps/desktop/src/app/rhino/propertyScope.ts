type PropertyCommand = "What" | "Volume" | "Area" | "BoundingBox";
type ObjectId = { id?: string };
type Scope<T,C> = {
  meshes: readonly T[];
  curves: readonly C[];
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
  blockedMeshIds: readonly string[];
  blockedCurveIds: readonly string[];
  requireAreaPreselection?: boolean;
};

/** The presence of an explicit pick, not the number of selected meshes,
 * controls whether a command may fall back to the scene. */
export function planPropertyScope<T extends {id:string},C extends ObjectId>(
  command: PropertyCommand, s: Scope<T,C>,
) {
  if (!s.selectedMeshIds.length && !s.selectedCurveIds.length) {
    if (command === "Area" && s.requireAreaPreselection) return {kind:"requiresPreselection" as const};
    if (!s.meshes.length && !s.curves.length) return {kind:"empty" as const};
    if (command === "What") {
      return {kind:"overview" as const, meshCount:s.meshes.length, curveCount:s.curves.length};
    }
    if (!s.meshes.length) return {kind:"curvesUnsupported" as const, curveCount:s.curves.length};
    return {kind:"measure" as const, meshes:s.meshes, curves:[] as C[], excludedCurves:0};
  }

  const meshIds = new Set(s.selectedMeshIds), curveIds = new Set(s.selectedCurveIds);
  const blockedMeshes = new Set(s.blockedMeshIds), blockedCurves = new Set(s.blockedCurveIds);
  const meshes = s.meshes.filter(m => meshIds.has(m.id) && !blockedMeshes.has(m.id));
  const curves = s.curves.filter(c => !!c.id && curveIds.has(c.id) && !blockedCurves.has(c.id));
  if (!meshes.length && !curves.length) return {kind:"unavailable" as const};
  if (command === "Area" && s.requireAreaPreselection && meshIds.size === 0 && curveIds.size === 1 && curves.length === 1)
    return {kind:"singleAreaCurve" as const, curve:curves[0]!};
  if (command !== "What" && ((command === "BoundingBox" && curveIds.size) || !meshes.length)) {
    return {kind:"curvesUnsupported" as const, curveCount:curveIds.size};
  }
  return {kind:"measure" as const, meshes, curves, excludedCurves:command === "What" ? 0 : curveIds.size};
}
