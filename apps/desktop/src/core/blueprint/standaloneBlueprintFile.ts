import type { BlueprintGraph } from "../../types/blueprint";
import type { Tomo3DCommentGroup } from "../projectIO";

/** Keep the bare graph used by existing .orbp readers; the project codec reads notes at the root. */
export function serializeStandaloneBlueprint(
  graph: BlueprintGraph, commentGroups: readonly Tomo3DCommentGroup[],
): string {
  return JSON.stringify(commentGroups.length ? { ...graph, commentGroups } : graph, null, 2);
}
