import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { insertBlueprintParts, selectedBlueprintParts } from "./duplicateBlueprintSelection";
import type { BlueprintCommentGroup } from "./documentHistory";

/** Application-local copy data, deliberately no project, revision or native bindings. */
export interface BlueprintGraphFragment {
  nodes: NodeInstance[];
  wires: Wire[];
  groups: BlueprintCommentGroup[];
}
type Mint = (kind: "node" | "wire" | "group") => string;

function authoredFragment(graph: BlueprintGraph, groups: readonly BlueprintCommentGroup[], selection: readonly string[]): BlueprintGraphFragment {
  const parts = selectedBlueprintParts(graph, selection);
  const selected = new Set(parts.nodes.map(node => node.id));
  const live = new Set(graph.nodes.map(node => node.id));
  const contained = groups.flatMap(group => {
    const nodeIds = [...new Set(group.nodeIds.filter(id => live.has(id)))];
    if (!nodeIds.length || !nodeIds.every(id => selected.has(id))) return [];
    return [{...group, nodeIds}];
  });
  return {...parts, groups: contained};
}

/** Snapshot only the selected fragment, even when the source is a huge graph. */
export function copyBlueprintFragment(graph: BlueprintGraph, groups: readonly BlueprintCommentGroup[], selection: readonly string[]): BlueprintGraphFragment {
  return structuredClone(authoredFragment(graph, groups, selection));
}

export function pasteBlueprintFragment(
  graph: BlueprintGraph,
  groups: BlueprintCommentGroup[],
  fragment: BlueprintGraphFragment,
  uid: Mint,
  offset: readonly [number, number],
  retainLiveExternalReferences: boolean,
) {
  const result = insertBlueprintParts(graph, fragment, uid, offset, retainLiveExternalReferences);
  const copiedGroups = fragment.groups.flatMap(group => {
    const nodeIds = group.nodeIds.flatMap(id => {
      const mapped = result.copies.get(id);
      return mapped === undefined ? [] : [mapped];
    });
    if (nodeIds.length !== group.nodeIds.length || !nodeIds.length) return [];
    return [{
      ...group, id: uid("group"), nodeIds,
      x: group.x + offset[0], y: group.y + offset[1],
    }];
  });
  return {...result, groups: copiedGroups.length ? [...groups, ...copiedGroups] : groups};
}

/** Duplicate in place, without cloning the source fragment twice. */
export function duplicateBlueprintFragment(graph: BlueprintGraph, groups: BlueprintCommentGroup[], selection: readonly string[], uid: Mint) {
  return pasteBlueprintFragment(graph, groups, authoredFragment(graph, groups, selection), uid, [28, 28], true);
}
