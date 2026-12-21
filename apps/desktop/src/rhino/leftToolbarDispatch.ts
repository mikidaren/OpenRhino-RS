import { findCommandSpec } from "./commands";
import type { LeftToolbarItem } from "./leftToolbarCatalogTypes";

// Explicitly reviewed equivalents. The source macro is never invoked or parsed.
const DEDICATED_VARIANTS: Readonly<Record<string, string>> = {
  "circle _3point": "circle3pt",
};

export function leftToolbarCommand(item: LeftToolbarItem): string | null {
  const command = item.command?.trim();
  if (!item.availability || !command || !/^[a-z0-9]+$/i.test(command)) return null;
  const key = command.toLowerCase();
  const source = item.macro?.trim().toLowerCase();
  if (source && source !== key && source !== "_" + key && DEDICATED_VARIANTS[source] !== key) return null;
  const spec = findCommandSpec(command);
  return spec?.name.toLowerCase() === key ? spec.name : null;
}

export function dispatchLeftToolbarItem(
  item: LeftToolbarItem,
  run: (command: string) => void,
  notice: (text: string) => void,
  zh: boolean,
): boolean {
  const command = leftToolbarCommand(item);
  if (!command) {
    const label = zh ? item.labelZh ?? item.label : item.label;
    notice(zh
      ? `${label}：${item.tier} 规划项，当前版本暂未启用。`
      : `${label}: planned (${item.tier}). Not available in this version.`);
    return false;
  }
  run(command);
  return true;
}
