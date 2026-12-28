import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";

export function duplicateBlueprintSelection(
  graph: BlueprintGraph,
  selection: readonly string[],
  uid: (kind: "node" | "wire") => string,
): { graph: BlueprintGraph; copies: ReadonlyMap<string, string> } {
  const selected = new Set(selection);
  const copies = new Map<string, string>();
  const nodes: NodeInstance[] = [];
  for (const source of graph.nodes) {
    if (!selected.has(source.id)) continue;
    const node = structuredClone(source);
    node.id = uid("node");
    node.position = [source.position[0] + 28, source.position[1] + 28];
    copies.set(source.id, node.id);
    nodes.push(node);
  }
  if (nodes.length === 0) return { graph, copies };

  const wires: Wire[] = [];
  for (const wire of graph.wires) {
    const from = copies.get(wire.from_node);
    const to = copies.get(wire.to_node);
    if (from !== undefined && to !== undefined) {
      wires.push({ ...wire, id: uid("wire"), from_node: from, to_node: to });
    }
  }
  return { graph: { ...graph, nodes: [...graph.nodes, ...nodes], wires: [...graph.wires, ...wires] }, copies };
}
