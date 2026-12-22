import type { EditHit } from "./orderedExactEditV2";

/** Resolve proof-bearing selections at preview and again immediately before
 * execution. Geometry remains in the Rust session, never the viewport mesh. */
export function prepareEdgeSrfV2(id: string, picked: readonly EditHit[]) {
  if (!id.trim() || picked.length < 2 || picked.length > 4)
    throw new Error("EdgeSrf: select two to four exact boundary curves.");
  const boundaries: string[] = [];
  for (const hit of picked) {
    if (!hit.owns() || hit.kind !== "curve" || !hit.id.trim() || boundaries.includes(hit.id))
      throw new Error("EdgeSrf: every boundary must be a distinct live exact curve.");
    boundaries.push(hit.id);
  }
  return { type: "edge_srf" as const, id, boundaries };
}
