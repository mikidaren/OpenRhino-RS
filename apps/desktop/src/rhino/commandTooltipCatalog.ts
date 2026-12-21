import { commandTooltipCatalogPartA } from "./commandTooltipCatalogPartA";
import { commandTooltipCatalogPartB } from "./commandTooltipCatalogPartB";
import type { CommandTooltipEntry } from "./commandTooltipCatalogTypes";

export const commandTooltipEntries = [...commandTooltipCatalogPartA, ...commandTooltipCatalogPartB] as readonly CommandTooltipEntry[];
const byName = new Map(commandTooltipEntries.map(entry => [entry.command.toLowerCase(), entry]));

export function findCommandTooltipEntry(command: string, canonical = command): CommandTooltipEntry | undefined {
  // Authored command identity comes first, independent of runtime alias
  // collisions (notably control-point Curve vs through-point InterpCrv).
  return byName.get(command.trim().toLowerCase()) ?? byName.get(canonical.trim().toLowerCase());
}
