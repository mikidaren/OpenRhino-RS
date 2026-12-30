import { OFFICIAL_PLUGINS, type OfficialPluginEntry } from "./officialPlugins";

export interface ResearchRibbonProvenance {
  readonly id: string;
  readonly label: string;
  readonly kinds: readonly string[];
}

/** Inspect the trusted bundled manifests without registering or activating them.
 *  Unknown/custom manifests never participate, regardless of a kind's spelling. */
export async function resolveResearchRibbonProvenance(
  entries: readonly OfficialPluginEntry[],
): Promise<readonly ResearchRibbonProvenance[]> {
  const manifests = await Promise.all(entries.map(async entry => {
    const { manifest } = await entry.load();
    if (manifest.id !== entry.id || manifest.kind !== "official" ||
        typeof manifest.name !== "string" || !manifest.name.trim() ||
        !Array.isArray(manifest.nodes) || !manifest.nodes.length ||
        manifest.nodes.some(kind => typeof kind !== "string" || !kind || kind.trim() !== kind)) {
      throw new Error(`Invalid official node manifest: ${entry.id}`);
    }
    return { id: entry.id, label: manifest.name.trim(), kinds: [...new Set(manifest.nodes)] };
  }));
  const ids = new Set<string>();
  const assigned = new Set<string>();
  return manifests.map(manifest => {
    if (ids.has(manifest.id)) throw new Error(`Duplicate official plug-in: ${manifest.id}`);
    ids.add(manifest.id);
    // Shared tools (e.g. the analysis heatmap) keep a single slot under
    // their first documented official owner, in OFFICIAL_PLUGINS order.
    return { ...manifest, kinds: manifest.kinds.filter(kind => {
      if (assigned.has(kind)) return false;
      assigned.add(kind);
      return true;
    }) };
  });
}

let pending: Promise<readonly ResearchRibbonProvenance[]> | undefined;
export function loadResearchRibbonProvenance(): Promise<readonly ResearchRibbonProvenance[]> {
  return pending ??= resolveResearchRibbonProvenance(OFFICIAL_PLUGINS).catch(error => {
    pending = undefined;
    throw error;
  });
}
