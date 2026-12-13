import type { GhImportResult } from "./ghImport";
import { isEmptyCurveSlot } from "./fillCurveSlot";

/** Same interpretation for ImportGH and Canvas. A warning which merely
 * suggests "reconnect" does not mean an actual wire was dropped. */
export function ghImportNotice(result: GhImportResult, zh: boolean): string | null {
  const { graph, unmappedCount, warnings } = result;
  const wires = warnings.filter(w => /^Skipped Grasshopper (?:self-)?wire\b/.test(w)).length;
  const empty = graph.nodes.filter(isEmptyCurveSlot).length;
  const parts: string[] = [];
  if (unmappedCount) {
    const labels = graph.nodes.filter(n => n.kind === "gh.unmapped").slice(0, 2)
      .map(n => (n.label?.trim() || n.id).slice(0, 36)).join(", ");
    const names = labels ? ` (${labels}${unmappedCount > 2 ? "…" : ""})` : "";
    parts.push((zh ? `${unmappedCount} 个组件仅保留，不参与计算` : `${unmappedCount} unmapped, not evaluated`) + names);
  }
  if (wires) parts.push(zh ? `跳过 ${wires} 条连线` : `${wires} skipped wire(s)`);
  if (empty) parts.push(zh ? `${empty} 个曲线参数待补入` : `${empty} empty curve parameter(s)`);
  if (parts.length) return (zh ? "部分导入：" : "Partial import: ") + parts.join(" · ");
  if (warnings.length) return zh ? `导入有 ${warnings.length} 条警告` : `Imported with ${warnings.length} warning(s)`;
  return null;
}
