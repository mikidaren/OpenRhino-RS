import type { CurveDisplayInput } from "./curveDisplayPrefix";

/** Certify the entire ordinary, unbaked Line/Arc render set once per rebuild. */
export function certifyIdleCurveIds(visible: readonly CurveDisplayInput[]): ReadonlySet<string> | undefined {
  if (!visible.length) return;
  const ids = new Set<string>();
  for (const { curve, standalone, isLockedCurve } of visible) {
    if (!standalone || isLockedCurve || !curve.id || ids.has(curve.id) || curve.closed || curve.bakeSource ||
        (curve.kind === "Line" ? curve.points.length !== 2 : curve.kind !== "Arc" || curve.points.length < 2) ||
        !curve.points.every(p => Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z))) return;
    ids.add(curve.id);
  }
  return ids;
}

/** Cache this exact already-painted selection, not a copy or just a count. */
export function idleCurveSelectionStamp(
  certified: ReadonlySet<string> | undefined, selected: readonly string[],
): readonly string[] | undefined {
  return certified && selected.length && selected.every(id => certified.has(id)) ? selected : undefined;
}
