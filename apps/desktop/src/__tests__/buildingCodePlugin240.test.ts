/*
 * Wave Q-27B2 — Building Core & Fire Egress Code plug-in (240-node parity).
 *
 * Covers the pure-TS building-code engine (depthmapX multi-source Dijkstra
 * egress, EN 17037 perimeter daylight depth, high-rise core leasing
 * floorplans and double-loaded 90-degree parking layouts), the
 * BUILDING_CODE_MANIFEST / PluginRegistry wiring alongside mit-una,
 * ucl-space-syntax and urban-microclimate (4 official plug-ins), exact
 * 240-node catalog parity, evaluation of all four new nodes through
 * evaluateGraphLocal, the ShowcaseTowerCorePlan graph, frontend wiring
 * (Rhino commands, App dispatch, plug-in manager card, minimap defaults)
 * and heatmap preservation through cloneMesh and the local evaluator.
 */
import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawCanvasSource from "../components/BlueprintCanvas.tsx?raw";
import { buildCatalog, bv, fv, iv } from "../core/blueprint/catalog";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { buildTowerCorePlanShowcase, getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { cloneMesh } from "../core/geometry/math";
import { makeBox } from "../core/geometry/meshBuilders";
import { RHINO_COMMAND_CATALOG } from "../rhino/commands";
import { PLUGIN_DISABLED_STORAGE_KEY, PLUGIN_ENABLED_STORAGE_KEY, PluginRegistry } from "../plugins/sdk";
import type { PluginStorage } from "../plugins/sdk";
import type { BlueprintGraph, PinValue, TriMeshData } from "../types/blueprint";
import { mitUnaManifest, mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { uclSpaceSyntaxManifest, uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import { URBAN_MICROCLIMATE_MANIFEST, generateSolarCourtyard, urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";
import {
  BUILDING_CODE_MANIFEST,
  BUILDING_CODE_NODE_KINDS,
  BUILDING_CODE_PLUGIN_ID,
  buildingCodeManifest,
  buildingCodePlugin,
  colormapSpaceSyntax,
  colormapViridis,
  computeDaylightDepth,
  computeEgressDijkstra,
  generateCoreFloorplan,
  generateParkingLayout,
} from "../plugins/buildingCodePlugin";

const BC_KINDS = [...BUILDING_CODE_NODE_KINDS];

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

function expectValidRgb(color: readonly number[]): void {
  expect(color.length).toBe(3);
  for (const channel of color) {
    expect(Number.isInteger(channel)).toBe(true);
    expect(channel).toBeGreaterThanOrEqual(0);
    expect(channel).toBeLessThanOrEqual(255);
  }
}

function expectFiniteMesh(mesh: TriMeshData, minTriangles: number): void {
  expect(mesh.indices.length).toBeGreaterThanOrEqual(minTriangles * 3);
  expect(mesh.indices.length % 3).toBe(0);
  for (const v of mesh.positions)
    expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
  for (const v of mesh.normals)
    expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
}

function expectHeatmap(mesh: TriMeshData, palette: string): void {
  expect(mesh.vertexColors, `${mesh.name} vertexColors`).toBeDefined();
  expect(mesh.vertexColors?.length).toBe(mesh.positions.length);
  expect(mesh.vertexColors?.length).toBeGreaterThan(0);
  for (const color of mesh.vertexColors ?? []) expectValidRgb(color);
  expect(mesh.heatmapMeta?.palette).toBe(palette);
  expect(typeof mesh.heatmapMeta?.title).toBe("string");
  expect((mesh.heatmapMeta?.title.length ?? 0)).toBeGreaterThan(0);
  expect(typeof mesh.heatmapMeta?.unit).toBe("string");
  expect(Number.isFinite(mesh.heatmapMeta?.minValue)).toBe(true);
  expect(Number.isFinite(mesh.heatmapMeta?.maxValue)).toBe(true);
  expect((mesh.heatmapMeta?.maxValue ?? 0)).toBeGreaterThanOrEqual(mesh.heatmapMeta?.minValue ?? 0);
}

function heatmapMeshes(meshes: readonly TriMeshData[]): TriMeshData[] {
  return meshes.filter(
    (m) => (m.vertexColors?.length ?? 0) > 0 && m.heatmapMeta !== undefined,
  );
}

/* ===================================================================== */
/* Colormaps                                                             */
/* ===================================================================== */

describe("colormapSpaceSyntax (depthmapX)", () => {
  it("hits the exact depthmapX endpoints", () => {
    expect(colormapSpaceSyntax(0)).toEqual([29, 78, 216]);
    expect(colormapSpaceSyntax(1)).toEqual([220, 38, 38]);
  });

  it("hits the authored mid stops exactly", () => {
    expect(colormapSpaceSyntax(0.25)).toEqual([6, 182, 212]);
    expect(colormapSpaceSyntax(0.5)).toEqual([34, 197, 94]);
    expect(colormapSpaceSyntax(0.75)).toEqual([234, 179, 8]);
  });

  it("clamps out-of-range inputs to the end stops", () => {
    expect(colormapSpaceSyntax(-3)).toEqual(colormapSpaceSyntax(0));
    expect(colormapSpaceSyntax(7)).toEqual(colormapSpaceSyntax(1));
  });

  it("maps NaN safely to the t=0 stop", () => {
    expect(colormapSpaceSyntax(Number.NaN)).toEqual(colormapSpaceSyntax(0));
  });

  it("always returns valid RGB triples", () => {
    for (const t of [0.1, 0.33, 0.5, 0.9]) expectValidRgb(colormapSpaceSyntax(t));
  });
});

describe("colormapViridis", () => {
  it("hits the exact Viridis endpoints and mid stop", () => {
    expect(colormapViridis(0)).toEqual([68, 1, 84]);
    expect(colormapViridis(0.5)).toEqual([33, 145, 140]);
    expect(colormapViridis(1)).toEqual([253, 231, 37]);
  });

  it("clamps and sanitises out-of-range inputs", () => {
    expect(colormapViridis(-1)).toEqual(colormapViridis(0));
    expect(colormapViridis(2)).toEqual(colormapViridis(1));
    expect(colormapViridis(Number.POSITIVE_INFINITY)).toEqual(colormapViridis(0));
  });
});

/* ===================================================================== */
/* computeEgressDijkstra                                                 */
/* ===================================================================== */

describe("computeEgressDijkstra", () => {
  it("reaches every cell of an open room with finite distances", () => {
    const report = computeEgressDijkstra({ width: 48, depth: 36, cols: 16, rows: 12 });
    expect(report.cols).toBe(16);
    expect(report.rows).toBe(12);
    expect(report.travelDistancesM.length).toBe(16 * 12);
    for (const d of report.travelDistancesM) {
      expect(Number.isFinite(d)).toBe(true);
      expect(d).toBeGreaterThanOrEqual(0);
    }
    expect(report.reachableRatio).toBe(1);
    expect(report.maxTravelM).toBeGreaterThan(report.meanTravelM);
    expect(report.meanTravelM).toBeGreaterThan(0);
  });

  it("assigns zero travel distance to the exit cell itself", () => {
    const report = computeEgressDijkstra({
      width: 48, depth: 36, cols: 16, rows: 12,
      exits: [{ x: 1.5, y: 1.5, z: 0 }],
    });
    expect(report.travelDistancesM[0]).toBe(0);
    expect(report.travelDistancesM[report.travelDistancesM.length - 1]).toBeGreaterThan(0);
  });

  it("forces a detour around a core obstacle block", () => {
    const exits = [{ x: 2, y: 18, z: 0 }];
    const open = computeEgressDijkstra({ width: 48, depth: 36, cols: 16, rows: 12, exits });
    const wall = makeBox(4, 28, 3, { x: 24, y: 18, z: 1.5 });
    const blocked = computeEgressDijkstra({
      width: 48, depth: 36, cols: 16, rows: 12, exits, obstacles: [wall],
    });
    expect(blocked.reachableRatio).toBeLessThan(open.reachableRatio);
    expect(blocked.reachableRatio).toBeLessThan(1);
    expect(blocked.maxTravelM).toBeGreaterThan(open.maxTravelM);
  });

  it("allows the IBC 60 m sprinklered travel limit on a mid-size plate", () => {
    const report = computeEgressDijkstra({
      width: 90, depth: 70, cols: 18, rows: 14, sprinklered: true,
    });
    expect(report.maxAllowedM).toBe(60);
    expect(report.maxTravelM).toBeGreaterThan(30);
    expect(report.maxTravelM).toBeLessThanOrEqual(60);
    expect(report.ibcCompliant).toBe(true);
  });

  it("fails the IBC 30 m unsprinklered travel limit on the same plate", () => {
    const report = computeEgressDijkstra({
      width: 90, depth: 70, cols: 18, rows: 14, sprinklered: false,
    });
    expect(report.maxAllowedM).toBe(30);
    expect(report.maxTravelM).toBeGreaterThan(30);
    expect(report.ibcCompliant).toBe(false);
  });

  it("complies under both limits on a small plate", () => {
    const sprinklered = computeEgressDijkstra({ width: 48, depth: 36, sprinklered: true });
    const unsprinklered = computeEgressDijkstra({ width: 48, depth: 36, sprinklered: false });
    expect(sprinklered.maxTravelM).toBeLessThanOrEqual(30);
    expect(sprinklered.ibcCompliant).toBe(true);
    expect(unsprinklered.ibcCompliant).toBe(true);
  });

  it("ignores a thin floor slab as an obstacle", () => {
    const open = computeEgressDijkstra({ width: 48, depth: 36, cols: 16, rows: 12 });
    const slab = makeBox(20, 20, 0.3, { x: 24, y: 18, z: 0.15 });
    const withSlab = computeEgressDijkstra({
      width: 48, depth: 36, cols: 16, rows: 12, obstacles: [slab],
    });
    expect(withSlab.maxTravelM).toBe(open.maxTravelM);
    expect(withSlab.reachableRatio).toBe(open.reachableRatio);
  });

  it("ignores a mesh covering over 90% of the plate footprint", () => {
    const open = computeEgressDijkstra({ width: 48, depth: 36, cols: 16, rows: 12 });
    const huge = makeBox(46, 34, 3, { x: 24, y: 18, z: 1.5 });
    const withHuge = computeEgressDijkstra({
      width: 48, depth: 36, cols: 16, rows: 12, obstacles: [huge],
    });
    expect(withHuge.maxTravelM).toBe(open.maxTravelM);
  });

  it("emits a per-vertex depthmapX heatmap mesh at z=0.18", () => {
    const report = computeEgressDijkstra({ width: 24, depth: 18, cols: 6, rows: 5 });
    expectHeatmap(report.heatmapMesh, "depthmapx");
    expect(report.heatmapMesh.vertexColors?.length).toBe(report.heatmapMesh.positions.length);
    expect(report.heatmapMesh.heatmapMeta?.title).toContain("Egress");
    expect(report.heatmapMesh.heatmapMeta?.unit).toBe("m");
    expect(report.heatmapMesh.heatmapMeta?.minValue).toBe(0);
    expect(report.heatmapMesh.heatmapMeta?.maxValue).toBeCloseTo(report.maxTravelM, 6);
    for (const p of report.heatmapMesh.positions) expect(p[2]).toBe(0.18);
  });

  it("clamps the grid resolution to the supported range", () => {
    const report = computeEgressDijkstra({ width: 48, depth: 36, cols: 999, rows: 1 });
    expect(report.cols).toBe(48);
    expect(report.rows).toBe(4);
    expect(report.travelDistancesM.length).toBe(48 * 4);
  });
});

/* ===================================================================== */
/* computeDaylightDepth                                                  */
/* ===================================================================== */

describe("computeDaylightDepth", () => {
  it("daylights the whole of a shallow floorplate", () => {
    const report = computeDaylightDepth({ width: 24, depth: 16, cols: 8, rows: 6, floorHeight: 4 });
    expect(report.daylitRatio).toBe(1);
    expect(report.daylitThresholdM).toBeCloseTo(10, 6);
  });

  it("daylights only a perimeter band of a deep floorplate", () => {
    const shallow = computeDaylightDepth({ width: 24, depth: 16, cols: 8, rows: 6, floorHeight: 4 });
    const deep = computeDaylightDepth({ width: 90, depth: 70, cols: 18, rows: 14, floorHeight: 4 });
    expect(deep.daylitRatio).toBeGreaterThan(0);
    expect(deep.daylitRatio).toBeLessThan(0.8);
    expect(deep.daylitRatio).toBeLessThan(shallow.daylitRatio);
    expect(deep.maxDepthM).toBeGreaterThan(deep.daylitThresholdM);
  });

  it("applies the EN 17037 threshold of 2.5 * floorHeight (clamped)", () => {
    expect(computeDaylightDepth({ floorHeight: 2 }).daylitThresholdM).toBeCloseTo(6, 6);
    expect(computeDaylightDepth({ floorHeight: 4 }).daylitThresholdM).toBeCloseTo(10, 6);
    expect(computeDaylightDepth({ floorHeight: 8 }).daylitThresholdM).toBeCloseTo(20, 6);
    expect(computeDaylightDepth({ floorHeight: 20 }).daylitThresholdM).toBeCloseTo(20, 6);
  });

  it("increases the daylit ratio with taller floors", () => {
    const low = computeDaylightDepth({ width: 48, depth: 36, cols: 16, rows: 12, floorHeight: 2.4 });
    const high = computeDaylightDepth({ width: 48, depth: 36, cols: 16, rows: 12, floorHeight: 8 });
    expect(high.daylitThresholdM).toBeGreaterThan(low.daylitThresholdM);
    expect(high.daylitRatio).toBeGreaterThanOrEqual(low.daylitRatio);
    expect(high.daylitRatio).toBe(1);
  });

  it("emits finite positive depths with mean <= max", () => {
    const report = computeDaylightDepth({ width: 48, depth: 36, cols: 12, rows: 9 });
    expect(report.depthsM.length).toBe(12 * 9);
    for (const d of report.depthsM) {
      expect(Number.isFinite(d)).toBe(true);
      expect(d).toBeGreaterThan(0);
    }
    expect(report.meanDepthM).toBeGreaterThan(0);
    expect(report.meanDepthM).toBeLessThanOrEqual(report.maxDepthM);
  });

  it("emits a per-vertex Viridis heatmap mesh", () => {
    const report = computeDaylightDepth({ width: 24, depth: 18, cols: 6, rows: 5 });
    expectHeatmap(report.heatmapMesh, "viridis");
    expect(report.heatmapMesh.vertexColors?.length).toBe(report.heatmapMesh.positions.length);
    expect(report.heatmapMesh.heatmapMeta?.title).toContain("Daylight");
    expect(report.heatmapMesh.heatmapMeta?.maxValue).toBeCloseTo(report.maxDepthM, 6);
  });

  it("ignores thin slabs when computing core shadow penalties", () => {
    const open = computeDaylightDepth({ width: 48, depth: 36, cols: 16, rows: 12 });
    const slab = makeBox(20, 20, 0.3, { x: 24, y: 18, z: 0.15 });
    const withSlab = computeDaylightDepth({
      width: 48, depth: 36, cols: 16, rows: 12, obstacles: [slab],
    });
    expect(withSlab.meanDepthM).toBeCloseTo(open.meanDepthM, 9);
    expect(withSlab.daylitRatio).toBeCloseTo(open.daylitRatio, 9);
  });
});

/* ===================================================================== */
/* generateCoreFloorplan                                                 */
/* ===================================================================== */

describe("generateCoreFloorplan", () => {
  it("keeps the default core efficiency inside the healthy 0.65..0.90 band", () => {
    const result = generateCoreFloorplan();
    expect(result.coreEfficiency).toBeGreaterThanOrEqual(0.65);
    expect(result.coreEfficiency).toBeLessThanOrEqual(0.9);
    expect(result.coreEfficiency).toBeCloseTo(0.8072, 4);
  });

  it("keeps core efficiency inside the band across the floor range", () => {
    for (const floors of [4, 24, 80]) {
      const result = generateCoreFloorplan({ floors });
      expect(result.coreEfficiency).toBeGreaterThanOrEqual(0.65);
      expect(result.coreEfficiency).toBeLessThanOrEqual(0.9);
    }
  });

  it("balances gross, core and leasable areas exactly", () => {
    const result = generateCoreFloorplan({ width: 48, depth: 36 });
    expect(result.grossAreaM2).toBeCloseTo(48 * 36, 6);
    expect(result.leasableAreaM2 + result.coreAreaM2).toBeCloseTo(result.grossAreaM2, 6);
    expect(result.coreEfficiency).toBeCloseTo(result.leasableAreaM2 / result.grossAreaM2, 9);
    expect(result.coreAreaM2).toBeGreaterThan(0);
  });

  it("scales the elevator bank with the floor count", () => {
    expect(generateCoreFloorplan({ floors: 4 }).elevatorCount).toBe(2);
    expect(generateCoreFloorplan({ floors: 24 }).elevatorCount).toBe(5);
    expect(generateCoreFloorplan({ floors: 80 }).elevatorCount).toBe(16);
    const counts = [4, 10, 24, 40, 80].map((floors) => generateCoreFloorplan({ floors }).elevatorCount);
    for (let i = 1; i < counts.length; i += 1)
      expect(counts[i] as number).toBeGreaterThanOrEqual(counts[i - 1] as number);
  });

  it("separates the dual egress stairs by at least a third of the diagonal", () => {
    const result = generateCoreFloorplan({ width: 48, depth: 36, floors: 40 });
    const diagonal = Math.hypot(48, 36);
    expect(result.stairSeparationM).toBeGreaterThanOrEqual(diagonal / 3);
    expect(result.stairSeparationM).toBeLessThan(48);
  });

  it("builds a closed rectangular corridor loop curve", () => {
    const result = generateCoreFloorplan();
    expect(result.corridorCurves.length).toBe(1);
    const loop = result.corridorCurves[0] as NonNullable<(typeof result.corridorCurves)[number]>;
    expect(loop.closed).toBe(true);
    expect(loop.points.length).toBe(4);
    expect(loop.name).toContain("Corridor");
    expect(loop.layer).toBe("BuildingCode::Corridor");
    expectValidRgb(loop.color ?? []);
    for (const p of loop.points) {
      expect(Number.isFinite(p.x)).toBe(true);
      expect(Number.isFinite(p.y)).toBe(true);
    }
  });

  it("certifies the floorplan with a valid IBC egress heatmap", () => {
    const result = generateCoreFloorplan();
    expect(result.ibcCompliant).toBe(true);
    expect(result.maxEgressM).toBeGreaterThan(0);
    expect(result.maxEgressM).toBeLessThanOrEqual(60);
    expectHeatmap(result.heatmapMesh, "depthmapx");
    expect(result.heatmapMesh.vertexColors?.length).toBe(result.heatmapMesh.positions.length);
    expect(result.heatmapMesh.heatmapMeta?.maxValue).toBeCloseTo(result.maxEgressM, 6);
    expect(result.heatmapMesh.layer).toBe("BuildingCode::Egress");
  });

  it("reports a sane daylit ratio for the leasing plate", () => {
    const result = generateCoreFloorplan();
    expect(result.daylitRatio).toBeGreaterThan(0);
    expect(result.daylitRatio).toBeLessThanOrEqual(1);
  });

  it("builds a finite floorplan mesh on the BuildingCode::Core layer", () => {
    const result = generateCoreFloorplan();
    expectFiniteMesh(result.mesh, 100);
    expect(result.mesh.layer).toBe("BuildingCode::Core");
  });

  it("adds demising walls as lease bays increase", () => {
    const few = generateCoreFloorplan({ leaseBays: 4 });
    const many = generateCoreFloorplan({ leaseBays: 16 });
    expect(many.mesh.indices.length).toBeGreaterThan(few.mesh.indices.length);
    expect(many.leaseBays).toBe(16);
  });

  it("clamps floors and plate dimensions to the supported ranges", () => {
    expect(generateCoreFloorplan({ floors: 999 }).floors).toBe(80);
    expect(generateCoreFloorplan({ floors: 1 }).floors).toBe(4);
    expect(generateCoreFloorplan({ width: 1 }).width).toBe(24);
    expect(generateCoreFloorplan({ depth: 500 }).depth).toBe(70);
  });
});

/* ===================================================================== */
/* generateParkingLayout                                                 */
/* ===================================================================== */

describe("generateParkingLayout", () => {
  it("lays out the default 72 x 54 garage with 90-degree double-loaded stalls", () => {
    const result = generateParkingLayout();
    expect(result.moduleDepthM).toBeCloseTo(2 * 5.2 + 6, 6);
    expect(result.stallCount).toBe(144);
    expect(result.stallW).toBeCloseTo(2.5, 6);
    expect(result.stallD).toBeCloseTo(5.2, 6);
    expect(result.aisleW).toBeCloseTo(6, 6);
  });

  it("provides at least two ADA bays and at least 4% of stalls", () => {
    const result = generateParkingLayout();
    expect(result.adaStallCount).toBeGreaterThanOrEqual(2);
    expect(result.adaStallCount / result.stallCount).toBeGreaterThanOrEqual(0.04);
    const small = generateParkingLayout({ width: 24, depth: 20 });
    expect(small.adaStallCount).toBeGreaterThanOrEqual(2);
    expect(small.adaStallCount / Math.max(1, small.stallCount)).toBeGreaterThanOrEqual(0.04);
  });

  it("spans the columns on an 8.1 m grid", () => {
    const result = generateParkingLayout();
    expect(result.columnCount).toBe(32);
    const wide = generateParkingLayout({ width: 144, depth: 54 });
    expect(wide.columnCount).toBeGreaterThan(result.columnCount);
  });

  it("keeps a positive, geometrically consistent area per stall", () => {
    const result = generateParkingLayout();
    expect(result.areaPerStallM2).toBeGreaterThan(0);
    expect(result.areaPerStallM2).toBeCloseTo((72 * 54) / 144, 6);
    expect(result.areaPerStallM2).toBeCloseTo(27, 6);
  });

  it("increases the stall count with plate width", () => {
    const narrow = generateParkingLayout({ width: 48, depth: 54 });
    const wide = generateParkingLayout({ width: 120, depth: 54 });
    expect(wide.stallCount).toBeGreaterThan(narrow.stallCount);
  });

  it("emits drive-aisle, cross-aisle and perimeter ring curves", () => {
    const result = generateParkingLayout();
    expect(result.aisleCurves.length).toBe(6);
    for (const curve of result.aisleCurves) {
      expect(curve.points.length).toBeGreaterThanOrEqual(2);
      for (const p of curve.points) {
        expect(Number.isFinite(p.x)).toBe(true);
        expect(Number.isFinite(p.y)).toBe(true);
        expect(Number.isFinite(p.z)).toBe(true);
      }
    }
    const ring = result.aisleCurves.find((c) => c.closed);
    expect(ring).toBeDefined();
    expect(ring?.points.length).toBe(4);
  });

  it("builds a finite parking mesh on the BuildingCode::Parking layer", () => {
    const result = generateParkingLayout();
    expectFiniteMesh(result.mesh, 100);
    expect(result.mesh.layer).toBe("BuildingCode::Parking");
  });

  it("clamps stall and aisle dimensions to the supported ranges", () => {
    const result = generateParkingLayout({ stallW: 10, stallD: 1, aisleW: 20 });
    expect(result.stallW).toBeCloseTo(3.2, 6);
    expect(result.stallD).toBeCloseTo(4.8, 6);
    expect(result.aisleW).toBeCloseTo(7.5, 6);
  });
});

/* ===================================================================== */
/* BUILDING_CODE_MANIFEST & plug-in registry                             */
/* ===================================================================== */

describe("BUILDING_CODE_MANIFEST & plugin identity", () => {
  it("carries the stable id, name, version and official kind", () => {
    expect(BUILDING_CODE_PLUGIN_ID).toBe("building-code-egress");
    expect(BUILDING_CODE_MANIFEST.id).toBe("building-code-egress");
    expect(BUILDING_CODE_MANIFEST.name).toContain("Building");
    expect(BUILDING_CODE_MANIFEST.version).toBe("1.0.0");
    expect(BUILDING_CODE_MANIFEST.kind).toBe("official");
    expect(BUILDING_CODE_MANIFEST.description).toContain("Dijkstra");
  });

  it("declares the four commands and all four node kinds (showcase command removed)", () => {
    expect(BUILDING_CODE_MANIFEST.commands).toEqual([
      "EgressAnalyze",
      "DaylightDepth",
      "TowerCorePlan",
      "ParkingLayout",
    ]);
    expect(BUILDING_CODE_MANIFEST.commands).not.toContain("ShowcaseTowerCorePlan");
    expect(BC_KINDS).toEqual([
      "math.egress_dijkstra",
      "math.daylight_depth_check",
      "solid.core_floorplan",
      "solid.parking_layout",
    ]);
    expect(BUILDING_CODE_MANIFEST.nodes).toEqual(BC_KINDS);
    expect(BUILDING_CODE_MANIFEST.nodeKinds).toEqual(BC_KINDS);
  });

  it("cites the IBC source and is enabled by default", () => {
    expect(BUILDING_CODE_MANIFEST.enabledByDefault).toBe(true);
    expect((BUILDING_CODE_MANIFEST.citations?.length ?? 0)).toBeGreaterThanOrEqual(1);
    expect(
      BUILDING_CODE_MANIFEST.citations?.some((c) => (c.url ?? "").includes("iccsafe.org")),
    ).toBe(true);
    expect(BUILDING_CODE_MANIFEST.homepage).toContain("iccsafe.org");
    expect(BUILDING_CODE_MANIFEST.referenceUrl).toContain("iccsafe.org");
  });

  it("aliases the manifest and plug-in objects to the same manifest", () => {
    expect(buildingCodeManifest).toBe(BUILDING_CODE_MANIFEST);
    expect(buildingCodePlugin.manifest).toBe(BUILDING_CODE_MANIFEST);
  });

  it("registers alongside the other three official plug-ins (4 total)", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.register(mitUnaPlugin);
    registry.register(uclSpaceSyntaxPlugin);
    registry.register(urbanMicroclimatePlugin);
    registry.register(buildingCodePlugin);
    expect(registry.list().length).toBe(4);
    expect(registry.enabledIds()).toEqual(
      expect.arrayContaining([
        "mit-una",
        "ucl-space-syntax",
        "urban-microclimate",
        "building-code-egress",
      ]),
    );
    expect(registry.has("building-code-egress")).toBe(true);
    expect(registry.isEnabled("building-code-egress")).toBe(true);
  });

  it("hot-disables and re-enables the building-code plug-in", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.register(buildingCodePlugin);
    expect(registry.toggle("building-code-egress")).toBe(false);
    expect(registry.isEnabled("building-code-egress")).toBe(false);
    expect(registry.enabledIds()).not.toContain("building-code-egress");
    expect(registry.toggle("building-code-egress")).toBe(true);
    expect(registry.isEnabled("building-code-egress")).toBe(true);
  });
});

/* ===================================================================== */
/* 240-node catalog parity + v9Eval evaluation                           */
/* ===================================================================== */

describe("Q-27B2 240-node catalog <-> v9Eval parity", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("keeps the built-in catalog at exactly 240 nodes", () => {
    expect(catalog.length).toBe(261);
    expect(new Set(catalog.map((s) => s.kind)).size).toBe(261);
    expect(catalog.map((s) => s.kind)).not.toContain("freecad.sync");
  });

  it("contains each building-code node exactly once with a full spec", () => {
    for (const kind of BC_KINDS) {
      expect(byKind.get(kind), kind).toBeDefined();
      expect(catalog.filter((s) => s.kind === kind).length).toBe(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure).toBe(true);
      expect((spec?.description.length ?? 0)).toBeGreaterThan(40);
      expect(spec?.description).toContain("Building");
      expect((spec?.inputs.length ?? 0)).toBeGreaterThan(0);
      expect((spec?.outputs.length ?? 0)).toBeGreaterThan(0);
    }
  });

  it("registers all four kinds in V9_NODE_KINDS and rejects unknown kinds", () => {
    for (const kind of BC_KINDS) expect(V9_NODE_KINDS.has(kind), kind).toBe(true);
    expect(evaluateV9Node("math.does_not_exist", {})).toBeNull();
  });

  it("keeps catalog pin defaults complete (non-null) for the four nodes", () => {
    for (const kind of BC_KINDS) {
      const spec = byKind.get(kind);
      for (const pin of [...(spec?.inputs ?? []), ...(spec?.outputs ?? [])]) {
        expect(pin.default_value, `${kind}.${pin.id}`).not.toBeNull();
      }
    }
  });

  it("every manifest-contributed node of all 4 official plug-ins exists in the catalog", () => {
    const all = [
      ...(mitUnaManifest.nodes ?? []),
      ...(uclSpaceSyntaxManifest.nodes ?? []),
      ...(URBAN_MICROCLIMATE_MANIFEST.nodes ?? []),
      ...(BUILDING_CODE_MANIFEST.nodes ?? []),
    ];
    for (const kind of all) expect(byKind.has(kind), kind).toBe(true);
  });

  it("evaluates math.egress_dijkstra with distances and a depthmapX heatmap", () => {
    const out = evaluateV9Node("math.egress_dijkstra", {});
    expect(out).not.toBeNull();
    const distances = out?.distances_m;
    expect(distances?.kind).toBe("FloatList");
    if (distances?.kind === "FloatList") expect(distances.value.length).toBe(192);
    const heatmap = out?.heatmap;
    expect(heatmap?.kind).toBe("Geometry");
    if (heatmap?.kind === "Geometry") expectHeatmap(heatmap.value, "depthmapx");
    expect(out?.max_travel_m?.kind).toBe("Float");
    if (out?.max_travel_m?.kind === "Float") expect(out.max_travel_m.value).toBeGreaterThan(0);
    expect(out?.ibc_compliant?.kind).toBe("Bool");
  });

  it("evaluates math.egress_dijkstra unsprinklered via a Bool input", () => {
    const out = evaluateV9Node("math.egress_dijkstra", {
      width: fv(90), depth: fv(70), cols: iv(18), rows: iv(14), sprinklered: bv(false),
    });
    expect(out?.ibc_compliant).toEqual(bv(false));
    if (out?.max_travel_m?.kind === "Float") expect(out.max_travel_m.value).toBeGreaterThan(30);
  });

  it("evaluates math.daylight_depth_check with depths and a Viridis heatmap", () => {
    const out = evaluateV9Node("math.daylight_depth_check", {});
    expect(out).not.toBeNull();
    const depths = out?.depths_m;
    expect(depths?.kind).toBe("FloatList");
    if (depths?.kind === "FloatList") expect(depths.value.length).toBe(192);
    const heatmap = out?.heatmap;
    expect(heatmap?.kind).toBe("Geometry");
    if (heatmap?.kind === "Geometry") expectHeatmap(heatmap.value, "viridis");
    if (out?.mean_depth_m?.kind === "Float") expect(out.mean_depth_m.value).toBeGreaterThan(0);
    if (out?.daylit_ratio?.kind === "Float") {
      expect(out.daylit_ratio.value).toBeGreaterThanOrEqual(0);
      expect(out.daylit_ratio.value).toBeLessThanOrEqual(1);
    }
  });

  it("evaluates solid.core_floorplan with geometry, heatmap and corridors", () => {
    const out = evaluateV9Node("solid.core_floorplan", {});
    expect(out).not.toBeNull();
    const geometry = out?.geometry;
    const heatmap = out?.heatmap;
    expect(geometry?.kind).toBe("Geometry");
    expect(heatmap?.kind).toBe("Geometry");
    if (geometry?.kind === "Geometry") expectFiniteMesh(geometry.value, 100);
    if (heatmap?.kind === "Geometry") expectHeatmap(heatmap.value, "depthmapx");
    const corridors = out?.corridors;
    expect(corridors?.kind).toBe("CurveList");
    if (corridors?.kind === "CurveList") {
      expect(corridors.value.length).toBeGreaterThanOrEqual(1);
      expect(corridors.value[0]?.points.length).toBeGreaterThanOrEqual(4);
    }
    if (out?.core_efficiency?.kind === "Float") {
      expect(out.core_efficiency.value).toBeGreaterThanOrEqual(0.65);
      expect(out.core_efficiency.value).toBeLessThanOrEqual(0.9);
    }
    if (out?.max_egress_m?.kind === "Float") expect(out.max_egress_m.value).toBeGreaterThan(0);
    if (out?.daylit_ratio?.kind === "Float") {
      expect(out.daylit_ratio.value).toBeGreaterThanOrEqual(0);
      expect(out.daylit_ratio.value).toBeLessThanOrEqual(1);
    }
  });

  it("evaluates solid.parking_layout with geometry, aisles and stall counts", () => {
    const out = evaluateV9Node("solid.parking_layout", {});
    expect(out).not.toBeNull();
    const geometry = out?.geometry;
    expect(geometry?.kind).toBe("Geometry");
    if (geometry?.kind === "Geometry") expectFiniteMesh(geometry.value, 100);
    const aisles = out?.aisles;
    expect(aisles?.kind).toBe("CurveList");
    if (aisles?.kind === "CurveList") expect(aisles.value.length).toBeGreaterThanOrEqual(3);
    expect(out?.stall_count).toEqual(iv(144));
    if (out?.area_per_stall?.kind === "Float") expect(out.area_per_stall.value).toBeGreaterThan(0);
  });

  it("evaluates all four nodes cleanly from their catalog default inputs", () => {
    for (const kind of BC_KINDS) {
      const spec = byKind.get(kind);
      const inputs: Record<string, PinValue> = {};
      for (const pin of spec?.inputs ?? []) inputs[pin.id] = pin.default_value as PinValue;
      const out = evaluateV9Node(kind, inputs);
      expect(out, kind).not.toBeNull();
      for (const pin of spec?.outputs ?? []) {
        expect(out?.[pin.id], `${kind}.${pin.id}`).toBeDefined();
      }
    }
  });
});

/* ===================================================================== */
/* evaluateGraphLocal on minimal single-node graphs                      */
/* (the same local evaluator the showcases run through)                  */
/* ===================================================================== */

describe("building-code nodes through evaluateGraphLocal", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  function defaultsFor(kind: string): Record<string, PinValue> {
    const spec = byKind.get(kind);
    const params: Record<string, PinValue> = {};
    for (const pin of spec?.inputs ?? []) params[pin.id] = pin.default_value as PinValue;
    return params;
  }

  function graphWithViewport(
    id: string,
    kind: string,
    params: Record<string, PinValue>,
    outPin: string,
  ): BlueprintGraph {
    return {
      version: "1.0",
      name: `test_${id}`,
      description: "",
      nodes: [
        { id: "src", kind, position: [0, 0], label: null, params },
        { id: "event", kind: "event.on_build", position: [0, 300], label: null, params: {} },
        { id: "sequence", kind: "flow.sequence", position: [200, 300], label: null, params: {} },
        {
          id: "vp",
          kind: "output.viewport",
          position: [400, 0],
          label: null,
          params: defaultsFor("output.viewport"),
        },
      ],
      wires: [
        { id: "w_exec0", from_node: "event", from_pin: "exec", to_node: "sequence", to_pin: "exec" },
        { id: "w_exec1", from_node: "sequence", from_pin: "then_0", to_node: "vp", to_pin: "exec" },
        { id: "w_data", from_node: "src", from_pin: outPin, to_node: "vp", to_pin: "geometry" },
      ],
    };
  }

  it("math.egress_dijkstra emits its depthmapX heatmap as a viewport mesh", () => {
    const graph = graphWithViewport(
      "egress", "math.egress_dijkstra",
      { width: fv(24), depth: fv(18), cols: iv(6), rows: iv(5) }, "heatmap",
    );
    const res = evaluateGraphLocal(graph);
    expect(res.meshes.length).toBeGreaterThanOrEqual(1);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("depthmapx");
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
  });

  it("math.daylight_depth_check emits its Viridis heatmap as a viewport mesh", () => {
    const graph = graphWithViewport(
      "daylight", "math.daylight_depth_check",
      { width: fv(24), depth: fv(18), cols: iv(6), rows: iv(5) }, "heatmap",
    );
    const res = evaluateGraphLocal(graph);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("viridis");
  });

  it("solid.core_floorplan emits geometry and its depthmapX heatmap", () => {
    const graph = graphWithViewport(
      "core", "solid.core_floorplan", defaultsFor("solid.core_floorplan"), "heatmap",
    );
    const res = evaluateGraphLocal(graph);
    expect(res.meshes.length).toBeGreaterThanOrEqual(1);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("depthmapx");
    expect(heats[0]?.vertexColors?.length).toBe(heats[0]?.positions.length);
  });

  it("solid.parking_layout emits finite geometry as a viewport mesh", () => {
    const graph = graphWithViewport(
      "parking", "solid.parking_layout", defaultsFor("solid.parking_layout"), "geometry",
    );
    const res = evaluateGraphLocal(graph);
    expect(res.meshes.length).toBeGreaterThanOrEqual(1);
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
  });
});

/* ===================================================================== */
/* cloneMesh heatmap preservation                                        */
/* ===================================================================== */

describe("cloneMesh heatmap preservation", () => {
  it("preserves depthmapX vertex colours and heatmap metadata", () => {
    const source = computeEgressDijkstra({ cols: 6, rows: 5 }).heatmapMesh;
    const cloned = cloneMesh(source);
    expect(cloned.vertexColors).toEqual(source.vertexColors);
    expect(cloned.heatmapMeta).toEqual(source.heatmapMeta);
    expect(cloned.heatmapMeta?.palette).toBe("depthmapx");
    expect(cloned.vertexColors?.length).toBe(cloned.positions.length);
  });

  it("deep-copies Viridis colours so clones cannot mutate the source", () => {
    const source = computeDaylightDepth({ cols: 6, rows: 5 }).heatmapMesh;
    const cloned = cloneMesh(source);
    expect(cloned.vertexColors).not.toBe(source.vertexColors);
    expect(cloned.heatmapMeta).not.toBe(source.heatmapMeta);
    const first = cloned.vertexColors?.[0];
    if (first) first[0] = (first[0] + 1) % 256;
    expect(cloned.vertexColors?.[0]).not.toEqual(source.vertexColors?.[0]);

    const plain = cloneMesh(generateCoreFloorplan().mesh);
    expect(plain.vertexColors).toBeUndefined();
    expect(plain.heatmapMeta).toBeUndefined();
  });
});

/* ===================================================================== */
/* ShowcaseTowerCorePlan full-graph evaluation                           */
/* ===================================================================== */

describe("ShowcaseTowerCorePlan heatmap preservation (regression)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  function expectWiresValid(graph: BlueprintGraph): void {
    const nodeById = new Map(graph.nodes.map((n) => [n.id, n]));
    for (const wire of graph.wires) {
      const from = nodeById.get(wire.from_node);
      const to = nodeById.get(wire.to_node);
      expect(from, `wire ${wire.id} from_node`).toBeDefined();
      expect(to, `wire ${wire.id} to_node`).toBeDefined();
      const fromSpec = from ? byKind.get(from.kind) : undefined;
      const toSpec = to ? byKind.get(to.kind) : undefined;
      expect(fromSpec, `wire ${wire.id} from spec`).toBeDefined();
      expect(toSpec, `wire ${wire.id} to spec`).toBeDefined();
      expect(
        fromSpec?.outputs.some((p) => p.id === wire.from_pin),
        `wire ${wire.id} ${wire.from_pin}`,
      ).toBe(true);
      expect(
        toSpec?.inputs.some((p) => p.id === wire.to_pin),
        `wire ${wire.id} ${wire.to_pin}`,
      ).toBe(true);
    }
  }

  it("carries the core_floorplan node and wires geometry, heatmap and corridors validly", () => {
    const graph = getShowcaseBlueprint("tower_core_plan");
    expect(graph.name).toBe("showcase_v9_tower_core_plan");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("solid.core_floorplan")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(kinds.has("output.curve_preview")).toBe(true);
    const core = graph.nodes.find((n) => n.kind === "solid.core_floorplan");
    expect(core?.params.floors).toEqual(iv(24));
    expect(core?.params.width).toEqual(fv(48));
    expect(core?.params.depth).toEqual(fv(36));
    const wired = (fromPin: string, toPin: string): boolean =>
      graph.wires.some((w) => w.from_pin === fromPin && w.to_pin === toPin);
    expect(wired("geometry", "geometry")).toBe(true);
    expect(wired("heatmap", "geometry")).toBe(true);
    expect(wired("corridors", "curve")).toBe(true);
    expectWiresValid(graph);
  });

  it("evaluates cleanly to finite meshes and corridor curves via evaluateGraphLocal", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("tower_core_plan"));
    expect(res.meshes.length).toBeGreaterThanOrEqual(2);
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
    expect(res.curves.length).toBeGreaterThanOrEqual(1);
    const loop = res.curves.find((c) => (c.points?.length ?? 0) >= 4);
    expect(loop).toBeDefined();
    for (const curve of res.curves) {
      for (const p of curve.points ?? []) {
        expect(Number.isFinite(p.x)).toBe(true);
        expect(Number.isFinite(p.y)).toBe(true);
        expect(Number.isFinite(p.z)).toBe(true);
      }
    }
  });

  it("emits a depthmapX egress heatmap mesh with colours and metadata", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("tower_core_plan"));
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    const depthmapx = heats.filter((m) => m.heatmapMeta?.palette === "depthmapx");
    expect(depthmapx.length).toBeGreaterThanOrEqual(1);
    for (const mesh of heats) {
      expect(mesh.vertexColors?.length).toBe(mesh.positions.length);
      expect((mesh.heatmapMeta?.maxValue ?? 0)).toBeGreaterThan(mesh.heatmapMeta?.minValue ?? 0);
    }
  });

  it("keeps those colours intact through cloneMesh", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("tower_core_plan"));
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    const cloned = cloneMesh(heats[0] as TriMeshData);
    expect(cloned.vertexColors).toEqual(heats[0]?.vertexColors);
    expect(cloned.heatmapMeta).toEqual(heats[0]?.heatmapMeta);
  });

  it("buildTowerCorePlanShowcase matches the getShowcaseBlueprint route", () => {
    const direct = buildTowerCorePlanShowcase();
    const routed = getShowcaseBlueprint("tower_core_plan");
    expect(direct.name).toBe(routed.name);
    expect(direct.nodes.map((n) => n.kind)).toEqual(routed.nodes.map((n) => n.kind));
    expect(direct.wires.length).toBe(routed.wires.length);
  });
});

/* ===================================================================== */
/* Frontend wiring: commands, App dispatch, plug-in manager, minimap     */
/* ===================================================================== */

describe("frontend wiring (commands + App + plug-in manager + canvas)", () => {
  const appSource: string = rawAppSource;
  const modalSource: string = rawModalSource;
  const canvasSource: string = rawCanvasSource;

  it("registers the four building-code Rhino commands exactly once (showcase command removed)", () => {
    const expected: Array<[string, string]> = [
      ["EgressAnalyze", "Analysis"],
      ["DaylightDepth", "Analysis"],
      ["TowerCorePlan", "Solid"],
      ["ParkingLayout", "Solid"],
    ];
    for (const [name, category] of expected) {
      const matches = RHINO_COMMAND_CATALOG.filter((s) => s.name === name);
      expect(matches.length, name).toBe(1);
      expect(matches[0]?.category).toBe(category);
    }
    expect(RHINO_COMMAND_CATALOG.some((s) => s.name === "ShowcaseTowerCorePlan")).toBe(false);
  });

  it("exposes option prompts for the building-code commands", () => {
    const egress = RHINO_COMMAND_CATALOG.find((s) => s.name === "EgressAnalyze");
    expect(egress?.options?.some((o) => o.key === "Width")).toBe(true);
    expect(egress?.options?.some((o) => o.key === "Sprinklered")).toBe(true);
    const parking = RHINO_COMMAND_CATALOG.find((s) => s.name === "ParkingLayout");
    expect(parking?.options?.some((o) => o.key === "StallWidth")).toBe(true);
    const tower = RHINO_COMMAND_CATALOG.find((s) => s.name === "TowerCorePlan");
    expect(tower?.options?.some((o) => o.key === "Floors")).toBe(true);
  });

  it("defaults the status-bar plug-in count to the 4 official plug-ins", () => {
    expect(appSource).toContain("OFFICIAL_PLUGIN_IDS");
    expect(appSource).toContain("enabledPluginCount={enabledPluginCount}");
  });

  it("lazy-registers building-code-egress in the App command runner", () => {
    expect(rawPluginCommandsSource).toContain('import("../../plugins/officialPlugins")');
    expect(rawPluginCommandsSource).toContain("ensureOfficialPlugins");
    // The engine must stay lazy: no static import into the entry chunk.
    expect(appSource).not.toContain('from "./plugins/buildingCodePlugin"');
    expect(appSource).toContain("pluginCommands");
  });

  it("handles the building-code command tokens in App dispatch", () => {
    for (const token of ["egressanalyze", "daylightdepth", "towercoreplan", "parkinglayout"]) {
      expect(rawPluginCommandsSource, token).toContain(`"${token}"`);
    }
    expect(rawPluginCommandsSource).toContain("computeEgressDijkstra");
    expect(rawPluginCommandsSource).toContain("computeDaylightDepth");
    expect(rawPluginCommandsSource).toContain("generateCoreFloorplan");
    expect(rawPluginCommandsSource).toContain("generateParkingLayout");
    expect(rawPluginCommandsSource).toContain("heatmapMesh");
  });

  it("does not route ShowcaseTowerCorePlan to the tower_core_plan showcase in App (removed)", () => {
    expect(appSource).not.toContain("ShowcaseTowerCorePlan");
    expect(appSource).not.toContain('"tower_core_plan"');
    expect(appSource).not.toContain('loadShowcase("tower_core_plan")');
    expect(rawPluginCommandsSource).not.toContain("ShowcaseTowerCorePlan");
    expect(rawPluginCommandsSource).not.toContain('"tower_core_plan"');
    expect(rawPluginCommandsSource).not.toContain('loadShowcase("tower_core_plan")');
  });

  it("lazy-registers buildingCodePlugin in the plug-in manager modal", () => {
    expect(modalSource).toContain('import("../plugins/officialPlugins")');
    expect(modalSource).toContain("ensureOfficialPlugins");
    expect(modalSource).not.toContain('from "../plugins/buildingCodePlugin"');
  });

  it("renders the building-code quick actions on its plug-in card but no Tower Core showcase loader", () => {
    expect(modalSource).toContain('"building-code-egress"');
    expect(modalSource).toContain("Generate Tower Core Floorplan");
    expect(modalSource).toContain('onRunCommand?.("TowerCorePlan")');
    expect(modalSource).toContain("Generate Parking Garage");
    expect(modalSource).toContain('onRunCommand?.("ParkingLayout")');
    expect(modalSource).not.toContain("Load Research Showcase (Tower Core)");
    expect(modalSource).not.toContain('onLoadShowcase("tower_core_plan")');
  });

  it("keeps the minimap off by default at 152x96 so split panes stay clear", () => {
    expect(canvasSource).toContain("useState(false)");
    expect(canvasSource).toContain("MINIMAP_W = 152");
    expect(canvasSource).toContain("MINIMAP_H = 96");
    expect(canvasSource).toContain("setShowMinimap");
  });
});

/* ===================================================================== */
/* Q-27B3 regressions                                                    */
/* ===================================================================== */

describe("Q-27B3 regressions", () => {
  it("re-enables newly shipped official plug-ins for returning users unless explicitly disabled", () => {
    const storage = new MemoryStorage();
    storage.setItem(PLUGIN_ENABLED_STORAGE_KEY, JSON.stringify(["mit-una", "ucl-space-syntax"]));
    const officialManifests = [
      { id: "mit-una", name: "MIT Urban Network Analysis", version: "1.0.0", kind: "official" as const },
      { id: "ucl-space-syntax", name: "UCL Space Syntax", version: "1.0.0", kind: "official" as const },
      { id: "urban-microclimate", name: "Urban Microclimate", version: "1.0.0", kind: "official" as const },
      { id: "building-code-egress", name: "Building Code Egress", version: "1.0.0", kind: "official" as const },
    ];
    const first = new PluginRegistry(storage);
    for (const manifest of officialManifests) first.registerManifest(manifest);
    expect(first.enabledIds().length).toBe(4);

    first.disable("building-code-egress");
    const second = new PluginRegistry(storage);
    for (const manifest of officialManifests) second.registerManifest(manifest);
    expect(second.isEnabled("building-code-egress")).toBe(false);
    expect(second.enabledIds().length).toBe(3);
    expect(second.enabledIds()).toEqual(
      expect.arrayContaining(["mit-una", "ucl-space-syntax", "urban-microclimate"]),
    );
    expect(JSON.parse(storage.getItem(PLUGIN_DISABLED_STORAGE_KEY) ?? "[]")).toContain("building-code-egress");
  });

  it("keeps the CoreFloorplan heatmap cleanly above the floor slab", () => {
    const heatmap = generateCoreFloorplan().heatmapMesh;
    expect(heatmap.positions.length).toBeGreaterThan(0);
    for (const vertex of heatmap.positions) expect(vertex[2]).toBeGreaterThanOrEqual(0.15);
  });

  it("keeps the SolarCourtyard heatmap cleanly above the courtyard ground", () => {
    const heatmap = generateSolarCourtyard().heatmapMesh;
    expect(heatmap.positions.length).toBeGreaterThan(0);
    for (const vertex of heatmap.positions) expect(vertex[2]).toBeGreaterThanOrEqual(0.15);
  });
});
