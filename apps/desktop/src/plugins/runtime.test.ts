import * as science from "./science";
import { describe, expect, it, vi } from "vitest";
import { executePluginCommand } from "../app/commands/pluginCommands";
import type { TriMeshData } from "../types/blueprint";
import { PluginRegistry, pluginRegistry } from "./sdk";
import { ensureOfficialPlugins } from "./officialPlugins";
import { context } from "../__tests__/pluginCommandProbe";
import { submitNamedTool } from "../__tests__/submitNamedTool";
import { officialCommands } from "./commandNames";

const manifest = { id: "probe", name: "Probe", version: "1" };

describe("runtime command registration", () => {
  it("keeps JSON metadata inert, replaces routes atomically and removes stale handlers", () => {
    const registry = new PluginRegistry(null);
    registry.importManifestJson(JSON.stringify({ ...manifest, commands: ["Survey"], handler: "run()" }));
    expect(registry.resolveCommand("Survey")).toBeUndefined();
    const handler = () => true;
    registry.register({ manifest, commands: { Survey: handler } });
    expect(() => registry.register({ manifest, commands: { Next: handler, _SabineRT60: handler } })).toThrow();
    expect(registry.resolveCommand("Next")).toBeUndefined();
    expect(registry.resolveCommand("_sUrVeY")?.handler).toBe(handler);
    expect(() => registry.register({ manifest: { ...manifest, id: "other" }, commands: { survey: handler } })).toThrow();
    registry.register({ manifest, commands: { Next: handler } });
    expect(registry.resolveCommand("Survey")).toBeUndefined();
    expect(registry.unregister(manifest.id)).toBe(true);
    expect(registry.resolveCommand("Next")).toBeUndefined();
  });

  it("runs a new command with isolated scene data, option precedence and hot disable", async () => {
    const scene: TriMeshData[] = [{
      id: "a", name: "roof", layer: "site", color: [1, 2, 3], positions: [[1, 2, 3]],
      normals: [], edges: [], indices: [],
    }];
    const ctx = context(scene);
    pluginRegistry.register({ manifest, commands: {
      async Survey({ host, optNum, optBool }) {
        host.allMeshesNow()[0].positions[0][0] = 99;
        host.log("result", [optNum(["N"], 0), optBool(["Show"], true)].join("/"));
        return true;
      },
    } });
    try {
      const events = await submitNamedTool("!_Survey N=5 Show=no", {
        handlePluginCommand: (name, args) => executePluginCommand(ctx, name, args, { N: "8" }),
      });
      expect(events).toContain("last:!_Survey");
      expect(ctx.log).toHaveBeenCalledWith("result", "8/false");
      expect(scene[0].positions[0][0]).toBe(1);
      pluginRegistry.disable(manifest.id);
      expect(await executePluginCommand(ctx, "Survey")).toBe(true);
      expect(ctx.log).toHaveBeenLastCalledWith("error", expect.stringMatching(/disabled/));
    } finally {
      pluginRegistry.unregister(manifest.id);
    }
    expect(await executePluginCommand(ctx, "Survey")).toBe(false);
    expect(await submitNamedTool("Survey")).toEqual(["catalog:Survey"]);
  });

  it("binds every official manifest command to its own package", async () => {
    const registry = new PluginRegistry(null);
    expect((await ensureOfficialPlugins(registry)).failedIds).toEqual([]);
    for (const plugin of registry.list()) {
      expect(Object.keys(plugin.commands ?? {}).sort()).toEqual([...(plugin.manifest.commands ?? [])].sort());
      for (const name of plugin.manifest.commands ?? []) {
        expect(registry.resolveCommand(name)?.manifest.id).toBe(plugin.manifest.id);
      }
    }
  });

  it.each(Object.values(officialCommands).flat())("executes %s and preserves its output contract", async name => {
    const ctx = context();
    const bridge = name === "ViewFactors" || name === "SolarHours" || name === "RadiantComfort" ? vi.spyOn(science, "solveScene").mockImplementation(async (_, q) => ({
      radiation: q.radiation ? new Float64Array(q.probes!.length / 6 * 25) : undefined,
      solar: q.schedule ? new Float64Array(q.probes!.length / 6 * 24 * 2) : undefined,
      factors: Float64Array.from({ length: q.probes!.length / 6 * 8 }, (_, i) => i % 4 === 0 ? 1 : 0), owners: new Uint32Array(),
    })) : undefined;
    try { expect(await executePluginCommand(ctx, "_" + name.toLowerCase())).toBe(true); }
    finally { bridge?.mockRestore(); }
    expect(ctx.log).toHaveBeenCalledWith("result", expect.any(String));
    const writes = ctx.commit.mock.calls.length + ctx.finishCreatedMesh.mock.calls.length + ctx.finishCreatedCurve.mock.calls.length;
    const reports = new Map<string, RegExp>([
      ["EmbodiedCarbon", /carbonIntensityKgM2 [0-9.]+, totalCo2eTonnes [0-9.]+/],
      ["FruinLosAudit", /densityPM2 [0-9.]+, specificFlowPMMin [0-9.]+/],
      ["SabineRT60", /rt60SabineS [0-9.]+, rt60EyringS [0-9.]+/],
      ["LandUseEntropy", /shannonEntropy [0-9.]+, jobsHousingRatio [0-9.]+/],
    ]);
    const report = reports.get(name);
    if (report) {
      expect(ctx.log).toHaveBeenCalledWith("result", expect.stringMatching(report));
      expect(writes).toBe(0);
    } else {
      expect(writes).toBeGreaterThan(0);
    }
    if (officialCommands.urbanMicroclimate.some(command => command === name)) {
      expect(ctx.commit).toHaveBeenCalledTimes(1);
      expect(ctx.commit).toHaveBeenCalledWith(expect.objectContaining({
        sceneMeshes: expect.arrayContaining([expect.objectContaining({ layer: name === "ViewFactors" ? "Microclimate::SVF" : name === "SolarHours" ? "Microclimate::SolarHours" : name === "RadiantComfort" ? "Microclimate::MRT" : "Research" })]),
      }));
    }
  });
});

it("coerces declared parameters before invoking a handler and rejects invalid values without writing", async () => {
  const handler = vi.fn(() => true);
  const ctx = context();
  pluginRegistry.register({ manifest, commands: { SampleField: {
    schema: {
      Height: { type: "number", min: 0, required: true },
      Shadows: { type: "boolean", default: false },
      Scenario: { type: "string", choices: ["South plaza", "Atrium"] },
    },
    handler,
  } } });
  try {
    for (const args of ["", "Height=-1", "Height=NaN", "Height=1 Shadows=maybe", "Height=1 Scenario=Unknown"]) {
      expect(await executePluginCommand(ctx, "SampleField", args)).toBe(true);
      expect(ctx.log).toHaveBeenLastCalledWith("error", expect.any(String));
    }
    expect(handler).not.toHaveBeenCalled();
    expect(await executePluginCommand(ctx, "SampleField", 'height=1.5 Scenario="South plaza"')).toBe(true);
    expect(handler).toHaveBeenCalledWith(expect.objectContaining({
      parameters: { Height: 1.5, Shadows: false, Scenario: "South plaza" },
    }));
  } finally {
    pluginRegistry.unregister(manifest.id);
  }
});
