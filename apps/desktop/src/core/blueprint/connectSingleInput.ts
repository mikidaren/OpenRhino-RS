import type { BlueprintGraph, Wire } from "../../types/blueprint";

/**
 * Apply one validated user drop, never an import/load migration. Both evaluators
 * resolve a single saved source even when its value is a list. Reconnecting a
 * shadowed legacy wire deliberately promotes it without changing its ID.
 */
export function connectSingleInput(graph: BlueprintGraph, candidate: Wire): BlueprintGraph {
  const targetsPin = (wire: Wire) =>
    wire.to_node === candidate.to_node && wire.to_pin === candidate.to_pin;
  const sameSource = (wire: Wire) =>
    wire.from_node === candidate.from_node && wire.from_pin === candidate.from_pin;
  const active = graph.wires.find(targetsPin);
  if (!active) return { ...graph, wires: [...graph.wires, candidate] };
  if (sameSource(active)) return graph;

  const existing = graph.wires.find(wire => targetsPin(wire) && sameSource(wire));
  const wires = graph.wires.filter(wire => !targetsPin(wire) || wire === existing);
  if (!existing) wires.push(candidate);
  return { ...graph, wires };
}
