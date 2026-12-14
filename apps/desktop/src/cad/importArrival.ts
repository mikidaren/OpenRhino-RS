import type { LayerState } from "../app/types";
import type { CadSceneImportResult } from "./tomoCad";

type XYZ = [number, number, number];
export type ImportBounds = { min: XYZ; max: XYZ };

/** Work only on the incoming, post-conversion batch. Annotations have their
 * own picking/undo semantics; frame their anchors but never put annotation IDs
 * in SelLast's geometry-only receipt. */
export function importArrival(batch: Pick<CadSceneImportResult, "meshes" | "curves" | "annotations">,
  layers: readonly LayerState[]) {
  const masked = new Set(layers.filter(l => l.layerHidden || l.layerLocked).map(l => l.name.toLowerCase()));
  const blocked = (name?: string) => masked.size > 0 && masked.has((name || "0").toLowerCase());
  const selectedMeshIds: string[] = [], selectedCurveIds: string[] = [];
  const min: XYZ = [Infinity, Infinity, Infinity], max: XYZ = [-Infinity, -Infinity, -Infinity];
  function include(x: number, y: number, z: number) {
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) return;
    min[0] = Math.min(min[0], x); min[1] = Math.min(min[1], y); min[2] = Math.min(min[2], z);
    max[0] = Math.max(max[0], x); max[1] = Math.max(max[1], y); max[2] = Math.max(max[2], z);
  }
  for (const m of batch.meshes) {
    if (blocked(m.layer)) continue;
    selectedMeshIds.push(m.id);
    for (const p of m.positions) include(p[0], p[1], p[2]);
  }
  for (const c of batch.curves) {
    if (blocked(c.layer)) continue;
    if (c.id) selectedCurveIds.push(c.id);
    for (const p of c.points) include(p.x, p.y, p.z);
  }
  for (const a of batch.annotations) {
    const mark = a as typeof a & { layer?: string; visible?: boolean };
    if (blocked(mark.layer) || mark.visible === false) continue;
    const at = a.kind === "dot" ? a.position : a.kind === "text" ? a.insertion : null;
    if (at) include(at.x, at.y, at.z);
  }
  const bounds = Number.isFinite(min[0]) ? { min, max } : null;
  return { selectedMeshIds, selectedCurveIds, bounds };
}
