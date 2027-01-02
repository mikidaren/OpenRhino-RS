import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { addBlueprintClusterMembers, duplicateBlueprintCluster } from "./blueprintClusters";
import {cloneClusterPublicParameters,hasAuthoredParameterFormulas} from "./parameterSurface";

/** Preserve original wire order, copying each edge whose real endpoints were both selected. */
function copySelectedBlueprintWires(
  original: readonly Wire[], copies: ReadonlyMap<string, string>, allocate: () => string,
): Wire[] {
  const wires: Wire[] = [];
  for (const wire of original) {
    const from_node = copies.get(wire.from_node), to_node = copies.get(wire.to_node);
    if (from_node !== undefined && to_node !== undefined) {
      wires.push({ ...wire, id: allocate(), from_node, to_node });
    }
  }
  return wires;
}

function duplicateSelectedNodes(
  graph: BlueprintGraph,
  selected: ReadonlySet<string>,
  uid: () => string,
): { graph: BlueprintGraph; copies: ReadonlyMap<string, string> } {
  const copies = new Map<string, string>();
  const nodes: NodeInstance[] = [];
  for (const source of graph.nodes) {
    if (!selected.has(source.id)) continue;
    const node = structuredClone(source);
    node.id = uid();
    node.position = [source.position[0] + 28, source.position[1] + 28];
    copies.set(source.id, node.id);
    nodes.push(node);
  }
  if (nodes.length === 0) return { graph, copies };

  return { graph: { ...graph, nodes: [...graph.nodes, ...nodes] }, copies };
}

export function duplicateBlueprintSelection(
  graph: BlueprintGraph,
  selection: readonly string[],
  uid: (kind: "node" | "wire") => string,
): { graph: BlueprintGraph; copies: ReadonlyMap<string, string> } {
  const result = duplicateSelectedNodes(graph, new Set(selection), () => uid("node"));
  if (!result.copies.size) return result;
  const wires = copySelectedBlueprintWires(graph.wires, result.copies, () => uid("wire"));
  return wires.length ? { ...result, graph: { ...result.graph, wires: [...graph.wires, ...wires] } } : result;
}

/** Treat visible cluster proxies and ordinary nodes as one selected subgraph. */
export function duplicateBlueprintEditorSelection(
  graph: BlueprintGraph, selection: readonly string[], activeClusterId: string | null,
  uid: (kind: "node" | "wire" | "cluster") => string, formulaDraftCopies?: Map<string,string>,
): { graph: BlueprintGraph; copiedIds: string[] } {
  let next = graph;
  const selected = new Set(selection), copies = new Map<string, string>();
  const copiedIds: string[] = [];
  for (const id of selected) {
    const duplicate = duplicateBlueprintCluster(next, id, uid, { copyInternalWires: false, formulaDraftCopies });
    if (!duplicate) continue;
    next = duplicate.graph;
    copiedIds.push(duplicate.clusterId);
    for (const [source, target] of duplicate.copies) {
      copies.set(source, target);
      selected.delete(source);
    }
  }
  const ordinary = duplicateSelectedNodes(next, selected, () => uid("node"));
  const ordinaryIds = [...ordinary.copies.values()];
  copiedIds.push(...ordinaryIds);
  next = addBlueprintClusterMembers(ordinary.graph, activeClusterId, ordinaryIds);
  // Formula graphs must copy the ordinary selected parameter owners as well
  // as cluster members, so one native remap sees the whole selection.
  if(hasAuthoredParameterFormulas(graph.parameterSurface)&&ordinary.copies.size)next=cloneClusterPublicParameters(next,ordinary.copies,null,null,()=>uid("node"),formulaDraftCopies);
  for (const [source, target] of ordinary.copies) copies.set(source, target);
  if (!copies.size) return { graph, copiedIds };
  const wires = copySelectedBlueprintWires(graph.wires, copies, () => uid("wire"));
  return { graph: wires.length ? { ...next, wires: [...graph.wires, ...wires] } : next, copiedIds };
}
