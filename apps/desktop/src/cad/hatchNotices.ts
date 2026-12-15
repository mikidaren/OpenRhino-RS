import type { CadParsedDocument } from "./tomoCad";

// Parsed documents count survivors, not skipped HATCH records. Only summarize
// the parser's exact notices; keep the original details for all other cases.
export function hatchNotice(doc: CadParsedDocument, zh: boolean, canImport: boolean): string {
  let model = 0, blocks = 0;
  for (const warning of doc.warnings) {
    const match = /^Skipped ([1-9]\d*) unsupported or invalid HATCH records( in block .+)?\.$/.exec(warning);
    if (!match) continue;
    if (match[2]) blocks += Number(match[1]);
    else model += Number(match[1]);
  }
  if (!model && !blocks) return "";
  const parts = [];
  if (model) parts.push(zh ? `已跳过 ${model} 条填充（HATCH）。`
    : `Skipped ${model} HATCH record${model === 1 ? "" : "s"}.`);
  if (blocks) parts.push(zh ? `块定义中已跳过 ${blocks} 条填充（HATCH）。`
    : `Skipped ${blocks} HATCH record${blocks === 1 ? "" : "s"} in block definitions.`);
  if (!doc.layers.some(layer => layer.entityCount > 0)) parts.push(zh ? "没有剩余的模型图元。" : "No model entities remain.");
  else if (canImport) parts.push(zh ? "其他受支持的图元仍可导入。" : "Other supported entities can still be imported.");
  return parts.join(zh ? "" : " ");
}
