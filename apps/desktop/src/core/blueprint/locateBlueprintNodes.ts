import type { NodeInstance, NodeSpec } from "../../types/blueprint";
import { readableTitleForKind } from "./blueprintReadability";
const normalize = (text: string) => text.normalize("NFKC").trim().toLowerCase();

/** Index explicit memberships in their authored order; do not infer groups by node position. */
export function buildBlueprintNodeGroupLabels(groups: readonly {label: string; nodeIds: readonly string[]}[]): ReadonlyMap<string, readonly string[]> {
  const labelsByNode = new Map<string, string[]>();
  for (const { label, nodeIds } of groups) {
    if (!label.trim()) continue;
    for (const id of nodeIds) {
      const labels = labelsByNode.get(id);
      if (!labels) labelsByNode.set(id, [label]);
      else if (!labels.includes(label)) labels.push(label);
    }
  }
  return labelsByNode;
}

/** Search authored instances rather than the insertion catalog. Keep duplicate labels and graph order. */
export function locateBlueprintNodes(nodes: readonly NodeInstance[], specs: ReadonlyMap<string, NodeSpec>, raw: string, groupsByNode?: ReadonlyMap<string, readonly string[]>): NodeInstance[] {
  const query = normalize(raw);
  if (!query) return [];
  const tokens = query.split(/\s+/);
  const ranks: NodeInstance[][] = [[], [], [], []];
  for (const node of nodes) {
    const id = normalize(node.id), label = normalize(node.label ?? "");
    const spec = specs.get(node.kind);
    const terms = [id, label, normalize(node.kind), normalize(readableTitleForKind(node.kind, "en", spec)), normalize(readableTitleForKind(node.kind, "zh-CN", spec))];
    if (id === query || label === query) ranks[0].push(node);
    else if (label.startsWith(query) || id.startsWith(query)) ranks[1].push(node);
    else if (terms.some(term => term === query)) ranks[2].push(node);
    else {
      const groups = groupsByNode?.get(node.id)?.map(normalize) ?? [];
      if (tokens.every(token => terms.some(term => term.includes(token)) || groups.some(group => group.includes(token)))) ranks[3].push(node);
    }
  }
  return ranks.flat();
}
