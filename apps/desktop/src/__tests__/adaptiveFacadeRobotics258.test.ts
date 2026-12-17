import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw import
import rawCommandsSource from "../rhino/commands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawMenuSource from "../components/RhinoMenuBar.tsx?raw";
import { buildCatalog } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { buildKineticFacadeTowerShowcase, getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { acousticsOdeonPlugin } from "../plugins/acousticsOdeonPlugin";
import {
  ADAPTIVE_FACADE_COMMANDS, ADAPTIVE_FACADE_NODE_KINDS, ADAPTIVE_FACADE_PLUGIN_ID,
  adaptiveFacadeRoboticsManifest, adaptiveFacadeRoboticsPlugin, computeAdaptiveShadingSolar,
  computeRoboticTimberToolpath, generateKineticOrigamiFacade, generateRoboticTimberPavilion,
} from "../plugins/adaptiveFacadeRoboticsPlugin";
import { buildingCodePlugin } from "../plugins/buildingCodePlugin";
import { mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { PluginRegistry } from "../plugins/sdk";
import { structuralKarambaPlugin } from "../plugins/structuralKarambaPlugin";
import { uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import { generateTodDistrictMasterplan, urban15MinPlugin } from "../plugins/urban15MinCityPlugin";
import { urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";

const NODE_KINDS = [...ADAPTIVE_FACADE_NODE_KINDS];
const V9_KINDS = [...V9_NODE_KINDS];
const OFFICIAL_PLUGINS = [
  adaptiveFacadeRoboticsPlugin, acousticsOdeonPlugin, buildingCodePlugin, mitUnaPlugin,
  structuralKarambaPlugin, uclSpaceSyntaxPlugin, urban15MinPlugin, urbanMicroclimatePlugin,
];
const SOLAR_PARAMS = { cols: 6, rows: 4, latitudeDeg: 35, azimuthDeg: 180 };
const TIMBER_PARAMS = { spanM: 12, feedRateMmS: 40, kerfMm: 3 };
const ORIGAMI_PARAMS = { cols: 8, rows: 5 };
const PAVILION_PARAMS = { rings: 4, sectors: 12 };

const lazy = <T>(fn: () => T) => {
  let done = false;
  let value: T | undefined;
  return () => {
    if (!done) { value = fn(); done = true; }
    return value as T;
  };
};
const zValues = (mesh: any): number[] => {
  const positions: [number, number, number][] = mesh?.positions ?? [];
  return positions.map((p) => p[2]);
};
const meshFor = (res: any, kind: string): any => {
  for (const entry of res?.meshes ?? []) {
    const label = entry?.kind ?? entry?.label ?? entry?.nodeKind ?? entry?.name;
    if (label === kind) return entry?.mesh ?? entry;
  }
  return null;
};

const solar = lazy(() => computeAdaptiveShadingSolar(SOLAR_PARAMS));
const timber = lazy(() => computeRoboticTimberToolpath(TIMBER_PARAMS));
const origami = lazy(() => generateKineticOrigamiFacade(ORIGAMI_PARAMS));
const pavilion = lazy(() => generateRoboticTimberPavilion(PAVILION_PARAMS));
const tod = lazy(() => generateTodDistrictMasterplan());
const towerBp = lazy(() => getShowcaseBlueprint("kinetic_facade_tower"));
const towerRes = lazy(() => evaluateGraphLocal(towerBp()));
const catalog = lazy(() => buildCatalog());

describe("computeAdaptiveShadingSolar", () => {
  it("is deterministic for identical inputs", () => {
    expect(computeAdaptiveShadingSolar(SOLAR_PARAMS)).toEqual(solar());
  });
  it("returns one louver angle per grid cell", () => {
    expect(solar().louverAnglesDeg.length).toBe(SOLAR_PARAMS.cols * SOLAR_PARAMS.rows);
  });
  it("keeps every louver angle inside [10, 82] degrees", () => {
    expect(solar().louverAnglesDeg.every((a) => a >= 10 && a <= 82)).toBe(true);
  });
  it("shades more than it leaves unshaded (shaded < unshaded SHGC)", () => {
    expect(solar().shadedShgcKw).toBeLessThan(solar().unshadedShgcKw);
  });
  it("reports a positive unshaded solar heat gain", () => {
    expect(solar().unshadedShgcKw).toBeGreaterThan(0);
  });
  it("reports positive cooling savings", () => {
    expect(solar().coolingSavingsPct).toBeGreaterThan(0);
  });
  it("keeps daylight autonomy in [0, 100]", () => {
    const d = solar().daylightAutonomyPct;
    expect(d).toBeGreaterThanOrEqual(0);
    expect(d).toBeLessThanOrEqual(100);
  });
  it("emits a Turbo heatmap mesh with one color per vertex", () => {
    expect(solar().heatmapMesh.vertexColors?.length).toBe(solar().heatmapMesh.positions.length);
  });
  it("labels the heatmap palette as turbo", () => {
    expect(solar().heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });
  it("produces finite louver angles", () => {
    expect(solar().louverAnglesDeg.every((a) => Number.isFinite(a))).toBe(true);
  });
});

describe("computeRoboticTimberToolpath", () => {
  it("is deterministic for identical inputs", () => {
    expect(computeRoboticTimberToolpath(TIMBER_PARAMS)).toEqual(timber());
  });
  it("reports at least one joint", () => {
    expect(timber().jointCount).toBeGreaterThan(0);
  });
  it("reports a positive total cut length", () => {
    expect(timber().totalCutLengthM).toBeGreaterThan(0);
  });
  it("shortens the cycle time when the feed rate rises", () => {
    const slow = computeRoboticTimberToolpath({ ...TIMBER_PARAMS, feedRateMmS: 20 });
    const fast = computeRoboticTimberToolpath({ ...TIMBER_PARAMS, feedRateMmS: 80 });
    expect(fast.cycleTimeMin).toBeLessThan(slow.cycleTimeMin);
  });
  it("raises the waste ratio when the kerf widens", () => {
    const thin = computeRoboticTimberToolpath({ ...TIMBER_PARAMS, kerfMm: 2 });
    const wide = computeRoboticTimberToolpath({ ...TIMBER_PARAMS, kerfMm: 8 });
    expect(wide.wasteRatioPct).toBeGreaterThan(thin.wasteRatioPct);
  });
  it("returns at least two toolpaths", () => {
    expect(timber().toolpaths.length).toBeGreaterThanOrEqual(2);
  });
  it("reports a positive cycle time", () => {
    expect(timber().cycleTimeMin).toBeGreaterThan(0);
  });
  it("keeps the waste ratio non-negative", () => {
    expect(timber().wasteRatioPct).toBeGreaterThanOrEqual(0);
  });
});

describe("generateKineticOrigamiFacade", () => {
  it("is deterministic for identical inputs", () => {
    expect(generateKineticOrigamiFacade(ORIGAMI_PARAMS)).toEqual(origami());
  });
  it("returns a non-empty mesh", () => {
    expect(origami().mesh.positions.length).toBeGreaterThan(0);
  });
  it("emits a Turbo heatmap mesh", () => {
    expect(origami().heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });
  it("casts at least two sun rays", () => {
    expect(origami().sunRays.length).toBeGreaterThanOrEqual(2);
  });
  it("folds one panel per grid cell", () => {
    expect(origami().panelCount).toBe(ORIGAMI_PARAMS.cols * ORIGAMI_PARAMS.rows);
  });
  it("reports positive cooling savings", () => {
    expect(origami().coolingSavingsPct).toBeGreaterThan(0);
  });
  it("keeps the mean aperture ratio strictly between 0 and 1", () => {
    const a = origami().meanApertureRatio;
    expect(a).toBeGreaterThan(0);
    expect(a).toBeLessThan(1);
  });
  it("gives the heatmap one color per vertex", () => {
    expect(origami().heatmapMesh.vertexColors?.length).toBe(origami().heatmapMesh.positions.length);
  });
  it("returns finite mesh positions", () => {
    expect(origami().mesh.positions.every((p) => p.every((v) => Number.isFinite(v)))).toBe(true);
  });
  it("returns an integer panel count", () => {
    expect(Number.isInteger(origami().panelCount)).toBe(true);
  });
});

describe("generateRoboticTimberPavilion", () => {
  it("is deterministic for identical inputs", () => {
    expect(generateRoboticTimberPavilion(PAVILION_PARAMS)).toEqual(pavilion());
  });
  it("returns a non-empty mesh", () => {
    expect(pavilion().mesh.positions.length).toBeGreaterThan(0);
  });
  it("emits a Viridis heatmap mesh", () => {
    expect(pavilion().heatmapMesh.heatmapMeta?.palette).toBe("viridis");
  });
  it("returns at least four toolpaths", () => {
    expect(pavilion().toolpaths.length).toBeGreaterThanOrEqual(4);
  });
  it("counts at least one cassette", () => {
    expect(pavilion().cassetteCount).toBeGreaterThan(0);
  });
  it("reports a positive total cut length", () => {
    expect(pavilion().totalCutLengthM).toBeGreaterThan(0);
  });
  it("reports a positive timber volume", () => {
    expect(pavilion().timberVolumeM3).toBeGreaterThan(0);
  });
  it("gives the heatmap one color per vertex", () => {
    expect(pavilion().heatmapMesh.vertexColors?.length).toBe(pavilion().heatmapMesh.positions.length);
  });
});

describe("TOD Walkshed Z-occlusion regression", () => {
  it("titles the walkshed heatmap", () => {
    const heatmap = (tod() as any)?.heatmapMesh ?? (tod() as any)?.heatmap;
    expect(heatmap?.heatmapMeta?.title).toBe("15-Min City Walkshed");
  });
  it("keeps the ground plate below z = 0", () => {
    const ground = tod().mesh;
    expect(Math.min(...zValues(ground))).toBeLessThan(0);
  });
  it("lifts the walkshed heatmap to z = 0.25", () => {
    const heatmap = (tod() as any)?.heatmapMesh ?? (tod() as any)?.heatmap;
    const z = heatmap?.z ?? zValues(heatmap)[0];
    expect(z).toBe(0.25);
  });
  it("draws no white slab over the heatmap (ground min z below heatmap plane)", () => {
    const heatmap = (tod() as any)?.heatmapMesh ?? (tod() as any)?.heatmap;
    const ground = tod().mesh;
    const heatZ = heatmap?.z ?? zValues(heatmap)[0];
    expect(Math.min(...zValues(ground))).toBeLessThan(heatZ);
  });
});

describe("8 Official Plugins & PluginRegistry", () => {
  it("exposes the adaptive facade manifest id", () => {
    expect(adaptiveFacadeRoboticsManifest.id).toBe("adaptive-facade-robotics");
  });
  it("marks the plugin as official", () => {
    expect(adaptiveFacadeRoboticsManifest.kind).toBe("official");
  });
  it("cites at least three references", () => {
    expect(adaptiveFacadeRoboticsManifest.citations?.length ?? 0).toBeGreaterThanOrEqual(3);
  });
  it("registers four adaptive facade node kinds", () => {
    expect(NODE_KINDS.length).toBe(4);
  });
  it("registers four adaptive facade commands", () => {
    expect(ADAPTIVE_FACADE_COMMANDS.length).toBe(4);
  });
  it("enables all eight official plugins once registered", () => {
    const registry = new PluginRegistry();
    for (const plugin of OFFICIAL_PLUGINS) registry.register(plugin as any);
    expect(registry.enabledIds().length).toBe(8);
  });
  it("toggles the adaptive facade plugin off and back on", () => {
    const registry = new PluginRegistry();
    for (const plugin of OFFICIAL_PLUGINS) registry.register(plugin as any);
    registry.toggle(ADAPTIVE_FACADE_PLUGIN_ID);
    expect(registry.enabledIds().length).toBe(7);
    registry.toggle(ADAPTIVE_FACADE_PLUGIN_ID);
    expect(registry.enabledIds().length).toBe(8);
  });
  it("keeps the 8th plugin enabled for a returning user", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (key: string): string | null => store.get(key) ?? null,
      setItem: (key: string, value: string): void => { store.set(key, value); },
      removeItem: (key: string): void => { store.delete(key); },
    };
    const r1 = new PluginRegistry(storage);
    for (const plugin of OFFICIAL_PLUGINS) r1.register(plugin as any);
    r1.disable((OFFICIAL_PLUGINS[1] as any).manifest.id);
    const r2 = new PluginRegistry(storage);
    for (const plugin of OFFICIAL_PLUGINS) r2.register(plugin as any);
    expect(r2.isEnabled("adaptive-facade-robotics")).toBe(true);
    expect(r2.enabledIds().length).toBe(7);
  });
});

describe("261 == 261 Catalog Parity & evaluateV9Node / evaluateGraphLocal", () => {
  it("builds a catalog of exactly 261 entries", () => {
    expect(catalog().length).toBe(261);
  });
  it("keeps all 261 catalog kinds unique", () => {
    expect(new Set(catalog().map((entry: any) => entry.kind)).size).toBe(261);
  });
  it("does not include the removed freecad.sync node", () => {
    expect(catalog().map((entry: any) => entry.kind)).not.toContain("freecad.sync");
  });
  it("includes all four adaptive facade kinds in the catalog", () => {
    expect(NODE_KINDS.every((kind) => catalog().some((entry: any) => entry.kind === kind))).toBe(true);
  });
  it("includes all four adaptive facade kinds in V9_NODE_KINDS", () => {
    expect(NODE_KINDS.every((kind) => V9_KINDS.includes(kind))).toBe(true);
  });
  it("evaluates the 1st adaptive facade node to a non-null output", () => {
    expect(evaluateV9Node(NODE_KINDS[0], {} as any)).not.toBeNull();
  });
  it("evaluates the 2nd adaptive facade node to a non-null output", () => {
    expect(evaluateV9Node(NODE_KINDS[1], {} as any)).not.toBeNull();
  });
  it("evaluates the 3rd adaptive facade node to a non-null output", () => {
    expect(evaluateV9Node(NODE_KINDS[2], {} as any)).not.toBeNull();
  });
  it("evaluates the 4th adaptive facade node to a non-null output", () => {
    expect(evaluateV9Node(NODE_KINDS[3], {} as any)).not.toBeNull();
  });
  it("evaluates the kinetic facade tower showcase without graph errors", () => {
    const res = evaluateGraphLocal(buildKineticFacadeTowerShowcase());
    expect(res.diagnostics.filter((d) => d.severity === "error").length).toBe(0);
  });
});

describe("17th Showcase ShowcaseKineticFacadeTower & removed UI wiring", () => {
  it("resolves the kinetic facade tower showcase blueprint", () => {
    expect(towerBp()).toBeTruthy();
  });
  it("names the blueprint showcase_v9_kinetic_facade_tower", () => {
    expect(towerBp().name).toBe("showcase_v9_kinetic_facade_tower");
  });
  it("builds the same showcase from buildKineticFacadeTowerShowcase", () => {
    expect(buildKineticFacadeTowerShowcase().name).toBe(towerBp().name);
  });
  it("evaluates the showcase without graph errors", () => {
    expect(towerRes().diagnostics.filter((d) => d.severity === "error").length).toBe(0);
  });
  it("emits the KineticOrigamiFacade mesh", () => {
    expect(meshFor(towerRes(), "KineticOrigamiFacade")).not.toBeNull();
  });
  it("gives the FacadeSolarLoadHeatmap one color per vertex", () => {
    const heatmap = meshFor(towerRes(), "FacadeSolarLoadHeatmap");
    expect(heatmap?.vertexColors?.length).toBe(heatmap?.positions?.length);
  });
  it("paints the FacadeSolarLoadHeatmap with the turbo palette", () => {
    expect(meshFor(towerRes(), "FacadeSolarLoadHeatmap")?.heatmapMeta?.palette).toBe("turbo");
  });
  it("returns at least two curves", () => {
    expect(towerRes().curves.length).toBeGreaterThanOrEqual(2);
  });
  it("wires the AdaptiveShading command", () => {
    expect(rawCommandsSource).toContain("AdaptiveShading");
  });
  it("wires the RoboticToolpath command", () => {
    expect(rawCommandsSource).toContain("RoboticToolpath");
  });
  it("wires the KineticOrigamiFacade command", () => {
    expect(rawCommandsSource).toContain("KineticOrigamiFacade");
  });
  it("wires the RoboticTimberPavilion command", () => {
    expect(rawCommandsSource).toContain("RoboticTimberPavilion");
  });
  it("does not wire the removed ShowcaseKineticFacadeTower command", () => {
    expect(rawCommandsSource).not.toContain("ShowcaseKineticFacadeTower");
  });
  it("references the plugin id from the command layer", () => {
    expect(rawPluginCommandsSource).toContain("adaptive-facade-robotics");
    expect(rawAppSource).toContain("pluginCommands");
  });
  it("initializes the plugin manager with OFFICIAL_PLUGIN_IDS", () => {
    expect(rawAppSource).toContain("OFFICIAL_PLUGIN_IDS");
  });
  it("does not list the removed ShowcaseKineticFacadeTower in the Rhino menu bar", () => {
    expect(rawMenuSource).not.toContain("ShowcaseKineticFacadeTower");
  });
  it("does not expose the removed showcase card in the plugin manager modal", () => {
    expect(rawModalSource).not.toContain("plugin-card-load-kinetic-facade-showcase");
  });
  it("does not load the removed kinetic_facade_tower showcase from the modal", () => {
    expect(rawModalSource).not.toContain("kinetic_facade_tower");
  });
});
