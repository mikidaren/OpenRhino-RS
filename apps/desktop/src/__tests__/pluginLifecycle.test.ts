import { describe, expect, it } from "vitest";
import {
  PLUGIN_CUSTOM_STORAGE_KEY,
  PLUGIN_DISABLED_STORAGE_KEY,
  PLUGIN_ENABLED_STORAGE_KEY,
  PluginRegistry,
} from "../plugins/sdk";
import type { PluginRegistrySnapshot, PluginStorage } from "../plugins/sdk";

class MemoryStorage implements PluginStorage {
  readonly map = new Map<string, string>();
  getItem(key: string): string | null {
    return this.map.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.map.set(key, value);
  }
  removeItem(key: string): void {
    this.map.delete(key);
  }
}

function storedList(storage: MemoryStorage, key: string): unknown[] {
  const raw = storage.getItem(key);
  return raw ? (JSON.parse(raw) as unknown[]) : [];
}

describe("PluginRegistry official/custom precedence", () => {
  it("never lets a custom import or registration replace a registered official plug-in", () => {
    const storage = new MemoryStorage();
    const registry = new PluginRegistry(storage);
    registry.registerManifest({ id: "shared", name: "Official Shared", version: "1.0.0", kind: "official" });
    registry.disable("shared");
    expect(registry.isEnabled("shared")).toBe(false);

    let notifications = 0;
    registry.subscribe(() => {
      notifications += 1;
    });

    const claimedOfficial = { id: "shared", name: "Impostor Import", version: "9.9.9", kind: "official" };
    expect(() => registry.importManifestJson(JSON.stringify(claimedOfficial))).toThrow(/shared/);
    expect(() => registry.importManifestJson(JSON.stringify(claimedOfficial))).toThrow(/official/);
    expect(() => registry.importManifest(claimedOfficial)).toThrow(/shared/);
    expect(() => registry.importManifest(claimedOfficial)).toThrow(/official/);

    expect(registry.isEnabled("shared")).toBe(false);
    expect(storedList(storage, PLUGIN_DISABLED_STORAGE_KEY)).toEqual(["shared"]);
    expect(notifications).toBe(0);

    const registered = registry.register({
      manifest: { id: "shared", name: "Impostor Register", version: "9.9.9", kind: "custom" },
    });
    expect(registered.manifest.kind).toBe("official");
    expect(registered.manifest.name).toBe("Official Shared");
    expect(registry.get("shared")?.manifest.name).toBe("Official Shared");
    expect(storedList(storage, PLUGIN_CUSTOM_STORAGE_KEY)).toEqual([]);
  });

  it("drops a restored custom manifest from persisted storage when an official plug-in takes its id", () => {
    const storage = new MemoryStorage();
    storage.setItem(
      PLUGIN_CUSTOM_STORAGE_KEY,
      JSON.stringify([{ id: "shared", name: "Stale Custom", version: "0.1.0" }]),
    );

    const restored = new PluginRegistry(storage);
    expect(restored.get("shared")?.manifest.kind).toBe("custom");

    restored.registerManifest({ id: "shared", name: "Official Shared", version: "1.0.0", kind: "official" });
    expect(restored.get("shared")?.manifest.kind).toBe("official");
    expect(restored.isEnabled("shared")).toBe(true);
    expect(storedList(storage, PLUGIN_CUSTOM_STORAGE_KEY)).toEqual([]);

    const next = new PluginRegistry(storage);
    expect(next.has("shared")).toBe(false);
  });

  it("restores explicit disabled state over a stale enabled entry", () => {
    const storage = new MemoryStorage();
    storage.setItem(PLUGIN_ENABLED_STORAGE_KEY, JSON.stringify(["dual"]));
    storage.setItem(PLUGIN_DISABLED_STORAGE_KEY, JSON.stringify(["dual"]));
    storage.setItem(
      PLUGIN_CUSTOM_STORAGE_KEY,
      JSON.stringify([{ id: "dual", name: "Dual", version: "1.0.0" }]),
    );

    const registry = new PluginRegistry(storage);
    expect(registry.has("dual")).toBe(true);
    expect(registry.isEnabled("dual")).toBe(false);

    registry.registerManifest({ id: "dual", name: "Official Dual", version: "1.0.0", kind: "official" });
    expect(registry.get("dual")?.manifest.kind).toBe("official");
    expect(registry.isEnabled("dual")).toBe(false);
  });
});

describe("PluginRegistry custom imports", () => {
  it("notifies once from importManifestJson with the final enabled snapshot", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    const snapshots: PluginRegistrySnapshot[] = [];
    registry.subscribe((snapshot) => snapshots.push(snapshot));

    const plugin = registry.importManifestJson(
      JSON.stringify({ id: "json-custom", name: "JSON Custom", version: "1.0.0" }),
    );

    expect(plugin.manifest.kind).toBe("custom");
    expect(snapshots).toHaveLength(1);
    expect(snapshots[0]?.enabledIds).toContain("json-custom");
    expect(snapshots[0]?.plugins.some((p) => p.manifest.id === "json-custom")).toBe(true);
  });

  it("re-enables a disabled custom plug-in through importManifest with one final notify", () => {
    const storage = new MemoryStorage();
    const registry = new PluginRegistry(storage);
    registry.importManifestJson(
      JSON.stringify({ id: "object-custom", name: "Object Custom", version: "1.0.0" }),
    );
    registry.disable("object-custom");
    expect(storedList(storage, PLUGIN_DISABLED_STORAGE_KEY)).toContain("object-custom");

    const snapshots: PluginRegistrySnapshot[] = [];
    registry.subscribe((snapshot) => snapshots.push(snapshot));

    const plugin = registry.importManifest({
      id: "object-custom",
      name: "Object Custom",
      version: "1.0.0",
    });

    expect(plugin.manifest.kind).toBe("custom");
    expect(registry.isEnabled("object-custom")).toBe(true);
    expect(storedList(storage, PLUGIN_DISABLED_STORAGE_KEY)).not.toContain("object-custom");
    expect(snapshots).toHaveLength(1);
    expect(snapshots[0]?.enabledIds).toContain("object-custom");
  });

  it("returns false when toggling an unknown plug-in", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    expect(registry.toggle("not-registered")).toBe(false);
    expect(registry.isEnabled("not-registered")).toBe(false);
  });
});

describe("PluginRegistry failure isolation", () => {
  it("keeps state and storage coherent when lifecycle hooks throw", () => {
    const storage = new MemoryStorage();
    const registry = new PluginRegistry(storage);
    registry.register({
      manifest: { id: "throwing-hooks", name: "Throwing Hooks", version: "1.0.0" },
      onEnable: () => {
        throw new Error("onEnable boom");
      },
      onDisable: () => {
        throw new Error("onDisable boom");
      },
    });

    expect(registry.disable("throwing-hooks")).toBe(true);
    expect(registry.isEnabled("throwing-hooks")).toBe(false);
    expect(storedList(storage, PLUGIN_ENABLED_STORAGE_KEY)).not.toContain("throwing-hooks");
    expect(storedList(storage, PLUGIN_DISABLED_STORAGE_KEY)).toContain("throwing-hooks");

    expect(registry.enable("throwing-hooks")).toBe(true);
    expect(registry.isEnabled("throwing-hooks")).toBe(true);
    expect(storedList(storage, PLUGIN_ENABLED_STORAGE_KEY)).toContain("throwing-hooks");
    expect(storedList(storage, PLUGIN_DISABLED_STORAGE_KEY)).not.toContain("throwing-hooks");
  });

  it("unregisters a custom plug-in even when its onDisable hook throws", () => {
    const storage = new MemoryStorage();
    const registry = new PluginRegistry(storage);
    registry.register({
      manifest: { id: "throwing-unregister", name: "Throwing Unregister", version: "1.0.0" },
      onDisable: () => {
        throw new Error("onDisable boom");
      },
    });
    expect(registry.isEnabled("throwing-unregister")).toBe(true);

    expect(registry.unregister("throwing-unregister")).toBe(true);
    expect(registry.has("throwing-unregister")).toBe(false);
    expect(registry.isEnabled("throwing-unregister")).toBe(false);
    expect(storedList(storage, PLUGIN_ENABLED_STORAGE_KEY)).not.toContain("throwing-unregister");
  });

  it("isolates a throwing subscriber from later subscribers", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.registerManifest({ id: "observed", name: "Observed", version: "1.0.0" });
    const snapshots: string[][] = [];
    registry.subscribe(() => {
      throw new Error("bad subscriber");
    });
    registry.subscribe((snapshot) => snapshots.push(snapshot.enabledIds));

    expect(registry.disable("observed")).toBe(true);
    expect(registry.isEnabled("observed")).toBe(false);
    expect(snapshots).toHaveLength(1);
    expect(snapshots[0]).not.toContain("observed");
  });
});
