/*
 * Single typed catalog of the official plug-ins + idempotent lazy registration.
 * Imports are dynamic so importing this module never pulls in a plug-in engine.
 */
import type { Tomo3DPlugin, PluginRegistry } from "./sdk";

/** One official plug-in: a stable id plus a lazy module loader. */
export interface OfficialPluginEntry {
  readonly id: string;
  readonly load: () => Promise<Tomo3DPlugin>;
}

/** The one source of truth for official plug-ins (replaces duplicate App lists). */
export const OFFICIAL_PLUGINS = [
  { id: "mit-una", load: () => import("./mitUnaPlugin").then((m) => m.default) },
  { id: "ucl-space-syntax", load: () => import("./uclSpaceSyntaxPlugin").then((m) => m.default) },
  { id: "urban-microclimate", load: () => import("./urbanMicroclimatePlugin").then((m) => m.default) },
  { id: "building-code-egress", load: () => import("./buildingCodePlugin").then((m) => m.default) },
  { id: "structural-karamba", load: () => import("./structuralKarambaPlugin").then((m) => m.default) },
  { id: "acoustics-odeon", load: () => import("./acousticsOdeonPlugin").then((m) => m.default) },
  { id: "urban-15min-city", load: () => import("./urban15MinCityPlugin").then((m) => m.default) },
  { id: "adaptive-facade-robotics", load: () => import("./adaptiveFacadeRoboticsPlugin").then((m) => m.default) },
  { id: "crowd-pedsim", load: () => import("./crowdPedsimPlugin").then((m) => m.default) },
] as const satisfies readonly OfficialPluginEntry[];

/** Stable ids of every official plug-in, in catalog order. */
export const OFFICIAL_PLUGIN_IDS: readonly string[] = OFFICIAL_PLUGINS.map((entry) => entry.id);

export interface EnsureOfficialPluginsResult {
  /** Ids newly registered by this call (empty when already complete). */
  registeredIds: string[];
  /** Ids whose import failed; isolated so the rest still register, retried next call. */
  failedIds: string[];
}

/** At most one in-flight registration per registry; cleared on settle so failures are never cached. */
const inFlight = new WeakMap<PluginRegistry, Promise<EnsureOfficialPluginsResult>>();

async function registerOfficials(registry: PluginRegistry): Promise<EnsureOfficialPluginsResult> {
  const settled = await Promise.allSettled(OFFICIAL_PLUGINS.map((entry) => entry.load()));
  const registeredIds: string[] = [];
  const failedIds: string[] = [];

  settled.forEach((result, index) => {
    const entry = OFFICIAL_PLUGINS[index];
    if (result.status === "rejected") {
      failedIds.push(entry.id);
      return;
    }
    const plugin = result.value;
    // Reject manifests whose id does not match the catalog entry; never register
    // under a foreign id while reporting the official id as registered.
    if (!plugin || plugin.manifest?.id !== entry.id) {
      failedIds.push(entry.id);
      return;
    }
    try {
      const existing = registry.get(entry.id);
      // Keep an existing official (hooks/manifest intact); overwrite a persisted custom collision.
      if (existing?.manifest.kind === "official") return;
      // register() preserves the persisted enabled/disabled state for the id.
      registry.register(plugin);
      registeredIds.push(entry.id);
    } catch {
      failedIds.push(entry.id);
    }
  });

  return { registeredIds, failedIds };
}

/**
 * Idempotently ensure all official plug-ins are registered on `registry`.
 * Imports run in parallel; concurrent calls for the same registry share one
 * in-flight promise. Failed imports are isolated, reported, and not cached.
 */
export function ensureOfficialPlugins(registry: PluginRegistry): Promise<EnsureOfficialPluginsResult> {
  const pending = inFlight.get(registry);
  if (pending) return pending;

  const task = registerOfficials(registry);
  inFlight.set(registry, task);
  const clear = () => {
    if (inFlight.get(registry) === task) inFlight.delete(registry);
  };
  void task.then(clear, clear);
  return task;
}
