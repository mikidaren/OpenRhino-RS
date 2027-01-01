import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";

export function selectedBlueprintParts(graph: BlueprintGraph, selection: readonly string[]) {
  const selected = new Set(selection);
  const nodes = graph.nodes.filter(node => selected.has(node.id));
  const live = new Set(nodes.map(node => node.id));
  const wires = graph.wires.filter(wire => live.has(wire.from_node) && live.has(wire.to_node));
  return { nodes, wires };
}

/** Instantiate an authored subgraph in the target, preserving ordered internal wires
 * and rebinding typed topology references without inheriting document-level ownership. */
export function insertBlueprintParts(
  graph: BlueprintGraph,
  source: {nodes: readonly NodeInstance[]; wires: readonly Wire[]},
  uid: (kind: "node" | "wire") => string,
  offset: readonly [number, number],
  retainLiveExternalReferences: boolean,
): { graph: BlueprintGraph; copies: ReadonlyMap<string, string>; omittedReferences: number } {
  const copies = new Map<string, string>();
  for (const node of source.nodes) copies.set(node.id, uid("node"));
  if (copies.size === 0) return { graph, copies, omittedReferences: 0 };
  const live = retainLiveExternalReferences ? new Set(graph.nodes.map(node => node.id)) : new Set<string>();
  let omittedReferences = 0;
  const nodes = source.nodes.map(sourceNode => {
    const node = structuredClone(sourceNode);
    node.id = copies.get(sourceNode.id)!;
    node.position = [sourceNode.position[0] + offset[0], sourceNode.position[1] + offset[1]];
    for (const param of Object.values(node.params)) {
      if (param.kind !== "EdgeRefs" && param.kind !== "FaceRefs" && param.kind !== "VertexRefs") continue;
      param.value = param.value.flatMap(ref => {
        const local = copies.get(ref.source_node);
        if (local !== undefined) return [{...ref, source_node: local}];
        if (live.has(ref.source_node)) return [ref];
        omittedReferences++;
        return [];
      });
    }
    return node;
  });
  const wires: Wire[] = [];
  for (const wire of source.wires) {
    const from = copies.get(wire.from_node);
    const to = copies.get(wire.to_node);
    if (from !== undefined && to !== undefined) wires.push({ ...wire, id: uid("wire"), from_node: from, to_node: to });
  }
  return { graph: { ...graph, nodes: [...graph.nodes, ...nodes], wires: [...graph.wires, ...wires] }, copies, omittedReferences };
}

export function duplicateBlueprintSelection(
  graph: BlueprintGraph,
  selection: readonly string[],
  uid: (kind: "node" | "wire") => string,
): { graph: BlueprintGraph; copies: ReadonlyMap<string, string> } {
  const result = insertBlueprintParts(graph, selectedBlueprintParts(graph, selection), uid, [28, 28], true);
  return { graph: result.graph, copies: result.copies };
}
