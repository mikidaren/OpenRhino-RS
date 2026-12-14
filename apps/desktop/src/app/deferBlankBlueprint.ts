import type { BlueprintGraph } from "../types/blueprint";
import { EMPTY_GRAPH } from "./constants";

// Only for first mount. Never infer that a loaded graph is disposable from
// its node count: even an apparently empty import must replace old previews.
export function deferBlankBlueprint(graph: BlueprintGraph, native: boolean): boolean {
  return !native && graph === EMPTY_GRAPH &&
    graph.wires.length === 0 && graph.nodes.length === 1 && graph.nodes[0].kind === "event.on_build";
}
