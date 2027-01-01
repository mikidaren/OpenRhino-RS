import type { BlueprintGraph } from "../../types/blueprint";

export const GH_CIRCLE_PLANE_GUID = "807b86e3-be8d-4970-92b5-f8cdcb45b06b";
export const STOCK_CIRCLE_EXPORT = "gh.stock_circle_plane";

/** The standard P/R component differs from Circle CNR and from an
 * ordinary authored TOMO circle. Only lower trusted imported provenance. */
export function projectStockCircles(graph: BlueprintGraph): BlueprintGraph {
  return {
    ...graph,
    nodes: graph.nodes.map(node =>
      node.kind === "curve.circle_plane" && node.params.gh_stock_circle?.kind === "Bool" &&
      node.params.gh_stock_circle.value ? { ...node, kind: STOCK_CIRCLE_EXPORT } : node),
  };
}
