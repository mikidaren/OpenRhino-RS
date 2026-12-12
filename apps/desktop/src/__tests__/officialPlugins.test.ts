/*
 * Official plug-in catalog + idempotent lazy registration.
 * Uses a real PluginRegistry(null) and the real plug-in modules.
 */
import { describe, expect, it } from "vitest";
import {
  PluginRegistry,
  PLUGIN_CUSTOM_STORAGE_KEY,
  PLUGIN_DISABLED_STORAGE_KEY,
} from "../plugins/sdk";
import type { PluginStorage } from "../plugins/sdk";
import {
  OFFICIAL_PLUGIN_IDS,
  OFFICIAL_PLUGINS,
  ensureOfficialPlugins,
} from "../plugins/officialPlugins";
import mitUnaPlugin from "../plugins/mitUnaPlugin";
import uclSpaceSyntaxPlugin from "../plugins/uclSpaceSyntaxPlugin";
import urbanMicroclimatePlugin from "../plugins/urbanMicroclimatePlugin";
import buildingCodePlugin from "../plugins/buildingCodePlugin";
import structuralKarambaPlugin from "../plugins/structuralKarambaPlugin";
import acousticsOdeonPlugin from "../plugins/acousticsOdeonPlugin";
import urban15MinPlugin from "../plugins/urban15MinCityPlugin";
import adaptiveFacadeRoboticsPlugin from "../plugins/adaptiveFacadeRoboticsPlugin";
import crowdPedsimPlugin from "../plugins/crowdPedsimPlugin";

const REAL_PLUGINS = [
  mitUnaPlugin,
  uclSpaceSyntaxPlugin,
  urbanMicroclimatePlugin,
  buildingCodePlugin,
  structuralKarambaPlugin,
  acousticsOdeonPlugin,
  urban15MinPlugin,
  adaptiveFacadeRoboticsPlugin,
  crowdPedsimPlugin,
];

function memoryStorage(seed: Record<string, string> = {}): PluginStorage {
  const data: Record<string, string> = { ...seed };
  return {
    getItem: (key) => (key in data ? data[key] : null),
    setItem: (key, value) => {
      data[key] = value;
    },
    removeItem: (key) => {
      delete data[key];
    },
  };
}

describe("officialPlugins catalog", () => {
  it("exposes exactly the 9 real official ids", () => {
    expect(OFFICIAL_PLUGIN_IDS).toHaveLength(9);
    expect(OFFICIAL_PLUGINS.map((entry) => entry.id)).toEqual(OFFICIAL_PLUGIN_IDS);
    expect([...OFFICIAL_PLUGIN_IDS].sort()).toEqual([
      "acoustics-odeon",
      "adaptive-facade-robotics",
      "building-code-egress",
      "crowd-pedsim",
      "mit-una",
      "structural-karamba",
      "ucl-space-syntax",
      "urban-15min-city",
      "urban-microclimate",
    ]);
    expect(REAL_PLUGINS.map((p) => p.manifest.id).sort()).toEqual(
      [...OFFICIAL_PLUGIN_IDS].sort(),
    );
  });

  it("registers all 9 real plugins exactly once and enabled by default", async () => {
    const registry = new PluginRegistry(null);
    let notifications = 0;
    registry.subscribe(() => {
      notifications += 1;
    });

    const result = await ensureOfficialPlugins(registry);

    expect(result.failedIds).toEqual([]);
    expect(result.registeredIds).toHaveLength(9);
    expect(registry.list()).toHaveLength(9);
    for (const plugin of REAL_PLUGINS) {
      const id = plugin.manifest.id;
      expect(registry.get(id)?.manifest.name).toBe(plugin.manifest.name);
      expect(registry.get(id)?.manifest.kind).toBe("official");
      expect(registry.isEnabled(id)).toBe(true);
    }
    expect(notifications).toBe(9); // one register per plugin, no duplicates
  });

  it("is idempotent across repeated calls", async () => {
    const registry = new PluginRegistry(null);
    expect((await ensureOfficialPlugins(registry)).registeredIds).toHaveLength(9);

    const second = await ensureOfficialPlugins(registry);
    expect(second.registeredIds).toEqual([]);
    expect(second.failedIds).toEqual([]);
    expect(registry.list()).toHaveLength(9);
  });

  it("deduplicates concurrent calls for the same registry", async () => {
    const registry = new PluginRegistry(null);
    let notifications = 0;
    registry.subscribe(() => {
      notifications += 1;
    });

    const p1 = ensureOfficialPlugins(registry);
    const p2 = ensureOfficialPlugins(registry);
    expect(p1).toBe(p2);

    const [r1, r2] = await Promise.all([p1, p2]);
    expect(r1).toBe(r2);
    expect(r1.registeredIds).toHaveLength(9);
    expect(registry.list()).toHaveLength(9);
    expect(notifications).toBe(9);
  });

  it("preserves a persisted disabled state on registration", async () => {
    const registry = new PluginRegistry(
      memoryStorage({ [PLUGIN_DISABLED_STORAGE_KEY]: JSON.stringify(["mit-una"]) }),
    );
    const result = await ensureOfficialPlugins(registry);

    expect(result.failedIds).toEqual([]);
    expect(registry.has("mit-una")).toBe(true);
    expect(registry.isEnabled("mit-una")).toBe(false);
    expect(registry.isEnabled("ucl-space-syntax")).toBe(true);
  });

  it("registers the official over a persisted custom collision", async () => {
    const registry = new PluginRegistry(
      memoryStorage({
        [PLUGIN_CUSTOM_STORAGE_KEY]: JSON.stringify([
          { id: "mit-una", name: "Impostor", version: "0.0.1", kind: "custom" },
        ]),
      }),
    );
    expect(registry.get("mit-una")?.manifest.kind).toBe("custom");

    const result = await ensureOfficialPlugins(registry);
    expect(result.failedIds).toEqual([]);
    expect(registry.get("mit-una")?.manifest.kind).toBe("official");
    expect(registry.get("mit-una")?.manifest.name).toBe(mitUnaPlugin.manifest.name);
    expect(registry.list()).toHaveLength(9);
  });

  it("preserves an existing official without re-registering it", async () => {
    const registry = new PluginRegistry(null);
    const onEnable = () => {};
    registry.register({ manifest: mitUnaPlugin.manifest, onEnable });

    const result = await ensureOfficialPlugins(registry);
    expect(result.registeredIds).not.toContain("mit-una");
    expect(result.registeredIds).toHaveLength(8);
    expect(registry.get("mit-una")?.onEnable).toBe(onEnable);
    expect(registry.list()).toHaveLength(9);
  });

  it("keeps two registries isolated", async () => {
    const a = new PluginRegistry(null);
    const b = new PluginRegistry(null);
    const [ra, rb] = await Promise.all([ensureOfficialPlugins(a), ensureOfficialPlugins(b)]);

    expect(ra.registeredIds).toHaveLength(9);
    expect(rb.registeredIds).toHaveLength(9);
    expect(a.list()).toHaveLength(9);
    expect(b.list()).toHaveLength(9);

    a.disable("mit-una");
    expect(a.isEnabled("mit-una")).toBe(false);
    expect(b.isEnabled("mit-una")).toBe(true);
  });
});
