import type { NodeSpec } from "../../types/blueprint";
import { offsetMenuTitle, prioritizePlanarOffset, readableTitleForKind } from "./blueprintReadability";

// Catalog only: a search must not depend on graph size, labels or evaluation.
export function buildNodeMenuSearch(catalog: readonly NodeSpec[]) {
  const entries = catalog.map(spec => {
    const zh = spec.kind === "curve.offset_normal"
      ? offsetMenuTitle(spec, "zh-CN")
      : readableTitleForKind(spec.kind, "zh-CN", spec);
    const terms = [spec.kind, spec.title, spec.description, spec.category, zh, offsetMenuTitle(spec, "en")]
      .map(text => text.toLowerCase());
    return { spec, zh, terms };
  });
  const titles = new Map(entries.map(({ spec, zh }) => [spec, zh]));
  return {
    title: (spec: NodeSpec) => titles.get(spec) ?? spec.title,
    find(raw: string) {
      const query = raw.trim().toLowerCase();
      if (!query) return catalog.slice();
      const found = entries.filter(({ terms }) => terms.some(text => text.includes(query)));
      const exact = found.findIndex(({ zh }) => zh === query);
      if (exact > 0) found.unshift(...found.splice(exact, 1));
      return prioritizePlanarOffset(found.map(({ spec }) => spec), query);
    },
  };
}
