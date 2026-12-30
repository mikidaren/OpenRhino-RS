import { expect, it } from "vitest";
import { context } from "../__tests__/pluginCommandProbe";
import { executePluginCommand } from "../app/commands/pluginCommands";
import { defaultArchProps } from "../rhino/arch";
import { pluginRegistry, surfacePhysics, type ExperimentManifest, type PluginScene } from "./sdk";
import { readScene } from "./scene";

function site(): PluginScene {
  const scene = readScene(context());
  return {
    ...scene, archPropsMap: { roof: { ...defaultArchProps(), materialId: "concrete" } },
    meshes: ["roof", "unknown"].map(id => ({
      id, name: id, layer: "site", color: [255,255,255], positions: [], normals: [], indices: [], edges: [],
    })),
  };
}

it("resolves documented energy fractions, keeping unknowns distinct from zero", () => {
  const scene = site();
  const materials = { concrete: { source: "sample A", albedo: 0.32, emissivity: 0.95, absorption: 0 } };
  const surfaces = surfacePhysics(scene, { materials });
  expect(surfaces[0].physics).toEqual(materials.concrete);
  expect(surfaces[1].physics).toBeNull();
  const objects = { roof: { source: "sample B", albedo: 1 } };
  expect(surfacePhysics(scene, { materials, objects })[0].physics).toEqual(objects.roof);
  for (const albedo of [-0.01, 1.01, NaN, Infinity]) {
    expect(() => surfacePhysics(scene, { objects: { roof: { source: "A", albedo } } })).toThrow(/albedo/);
  }
  expect(() => surfacePhysics(scene, { objects: { roof: { source: " ", absorption: 0.6 } } })).toThrow(/source/);
});

it("serializes a replay record from the actual route, resolved defaults and calibration", async () => {
  const records: ExperimentManifest[] = [];
  const roof = { source: "survey", emissivity: 0.92 };
  pluginRegistry.register({
    manifest: { id: "lab", name: "Lab", version: "2", solverBackend: "hybrid" },
    commands: {
      RecordStudy: {
        schema: { Count: { type: "number" }, Shade: { type: "boolean", default: false } },
        handler({ experiment }) {
          records.push(experiment({ algorithmVersion: "1.3", seed: 42, scene: site(), calibration: { objects: { roof } } }));
          return true;
        },
      },
    },
  });
  try {
    expect(await executePluginCommand(context(), "_recordstudy", "Count=64")).toBe(true);
    roof.emissivity = 0;
    const saved = JSON.parse(JSON.stringify(records[0]));
    expect(saved).toMatchObject({
      plugin: { id: "lab", version: "2", backend: "hybrid" }, command: "RecordStudy",
      seed: 42, algorithmVersion: "1.3", parameters: { Count: 64, Shade: false }, options: { Count: "64" },
    });
    expect(saved.scene.surfaces[0].physics.emissivity).toBe(0.92);
    expect(new Date(saved.timestamp).toISOString()).toBe(saved.timestamp);
    expect(saved.commit).toMatch(/^[a-f0-9]{40}$/);
  } finally {
    pluginRegistry.unregister("lab");
  }
});

it("passes calibrated material and fallback temperatures to the six-plane solver in source order", async () => {
  const { radiantFields, radiantInput } = await import("./radiantComfort");
  const { readParameters } = await import("./parameters");
  const { packRadiation } = await import("./science");
  const materials = { concrete: { source: "lab A", albedo: 0.25, emissivity: 0.875, temperatureC: 33 } };
  const params = readParameters(radiantFields, { Calibration: JSON.stringify({ materials }), Minutes: "0" });
  const { radiation } = radiantInput(site(), params);
  expect([...radiation.environment.slice(3,5)]).toEqual([0,0]);
  expect([...radiation.surfaces.slice(0,3)]).toEqual([0.25,0.875,33]);
  const packed = packRadiation(new Uint32Array([1,0,0,0xffffffff]), new Uint8Array([2,2,2,3]), radiation);
  expect([2,5,8,11].map(i => packed.surfaces[i])).toEqual([30,33,33,30]);
  expect(() => radiantInput(site(), { ...params, Calibration: '{"objects":{"missing":{"source":"x"}}}' })).toThrow();
  expect(() => radiantInput(site(), { ...params, Calibration: JSON.stringify({
    materials: { concrete: { source: "sensor", temperatureC: -300 } },
  }) })).toThrow(/temperatureC/);
});
