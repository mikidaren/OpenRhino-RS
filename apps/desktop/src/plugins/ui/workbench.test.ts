import { expect, it } from "vitest";
import { context } from "../../__tests__/pluginCommandProbe";
import { executePluginCommand } from "../../app/commands/pluginCommands";
import { ensureOfficialPlugins } from "../officialPlugins";
import { pluginRegistry, PluginRegistry, type ExperimentResult } from "../sdk";
import { matches, runnable } from "./catalog";

it("discovers real commands by domain, citation and node, without letting imported metadata hijack them", async () => {
  const registry = new PluginRegistry(null);
  await ensureOfficialPlugins(registry);
  const acoustics = registry.get("acoustics-odeon")!;
  expect(matches(acoustics, "sabineRT60", "三维声学")).toBe(true);
  expect(matches(acoustics, "sabineRT60", "城市群与管网")).toBe(false);
  expect(matches(acoustics, acoustics.manifest.nodes![0], "")).toBe(true);
  expect(matches(registry.get("urban-15min-city")!, "10.3390/urbansci5040086", "")).toBe(true);
  const shadow = registry.importManifest({ id: "external", name: "External", commands: ["SabineRT60"] });
  expect(runnable(registry, shadow)).toEqual([]);
  for (const plugin of registry.enabledPlugins()) {
    for (const command of runnable(registry, plugin)) {
      expect(Object.keys(registry.resolveCommand(command)!.fields ?? {}).length).toBeGreaterThan(0);
    }
  }
});

it("runs the Sabine check and recovers the six band report with the inputs actually used", async () => {
  await ensureOfficialPlugins(pluginRegistry);
  expect(await pluginRegistry.get("acoustics-odeon")!.selfCheck!()).toMatch(/Sabine/);
  const results: ExperimentResult[] = [];
  await executePluginCommand(context(), "SabineRT60", "", {
    Volume: "1000", Area: "500", Absorption: "0.2", Audience: "0",
  }, result => results.push(result));
  expect(results[0].manifest.parameters).toMatchObject({ Volume: 1000, SurfaceArea: 500, Audience: 0, HallType: 0 });
  expect(results[0].rows.map(row => row.frequencyHz)).toEqual([125,250,500,1000,2000,4000]);
  expect(results[0].rows[0].sabineS).toBeCloseTo(1.61, 10);
  expect(results[0].rows[0].eyringS).toBeCloseTo(161 / (-500 * Math.log(0.8)), 10);
});

it("reports one row per solar sample and never offers a rejected result for export", async () => {
  const ctx = context();
  const results: ExperimentResult[] = [];
  const run = () => executePluginCommand(ctx, "SolarRadiation", "", { Cols: "5", Rows: "4" }, r => results.push(r));
  await run();
  expect(results[0].rows).toHaveLength(20);
  expect(results[0].rows[19]).toMatchObject({ row: 3, column: 4, annualKwhM2: expect.any(Number) });
  ctx.commit.mockReturnValue(false);
  await expect(run()).rejects.toThrow(/committed/);
  expect(results).toHaveLength(1);
});
