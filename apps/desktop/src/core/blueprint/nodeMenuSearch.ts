import type { NodeSpec } from "../../types/blueprint";
import { offsetMenuTitle, prioritizePlanarOffset, readableTitleForKind } from "./blueprintReadability";

/** Exact, intentionally unambiguous labels. Do not use these for substring matching. */
const EXACT_NODE_ALIASES: Readonly<Record<string, readonly string[]>> = {
  "curve.line": ["直线", "线段"],
  "transform.move": ["平移"],
  "curve.offset_2d_miter": ["偏移曲线", "offset curve"],
};

// Catalog only: a search must not depend on graph size, labels or evaluation.
export function buildNodeMenuSearch(catalog: readonly NodeSpec[]) {
  const entries = catalog.map(spec => {
    const zh = spec.kind === "curve.offset_normal"
      ? offsetMenuTitle(spec, "zh-CN")
      : readableTitleForKind(spec.kind, "zh-CN", spec);
    const kind = spec.kind.toLowerCase();
    const names = [spec.title, zh, readableTitleForKind(spec.kind, "en", spec), offsetMenuTitle(spec, "en")]
      .map(text => text.trim().toLowerCase());
    const terms = [kind, ...names, spec.description.toLowerCase(), spec.category.toLowerCase()];
    return { spec, zh, kind, names, terms, aliases: EXACT_NODE_ALIASES[spec.kind] ?? [] };
  });
  const titles = new Map(entries.map(({ spec, zh }) => [spec, zh]));
  function query(raw: string) {
    const text = raw.trim().toLowerCase();
    if (!text) return { matches: catalog.slice(), exact: [] as NodeSpec[] };
    const keys: NodeSpec[] = [], names: NodeSpec[] = [], aliases: NodeSpec[] = [], partial: NodeSpec[] = [];
    for (const entry of entries) {
      if (entry.kind === text) keys.push(entry.spec);
      else if (entry.names.includes(text)) names.push(entry.spec);
      else if (entry.aliases.includes(text)) aliases.push(entry.spec);
      else if (entry.terms.some(term => term.includes(text))) partial.push(entry.spec);
    }
    const exact = prioritizePlanarOffset([...keys, ...names, ...aliases], text);
    return { matches: [...exact, ...partial], exact };
  }
  return {
    title: (spec: NodeSpec) => titles.get(spec) ?? spec.title,
    find: (raw: string) => query(raw).matches,
    query,
  };
}
