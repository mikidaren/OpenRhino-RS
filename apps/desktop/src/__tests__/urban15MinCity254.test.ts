import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw import
import rawCommandsSource from "../rhino/commands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawMenuSource from "../components/RhinoMenuBar.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
import { buildCatalog } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { buildFifteenMinDistrictShowcase, getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { acousticsOdeonPlugin, generateConcertHallShell } from "../plugins/acousticsOdeonPlugin";
import { buildingCodePlugin } from "../plugins/buildingCodePlugin";
import { mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { PluginRegistry } from "../plugins/sdk";
import { structuralKarambaPlugin } from "../plugins/structuralKarambaPlugin";
import { uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import {
  URBAN_15MIN_COMMANDS, URBAN_15MIN_NODE_KINDS, URBAN_15MIN_PLUGIN_ID,
  computeIsochroneWalkshed, computeLandUseEntropy, generateTodDistrictMasterplan,
  generateTransitCorridorBlocks, urban15MinManifest, urban15MinPlugin,
} from "../plugins/urban15MinCityPlugin";
import { urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";

const KINDS = [...URBAN_15MIN_NODE_KINDS];
const OFFICIAL_PLUGINS = [
  mitUnaPlugin, uclSpaceSyntaxPlugin, urbanMicroclimatePlugin, buildingCodePlugin,
  structuralKarambaPlugin, acousticsOdeonPlugin, urban15MinPlugin,
];
const memStorage = () => {
  const m = new Map<string, string>();
  return {
    getItem: (k: string): string | null => m.get(k) ?? null,
    setItem: (k: string, v: string): void => { m.set(k, v); },
    removeItem: (k: string): void => { m.delete(k); },
  };
};
const freshRegistry = (): PluginRegistry => {
  const r = new PluginRegistry(null);
  for (const p of OFFICIAL_PLUGINS) r.register(p);
  return r;
};

describe("computeIsochroneWalkshed", () => {
  it("is deterministic", () => {
    const a = computeIsochroneWalkshed({ cols: 10, rows: 8 });
    const b = computeIsochroneWalkshed({ cols: 10, rows: 8 });
    expect(b.walkTimeMin).toEqual(a.walkTimeMin);
    expect(b.meanWalkMin).toBe(a.meanWalkMin);
    expect(b.pctWithin15Min).toBe(a.pctWithin15Min);
  });
  it("walkTimeMin.length === cols * rows", () => expect(computeIsochroneWalkshed({ cols: 10, rows: 8 }).walkTimeMin.length).toBe(80));
  it("0 <= pctWithin5Min <= pctWithin10Min <= pctWithin15Min <= 100", () => {
    const r = computeIsochroneWalkshed({});
    expect(r.pctWithin5Min).toBeGreaterThanOrEqual(0);
    expect(r.pctWithin5Min).toBeLessThanOrEqual(r.pctWithin10Min);
    expect(r.pctWithin10Min).toBeLessThanOrEqual(r.pctWithin15Min);
    expect(r.pctWithin15Min).toBeLessThanOrEqual(100);
  });
  it("faster walkSpeedMps reduces meanWalkMin", () => expect(computeIsochroneWalkshed({ walkSpeedMps: 2.7 }).meanWalkMin).toBeLessThan(computeIsochroneWalkshed({ walkSpeedMps: 1.35 }).meanWalkMin));
  it("more transitStops reduces meanWalkMin", () => expect(computeIsochroneWalkshed({ transitStops: 4 }).meanWalkMin).toBeLessThan(computeIsochroneWalkshed({ transitStops: 1 }).meanWalkMin));
  it("Viridis heatmapMesh has vertexColors?.length === positions.length and heatmapMeta?.palette === viridis", () => {
    const r = computeIsochroneWalkshed({});
    expect(r.heatmapMesh.vertexColors?.length).toBe(r.heatmapMesh.positions.length);
    expect(r.heatmapMesh.heatmapMeta?.palette).toBe("viridis");
  });
  it("contourCurves.length >= 3", () => expect(computeIsochroneWalkshed({}).contourCurves.length).toBeGreaterThanOrEqual(3));
  it("meanWalkMin is positive and finite", () => {
    const r = computeIsochroneWalkshed({});
    expect(Number.isFinite(r.meanWalkMin)).toBe(true);
    expect(r.meanWalkMin).toBeGreaterThan(0);
  });
  it("walk times are finite, non-negative and include a zero stop cell", () => {
    const r = computeIsochroneWalkshed({});
    expect(r.walkTimeMin.every((v) => Number.isFinite(v) && v >= 0)).toBe(true);
    expect(Math.min(...r.walkTimeMin)).toBe(0);
  });
  it("heatmap mesh is non-empty indexed geometry", () => {
    const m = computeIsochroneWalkshed({}).heatmapMesh;
    expect(m.positions.length).toBeGreaterThan(0);
    expect(m.indices.length).toBeGreaterThan(0);
    expect(m.indices.length % 3).toBe(0);
  });
});

describe("computeLandUseEntropy", () => {
  it("is deterministic", () => expect(computeLandUseEntropy({})).toEqual(computeLandUseEntropy({})));
  it("balanced 5-way mix gives shannonEntropy > 0.9", () => expect(computeLandUseEntropy({ residentialGfa: 20000, commercialGfa: 20000, officeGfa: 20000, civicGfa: 20000, parkAreaM2: 20000 }).shannonEntropy).toBeGreaterThan(0.9));
  it("single-use residential-only gives shannonEntropy === 0", () => expect(computeLandUseEntropy({ residentialGfa: 45000, commercialGfa: 0, officeGfa: 0, civicGfa: 0, parkAreaM2: 0 }).shannonEntropy).toBe(0));
  it("0 <= city15Score <= 100", () => {
    const s = computeLandUseEntropy({}).city15Score;
    expect(s).toBeGreaterThanOrEqual(0);
    expect(s).toBeLessThanOrEqual(100);
  });
  it("positive jobsHousingRatio for defaults", () => expect(computeLandUseEntropy({}).jobsHousingRatio).toBeGreaterThan(0));
  it("positive netFar for defaults", () => expect(computeLandUseEntropy({}).netFar).toBeGreaterThan(0));
  it("positive greenPerCapitaM2 for defaults", () => expect(computeLandUseEntropy({}).greenPerCapitaM2).toBeGreaterThan(0));
  it("shannonEntropy stays within [0, 1] for defaults", () => {
    const e = computeLandUseEntropy({}).shannonEntropy;
    expect(e).toBeGreaterThanOrEqual(0);
    expect(e).toBeLessThanOrEqual(1);
  });
  it("NaN inputs are clamped to finite outputs", () => {
    const r = computeLandUseEntropy({ residentialGfa: NaN, commercialGfa: NaN, parkAreaM2: NaN, siteAreaM2: NaN });
    expect([r.shannonEntropy, r.jobsHousingRatio, r.netFar, r.greenPerCapitaM2, r.city15Score].every(Number.isFinite)).toBe(true);
  });
  it("negative inputs are clamped to finite non-negative outputs", () => {
    const r = computeLandUseEntropy({ residentialGfa: -100, commercialGfa: -5, officeGfa: -5, civicGfa: -5, parkAreaM2: -5, siteAreaM2: -5 });
    expect([r.shannonEntropy, r.jobsHousingRatio, r.netFar, r.greenPerCapitaM2, r.city15Score].every((v) => Number.isFinite(v) && v >= 0)).toBe(true);
  });
});

describe("generateTodDistrictMasterplan", () => {
  it("is deterministic", () => {
    const a = generateTodDistrictMasterplan({});
    const b = generateTodDistrictMasterplan({});
    expect(b.achievedFar).toBe(a.achievedFar);
    expect(b.totalGfaM2).toBe(a.totalGfaM2);
    expect(b.city15Score).toBe(a.city15Score);
  });
  it("mesh is non-empty", () => {
    const r = generateTodDistrictMasterplan({});
    expect(r.mesh.positions.length).toBeGreaterThan(0);
    expect(r.mesh.indices.length).toBeGreaterThan(0);
  });
  it("Viridis heatmapMesh with heatmapMeta?.palette === viridis and matching vertexColors", () => {
    const r = generateTodDistrictMasterplan({});
    expect(r.heatmapMesh.heatmapMeta?.palette).toBe("viridis");
    expect(r.heatmapMesh.vertexColors?.length).toBe(r.heatmapMesh.positions.length);
  });
  it("greenwayCurves.length >= 2", () => expect(generateTodDistrictMasterplan({}).greenwayCurves.length).toBeGreaterThanOrEqual(2));
  it("positive achievedFar", () => expect(generateTodDistrictMasterplan({}).achievedFar).toBeGreaterThan(0));
  it("positive city15Score within 100", () => {
    const s = generateTodDistrictMasterplan({}).city15Score;
    expect(s).toBeGreaterThan(0);
    expect(s).toBeLessThanOrEqual(100);
  });
  it("positive pctWithin10Min", () => expect(generateTodDistrictMasterplan({}).pctWithin10Min).toBeGreaterThan(0));
  it("positive totalGfaM2", () => expect(generateTodDistrictMasterplan({}).totalGfaM2).toBeGreaterThan(0));
  it("higher targetFar raises achievedFar", () => expect(generateTodDistrictMasterplan({ targetFar: 4 }).achievedFar).toBeGreaterThan(generateTodDistrictMasterplan({ targetFar: 2 }).achievedFar));
  it("larger site raises totalGfaM2", () => expect(generateTodDistrictMasterplan({ siteW: 720, siteD: 560 }).totalGfaM2).toBeGreaterThan(generateTodDistrictMasterplan({ siteW: 360, siteD: 280 }).totalGfaM2));
});

describe("generateTransitCorridorBlocks", () => {
  it("is deterministic", () => {
    const a = generateTransitCorridorBlocks({});
    const b = generateTransitCorridorBlocks({});
    expect(b.meanWalkMin).toBe(a.meanWalkMin);
    expect(b.totalGfaM2).toBe(a.totalGfaM2);
    expect(b.stationCount).toBe(a.stationCount);
  });
  it("mesh is non-empty", () => expect(generateTransitCorridorBlocks({}).mesh.positions.length).toBeGreaterThan(0));
  it("Turbo heatmapMesh with heatmapMeta?.palette === turbo and matching vertexColors", () => {
    const r = generateTransitCorridorBlocks({});
    expect(r.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
    expect(r.heatmapMesh.vertexColors?.length).toBe(r.heatmapMesh.positions.length);
  });
  it("corridorCurves.length >= 1", () => expect(generateTransitCorridorBlocks({}).corridorCurves.length).toBeGreaterThanOrEqual(1));
  it("stationCount >= 1", () => expect(generateTransitCorridorBlocks({}).stationCount).toBeGreaterThanOrEqual(1));
  it("positive meanWalkMin", () => expect(generateTransitCorridorBlocks({}).meanWalkMin).toBeGreaterThan(0));
  it("positive totalGfaM2", () => expect(generateTransitCorridorBlocks({}).totalGfaM2).toBeGreaterThan(0));
  it("longer corridor increases totalGfaM2", () => expect(generateTransitCorridorBlocks({ corridorLength: 640 }).totalGfaM2).toBeGreaterThan(generateTransitCorridorBlocks({ corridorLength: 320 }).totalGfaM2));
});

describe("Concert Hall X-alignment regression", () => {
  it("all heatmapMesh.positions X stay within [-22.5, +22.5] for length 44", () => {
    const r = generateConcertHallShell({ length: 44 });
    expect(r.heatmapMesh.positions.length).toBeGreaterThan(0);
    expect(r.heatmapMesh.positions.every((p) => p[0] >= -22.5 && p[0] <= 22.5)).toBe(true);
  });
  it("all rayCurves points X stay within [-22.5, +22.5] for length 44", () => {
    const r = generateConcertHallShell({ length: 44 });
    const pts = r.rayCurves.flatMap((c) => c.points);
    expect(pts.length).toBeGreaterThan(0);
    expect(pts.every((p) => p.x >= -22.5 && p.x <= 22.5)).toBe(true);
  });
  it("rayCurves are non-empty with points", () => {
    const r = generateConcertHallShell({ length: 44 });
    expect(r.rayCurves.length).toBeGreaterThan(0);
    expect(r.rayCurves.every((c) => c.points.length > 0)).toBe(true);
  });
  it("heatmap positions are finite", () => {
    const r = generateConcertHallShell({ length: 44 });
    expect(r.heatmapMesh.positions.every((p) => p.every((v) => Number.isFinite(v)))).toBe(true);
  });
});

describe("7 Official Plugins & PluginRegistry", () => {
  it("manifest id is urban-15min-city", () => {
    expect(URBAN_15MIN_PLUGIN_ID).toBe("urban-15min-city");
    expect(urban15MinManifest.id).toBe("urban-15min-city");
    expect(urban15MinPlugin.manifest.id).toBe("urban-15min-city");
  });
  it("manifest kind === official", () => expect(urban15MinManifest.kind).toBe("official"));
  it("citations length >= 2 (Moreno / Shannon)", () => {
    expect(urban15MinManifest.citations?.length ?? 0).toBeGreaterThanOrEqual(2);
    expect(urban15MinManifest.citations?.some((c) => c.label.includes("Moreno"))).toBe(true);
    expect(urban15MinManifest.citations?.some((c) => c.label.includes("Shannon"))).toBe(true);
  });
  it("declares exactly 4 nodes", () => {
    expect(urban15MinManifest.nodes?.length).toBe(4);
    expect(KINDS).toEqual(["math.isochrone_walkshed", "math.land_use_entropy", "solid.tod_district_masterplan", "solid.transit_corridor_blocks"]);
  });
  it("declares exactly 4 commands", () => {
    expect(URBAN_15MIN_COMMANDS.length).toBe(4);
    expect(urban15MinManifest.commands).toEqual([...URBAN_15MIN_COMMANDS]);
  });
  it("registering all 7 official plugins gives enabledIds().length === 7", () => expect(freshRegistry().enabledIds()).toHaveLength(7));
  it("toggle off/on hot-swaps the 15-minute-city plugin", () => {
    const reg = freshRegistry();
    expect(reg.toggle(URBAN_15MIN_PLUGIN_ID)).toBe(false);
    expect(reg.isEnabled(URBAN_15MIN_PLUGIN_ID)).toBe(false);
    expect(reg.toggle(URBAN_15MIN_PLUGIN_ID)).toBe(true);
    expect(reg.isEnabled(URBAN_15MIN_PLUGIN_ID)).toBe(true);
  });
  it("returning-user upgrade keeps the 7th plugin enabled", () => {
    const storage = memStorage();
    const first = new PluginRegistry(storage);
    for (const p of OFFICIAL_PLUGINS.slice(0, 6)) first.register(p);
    expect(first.enabledIds()).toHaveLength(6);
    const second = new PluginRegistry(storage);
    for (const p of OFFICIAL_PLUGINS) second.register(p);
    expect(second.isEnabled(URBAN_15MIN_PLUGIN_ID)).toBe(true);
    expect(second.enabledIds()).toHaveLength(7);
  });
});

describe("261 == 261 Catalog Parity & evaluateV9Node / evaluateGraphLocal", () => {
  it("buildCatalog().length === 261", () => expect(buildCatalog().length).toBe(261));
  it("unique catalog kinds === 261", () => expect(new Set(buildCatalog().map((s) => s.kind)).size).toBe(261));
  it("does not include the removed freecad.sync node", () => expect(buildCatalog().map((s) => s.kind)).not.toContain("freecad.sync"));
  it("all 4 kinds are in the catalog", () => {
    const kinds = new Set(buildCatalog().map((s) => s.kind));
    for (const k of KINDS) expect(kinds.has(k), k).toBe(true);
  });
  it("all 4 kinds are in V9_NODE_KINDS", () => {
    for (const k of KINDS) expect(V9_NODE_KINDS.has(k), k).toBe(true);
  });
  it("evaluating all 4 nodes via evaluateV9Node returns non-null outputs", () => {
    for (const k of KINDS) {
      const out = evaluateV9Node(k, {});
      expect(out, k).not.toBeNull();
      expect(Object.keys(out ?? {}).length).toBeGreaterThan(0);
    }
  });
  it("isochrone node emits a Geometry heatmap output", () => {
    const out = evaluateV9Node("math.isochrone_walkshed", {});
    expect(out?.heatmap?.kind).toBe("Geometry");
    expect(out?.contours?.kind).toBe("CurveList");
  });
  it("TOD node emits Geometry geometry and heatmap outputs", () => {
    const out = evaluateV9Node("solid.tod_district_masterplan", {});
    expect(out?.geometry?.kind).toBe("Geometry");
    expect(out?.heatmap?.kind).toBe("Geometry");
    expect(out?.greenways?.kind).toBe("CurveList");
  });
  it("evaluateGraphLocal on buildFifteenMinDistrictShowcase() produces 0 error diagnostics", () => {
    const res = evaluateGraphLocal(buildFifteenMinDistrictShowcase());
    expect(res.diagnostics.filter((d) => d.severity === "error")).toHaveLength(0);
  });
});

describe("16th Showcase ShowcaseFifteenMinDistrict & removed UI wiring", () => {
  it("getShowcaseBlueprint(fifteen_min_district) has name showcase_v9_fifteen_min_district", () => expect(getShowcaseBlueprint("fifteen_min_district").name).toBe("showcase_v9_fifteen_min_district"));
  it("buildFifteenMinDistrictShowcase matches the routed blueprint and carries the TOD node", () => {
    const direct = buildFifteenMinDistrictShowcase();
    const routed = getShowcaseBlueprint("fifteen_min_district");
    expect(direct.name).toBe(routed.name);
    expect(direct.nodes.map((n) => n.kind)).toContain("solid.tod_district_masterplan");
  });
  it("evaluates via evaluateGraphLocal to at least 2 meshes", () => expect(evaluateGraphLocal(getShowcaseBlueprint("fifteen_min_district")).meshes.length).toBeGreaterThanOrEqual(2));
  it("emits a TodDistrictMassing mesh", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("fifteen_min_district"));
    const m = res.meshes.find((x) => x.name === "TodDistrictMassing") ?? res.meshes[0];
    expect(m).toBeDefined();
    expect(m?.positions.length).toBeGreaterThan(0);
  });
  it("emits a WalkshedIsochroneHeatmap mesh", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("fifteen_min_district"));
    const m = res.meshes.find((x) => x.name === "WalkshedIsochroneHeatmap") ?? res.meshes.find((x) => x.heatmapMeta?.palette === "viridis");
    expect(m).toBeDefined();
    expect(m?.positions.length).toBeGreaterThan(0);
  });
  it("WalkshedIsochroneHeatmap vertexColors?.length === positions.length", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("fifteen_min_district"));
    const m = res.meshes.find((x) => x.name === "WalkshedIsochroneHeatmap") ?? res.meshes.find((x) => x.heatmapMeta?.palette === "viridis");
    expect(m?.vertexColors?.length).toBe(m?.positions.length);
  });
  it("WalkshedIsochroneHeatmap heatmapMeta?.palette === viridis", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("fifteen_min_district"));
    const m = res.meshes.find((x) => x.name === "WalkshedIsochroneHeatmap") ?? res.meshes.find((x) => x.heatmapMeta?.palette === "viridis");
    expect(m?.heatmapMeta?.palette).toBe("viridis");
  });
  it("res.curves.length >= 2 from the greenway preview", () => expect(evaluateGraphLocal(getShowcaseBlueprint("fifteen_min_district")).curves.length).toBeGreaterThanOrEqual(2));
  it("commands source wires WalkshedIsochrone", () => expect(String(rawCommandsSource)).toContain("WalkshedIsochrone"));
  it("commands source wires LandUseEntropy", () => expect(String(rawCommandsSource)).toContain("LandUseEntropy"));
  it("commands source wires TodMasterplan", () => expect(String(rawCommandsSource)).toContain("TodMasterplan"));
  it("commands source wires TransitCorridor", () => expect(String(rawCommandsSource)).toContain("TransitCorridor"));
  it("commands source does not wire removed ShowcaseFifteenMinDistrict", () => expect(String(rawCommandsSource)).not.toContain("ShowcaseFifteenMinDistrict"));
  it("App source initialises enabled-plugin count with OFFICIAL_PLUGIN_IDS", () => expect(String(rawAppSource)).toContain("OFFICIAL_PLUGIN_IDS"));
  it("plugin commands source references urban-15min-city", () => expect(String(rawPluginCommandsSource)).toContain("urban-15min-city"));
  it("App source no longer references ShowcaseFifteenMinDistrict / fifteen_min_district (removed)", () => {
    expect(String(rawAppSource)).not.toContain("ShowcaseFifteenMinDistrict");
    expect(String(rawAppSource)).not.toContain("fifteen_min_district");
    expect(String(rawPluginCommandsSource)).not.toContain("ShowcaseFifteenMinDistrict");
    expect(String(rawPluginCommandsSource)).not.toContain("fifteen_min_district");
  });
  it("PluginManagerModal wires urban-15min-city but not the removed fifteen-min showcase card", () => {
    expect(String(rawModalSource)).toContain("urban-15min-city");
    expect(String(rawModalSource)).not.toContain("plugin-card-load-fifteen-min-showcase");
    expect(String(rawModalSource)).not.toContain("fifteen_min_district");
  });
  it("RhinoMenuBar no longer references the fifteen_min_district showcase command (removed)", () => {
    expect(String(rawMenuSource)).not.toContain("fifteen_min_district");
    expect(String(rawMenuSource)).not.toContain("ShowcaseFifteenMinDistrict");
  });
});
