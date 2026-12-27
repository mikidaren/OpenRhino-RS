import type { Intersection } from "three";

type Hit = Pick<Intersection, "object" | "distance">;
type EntityType = "mesh" | "curve";
export type FrontHit = { kind: "view" } | { kind: "blocked" } | { kind: "exact" }
  | { kind: "picked"; type: EntityType; id: string };

/**
 * Use fresh, distance-sorted model raycasts (not hover/snap or canvas cues).
 * Include locked and masked geometry: filtering before depth resolution would
 * grant actions on an object behind the one the user actually clicked.
 */
export function frontContextHit(
  meshes: readonly Hit[], curves: readonly Hit[],
  selectable: (type: EntityType, id: string) => boolean,
  rejectCoincidentTargets = false,
): FrontHit {
  const visible = (hit: Hit) => hit.object.visible;
  const mesh = meshes.find(visible);
  const curve = curves.find(visible);
  if (!mesh && !curve) return { kind: "view" };
  const depth = Math.min(mesh?.distance ?? Infinity, curve?.distance ?? Infinity);
  if (!Number.isFinite(depth) || depth < 0) return { kind: "blocked" };

  // Equal depth: prefer curves as in viewport selection, then renderer order.
  // Any unselectable surface sharing that depth makes the target ambiguous.
  let result: FrontHit = { kind: "blocked" };
  for (const [type, hits] of [["curve", curves], ["mesh", meshes]] as const) {
    for (const { object, distance } of hits) {
      if (distance > depth) break;
      if (!object.visible) continue;
      const id: unknown = type === "curve" ? object.userData.curveId : object.userData.meshId;
      if (distance !== depth || typeof id !== "string" || !id.trim() || !selectable(type, id)) {
        return { kind: "blocked" };
      }
      if (result.kind !== "picked") result = { kind: "picked", type, id };
      else if(rejectCoincidentTargets && (result.id!==id || result.type!==type))return {kind:"blocked"};
    }
  }
  return result;
}
