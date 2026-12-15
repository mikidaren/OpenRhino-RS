import { canFavoriteCommand, favoriteNames } from "./popupFavorites";
import { t, type AppLanguage } from "../i18n";
import type { CommandLogEntry } from "../types/blueprint";
import { findCommandSpec, RHINO_COMMAND_CATALOG, type RhinoCommandSpec } from "./commands";

// Never replay arguments, paths, macro strings, or an implicit Enter. A custom
// alias can shadow a built-in: only offer labels that dispatch as displayed.
export function popupCommands(commands: readonly string[], logs: readonly Pick<CommandLogEntry, "kind"|"text">[],
  aliases: Record<string,string> | undefined, language: AppLanguage, query: string, favorites: readonly string[] = []) {
  const seen = new Set<string>();
  const recent: RhinoCommandSpec[] = [], common: RhinoCommandSpec[] = [];
  const needle = query.trim().toLowerCase();
  const label = (spec: RhinoCommandSpec) => t(language, "cmd." + spec.name, spec.name);
  function add(out: RhinoCommandSpec[], spec: RhinoCommandSpec | null) {
    if (!spec || seen.has(spec.name) || findCommandSpec(spec.name, aliases)?.name !== spec.name) return;
    seen.add(spec.name);
    out.push(spec);
  }
  if (needle) {
    const hits: RhinoCommandSpec[] = [];
    if (/^[\w]+$/.test(needle)) add(hits, findCommandSpec(needle, aliases));
    for (const spec of RHINO_COMMAND_CATALOG) {
      if (hits.length >= 32) break;
      if (spec.name.toLowerCase().includes(needle) || label(spec).toLowerCase().includes(needle) ||
          spec.aliases.some(a => a.toLowerCase().includes(needle))) add(hits, spec);
    }
    return [{ category: language === "zh-CN" ? "搜索结果" : "Results", items: hits }];
  }
  const pinned: RhinoCommandSpec[] = [];
  for (const name of favoriteNames(favorites)) add(pinned, findCommandSpec(name));
  for (let i = logs.length - 1; i >= 0 && recent.length < 4; i--) {
    const row = logs[i];
    if (row.kind !== "command" || /[;\r\n]/.test(row.text)) continue;
    const name = findCommandSpec(row.text.trim().split(/\s+/,1)[0], aliases);
    if (name && canFavoriteCommand(name.name)) add(recent, name);
  }
  for (const name of commands) add(common, findCommandSpec(name));
  const zh = language === "zh-CN";
  return [{category:zh ? "收藏" : "Favorites",items:pinned},
    {category:zh ? "最近使用" : "Recent",items:recent},
    {category:zh ? "常用命令" : "Common commands",items:common}].filter(g => g.items.length);
}
