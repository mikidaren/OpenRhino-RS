import type { PluginRegistry, Tomo3DPlugin } from "../sdk";

export const domains = [
  "城市光热微气候", "三维声学", "物理视觉与形态基准", "城市群与管网", "时空暴露与 BIM-GIS", "结构与规范", "其他",
] as const;
const categories = new Map<string, string>([
  ["urban-microclimate", domains[0]], ["adaptive-facade-robotics", domains[0]],
  ["acoustics-odeon", domains[1]], ["ucl-space-syntax", domains[2]], ["heatvision-synth", domains[2]],
  ["mit-una", domains[3]], ["urban-city-twin", domains[3]],
  ["urban-15min-city", domains[4]], ["crowd-pedsim", domains[4]], ["spatiotemporal-exposure", domains[4]],
  ["building-code-egress", domains[5]], ["structural-karamba", domains[5]],
]);

export function domain(plugin: Tomo3DPlugin) {
  return categories.get(plugin.manifest.id) ?? "其他";
}

export function matches(plugin: Tomo3DPlugin, query: string, category: string) {
  const m = plugin.manifest;
  if (category && domain(plugin) !== category) return false;
  const text = [domain(plugin), m.name, m.id, m.description, m.solverBackend, m.author, ...(m.nodes ?? []),
    ...(m.commands ?? []), ...(m.citations?.flatMap(c => [c.label, c.doi]) ?? [])].join(" ").toLowerCase();
  return query.toLowerCase().trim().split(/\s+/).every(word => text.includes(word));
}

export function runnable(registry: PluginRegistry, plugin: Tomo3DPlugin) {
  const { id, commands } = plugin.manifest;
  return registry.isEnabled(id) ? commands?.filter(name => registry.resolveCommand(name)?.manifest.id === id) ?? [] : [];
}
