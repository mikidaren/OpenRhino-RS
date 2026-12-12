/*
 * Wave Q-26B3 — Urban Microclimate & Solar plug-in (236-node parity).
 *
 * Covers the pure-TS microclimate engine (Turbo/Viridis colormaps, 145-patch
 * Tregenza sky dome, annual solar radiation grid, pedestrian wind canyon,
 * UTCI comfort, solar-optimized courtyard synthesis and wind streamline
 * ribbons), the URBAN_MICROCLIMATE_MANIFEST / PluginRegistry wiring
 * alongside mit-una and ucl-space-syntax, exact 236-node catalog parity,
 * and the heatmap-preservation regression: cloneMesh AND both the
 * ShowcaseCommercialFloorplan and ShowcaseSolarCourtyard graphs must keep
 * vertexColors + heatmapMeta on at least one emitted mesh.
 */
import { describe, expect, it } from "vitest";
import { buildCatalog, fv, iv } from "../core/blueprint/catalog";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { buildSolarCourtyardShowcase, getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { cloneMesh } from "../core/geometry/math";
import { makeBox } from "../core/geometry/meshBuilders";
import type { BlueprintGraph, PinValue, TriMeshData } from "../types/blueprint";
import { PluginRegistry } from "../plugins/sdk";
import type { PluginStorage } from "../plugins/sdk";
import { mitUnaManifest, mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { uclSpaceSyntaxManifest, uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import {
  colormapTurbo,
  colormapViridis,
  computeSolarRadiationGrid,
  computeUtciComfort,
  computeWindCanyon,
  generateSolarCourtyard,
  generateWindStreamlines,
  tregenzaSkyDome,
  urbanMicroclimateManifest,
  urbanMicroclimatePlugin,
  URBAN_MICROCLIMATE_MANIFEST,
  URBAN_MICROCLIMATE_NODE_KINDS,
  URBAN_MICROCLIMATE_PLUGIN_ID,
} from "../plugins/urbanMicroclimatePlugin";

const MICRO_KINDS = [...URBAN_MICROCLIMATE_NODE_KINDS];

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

const cellIndex = (col: number, row: number, cols: number): number => row * cols + col;

/* ===================================================================== */
/* Colormaps                                                             */
/* ===================================================================== */

describe("colormapTurbo", () => {
  it("hits the exact dark-purple and dark-red endpoints", () => {
    expect(colormapTurbo(0)).toEqual([48, 18, 59]);
    expect(colormapTurbo(1)).toEqual([122, 4, 3]);
  });

  it("hits every authored stop exactly", () => {
    expect(colormapTurbo(0.25)).toEqual([40, 188, 235]);
    expect(colormapTurbo(0.5)).toEqual([164, 252, 60]);
    expect(colormapTurbo(0.75)).toEqual([251, 126, 33]);
  });

  it("clamps negative inputs to the t=0 stop", () => {
    for (const t of [-0.001, -0.5, -100]) expect(colormapTurbo(t)).toEqual(colormapTurbo(0));
  });

  it("clamps inputs above 1 to the t=1 stop", () => {
    for (const t of [1.001, 1.5, 100]) expect(colormapTurbo(t)).toEqual(colormapTurbo(1));
  });

  it("maps NaN and infinities safely to the t=0 stop", () => {
    for (const t of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      expect(colormapTurbo(t)).toEqual(colormapTurbo(0));
    }
  });

  it("interpolates linearly between stops", () => {
    expect(colormapTurbo(0.125)).toEqual([44, 103, 147]);
    expect(colormapTurbo(0.625)).toEqual([208, 189, 47]);
  });

  it("always returns integer RGB channels in [0..255]", () => {
    for (let i = 0; i <= 40; i += 1) expectValidRgb(colormapTurbo(i / 40));
    for (const t of [Number.NaN, -5, 7]) expectValidRgb(colormapTurbo(t));
  });
});

describe("colormapViridis", () => {
  it("hits the exact dark-purple and yellow endpoints", () => {
    expect(colormapViridis(0)).toEqual([68, 1, 84]);
    expect(colormapViridis(1)).toEqual([253, 231, 37]);
  });

  it("hits the authored stops and segment midpoints", () => {
    expect(colormapViridis(0.25)).toEqual([59, 82, 139]);
    expect(colormapViridis(0.5)).toEqual([33, 145, 140]);
    expect(colormapViridis(0.75)).toEqual([94, 201, 98]);
    expect(colormapViridis(0.625)).toEqual([64, 173, 119]);
  });

  it("clamps out-of-range inputs to the endpoint stops", () => {
    expect(colormapViridis(-3)).toEqual(colormapViridis(0));
    expect(colormapViridis(4)).toEqual(colormapViridis(1));
  });

  it("maps NaN and infinities safely to the t=0 stop", () => {
    for (const t of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      expect(colormapViridis(t)).toEqual(colormapViridis(0));
    }
  });

  it("always returns integer RGB channels in [0..255]", () => {
    for (let i = 0; i <= 40; i += 1) expectValidRgb(colormapViridis(i / 40));
  });

  it("is a distinct ramp from Turbo at endpoints and midpoint", () => {
    for (const t of [0, 0.25, 0.5, 0.75, 1]) {
      expect(colormapViridis(t)).not.toEqual(colormapTurbo(t));
    }
  });
});

/* ===================================================================== */
/* Tregenza sky dome                                                     */
/* ===================================================================== */

describe("tregenzaSkyDome", () => {
  it("emits exactly 145 patches", () => {
    expect(tregenzaSkyDome().patches.length).toBe(145);
    expect(tregenzaSkyDome({ latitude: 0 }).patches.length).toBe(145);
  });

  it("distributes patches over the 8 authored altitude bands", () => {
    const counts = new Map<number, number>();
    for (const patch of tregenzaSkyDome().patches) {
      counts.set(patch.altitudeDeg, (counts.get(patch.altitudeDeg) ?? 0) + 1);
    }
    expect([...counts.entries()].sort((a, b) => a[0] - b[0])).toEqual([
      [6, 30],
      [18, 30],
      [30, 24],
      [42, 24],
      [54, 18],
      [66, 12],
      [78, 6],
      [90, 1],
    ]);
  });

  it("places the zenith patch straight up with sequential indices", () => {
    const dome = tregenzaSkyDome();
    dome.patches.forEach((patch, i) => expect(patch.index).toBe(i));
    const zenith = dome.patches[144];
    expect(zenith?.altitudeDeg).toBe(90);
    expect(zenith?.direction).toEqual({ x: 0, y: 0, z: 1 });
  });

  it("keeps every direction a unit vector with azimuth in [0, 360)", () => {
    for (const patch of tregenzaSkyDome().patches) {
      const len = Math.hypot(patch.direction.x, patch.direction.y, patch.direction.z);
      expect(len).toBeCloseTo(1, 6);
      expect(patch.azimuthDeg).toBeGreaterThanOrEqual(0);
      expect(patch.azimuthDeg).toBeLessThan(360);
      expect(patch.direction.z).toBeGreaterThanOrEqual(0);
    }
  });

  it("sums patch radiation to the annual GHI (with alias)", () => {
    const dome = tregenzaSkyDome();
    const sum = dome.patches.reduce((s, p) => s + p.annualKwhM2, 0);
    expect(sum).toBeCloseTo(dome.annualGhiKwhM2, 6);
    expect(dome.annualGhi).toBe(dome.annualGhiKwhM2);
    expect(dome.annualGhiKwhM2).toBeGreaterThan(0);
    expect(dome.directFraction).toBeGreaterThanOrEqual(0);
    expect(dome.directFraction).toBeLessThanOrEqual(1);
  });

  it("keeps every patch radiation finite and non-negative", () => {
    for (const patch of tregenzaSkyDome({ latitude: -20, cloudCover: 0.8 }).patches) {
      expect(Number.isFinite(patch.annualKwhM2)).toBe(true);
      expect(patch.annualKwhM2).toBeGreaterThanOrEqual(0);
    }
  });

  it("integrates more annual GHI at the equator than at latitude 60", () => {
    const equator = tregenzaSkyDome({ latitude: 0 });
    const highLat = tregenzaSkyDome({ latitude: 60 });
    expect(equator.annualGhiKwhM2).toBeGreaterThan(highLat.annualGhiKwhM2);
  });

  it("attenuates GHI and direct fraction under full cloud cover", () => {
    const clear = tregenzaSkyDome({ latitude: 39.9, cloudCover: 0 });
    const overcast = tregenzaSkyDome({ latitude: 39.9, cloudCover: 1 });
    expect(overcast.annualGhiKwhM2).toBeLessThan(clear.annualGhiKwhM2);
    expect(overcast.directFraction).toBeLessThan(clear.directFraction);
  });

  it("sanitizes latitude into [-66.5, 66.5] with a 39.9 fallback", () => {
    expect(tregenzaSkyDome({ latitude: 999 }).latitudeDeg).toBe(66.5);
    expect(tregenzaSkyDome({ latitude: -999 }).latitudeDeg).toBe(-66.5);
    expect(tregenzaSkyDome({ latitude: Number.NaN }).latitudeDeg).toBe(39.9);
  });

  it("clamps albedo to [0, 0.9] and cloud cover to [0, 1]", () => {
    expect(tregenzaSkyDome({ albedo: -1 }).albedo).toBe(0);
    expect(tregenzaSkyDome({ albedo: 5 }).albedo).toBe(0.9);
    expect(tregenzaSkyDome({ cloudCover: -1 }).cloudCover).toBe(0);
    expect(tregenzaSkyDome({ cloudCover: 2 }).cloudCover).toBe(1);
    expect(tregenzaSkyDome({ cloudCover: Number.NaN }).cloudCover).toBe(0.25);
  });
});

/* ===================================================================== */
/* Annual solar radiation grid                                          */
/* ===================================================================== */

describe("computeSolarRadiationGrid", () => {
  const obstacle = makeBox(24, 24, 24, { x: 40, y: 30, z: 12 });

  it("fills every cell with the unshaded GHI when no obstacles are present", () => {
    const report = computeSolarRadiationGrid({ width: 80, depth: 60, cols: 12, rows: 10 });
    const ghi = tregenzaSkyDome({ latitude: 39.9, albedo: 0.2, cloudCover: 0.25 }).annualGhiKwhM2;
    expect(report.cellKwhM2.length).toBe(120);
    for (const v of report.cellKwhM2) expect(v).toBeCloseTo(ghi, 6);
  });

  it("reports zero shaded ratio and mean == max without obstacles", () => {
    const report = computeSolarRadiationGrid({ cols: 6, rows: 5 });
    expect(report.shadedRatio).toBe(0);
    expect(report.meanKwhM2).toBeCloseTo(report.maxKwhM2, 9);
    expect(report.cols).toBe(6);
    expect(report.rows).toBe(5);
  });

  it("lowers mean radiation when an obstacle shades the grid", () => {
    const clear = computeSolarRadiationGrid({ width: 80, depth: 60, cols: 12, rows: 10 });
    const shaded = computeSolarRadiationGrid({
      width: 80,
      depth: 60,
      cols: 12,
      rows: 10,
      obstacles: [obstacle],
    });
    expect(shaded.meanKwhM2).toBeLessThan(clear.meanKwhM2 * 0.95);
    const centre = shaded.cellKwhM2[cellIndex(6, 5, 12)] as number;
    expect(centre).toBeLessThan(clear.cellKwhM2[cellIndex(6, 5, 12)] as number);
  });

  it("increases shadedRatio above zero under obstacle shade", () => {
    const shaded = computeSolarRadiationGrid({ cols: 12, rows: 10, obstacles: [obstacle] });
    expect(shaded.shadedRatio).toBeGreaterThan(0);
    expect(shaded.shadedRatio).toBeLessThanOrEqual(1);
  });

  it("emits a Turbo heatmap aligned with positions", () => {
    const report = computeSolarRadiationGrid({ cols: 8, rows: 6, obstacles: [obstacle] });
    expect(report.heatmapMesh.vertexColors?.length).toBe(report.heatmapMesh.positions.length);
    expectHeatmap(report.heatmapMesh, "turbo");
    expect(report.heatmapMesh.heatmapMeta?.title).toContain("Solar");
  });

  it("colors its darkest cell differently from its sunlit max cell", () => {
    const report = computeSolarRadiationGrid({ cols: 12, rows: 10, obstacles: [obstacle] });
    const minCell = report.cellKwhM2.indexOf(Math.min(...report.cellKwhM2));
    const maxCell = report.cellKwhM2.indexOf(Math.max(...report.cellKwhM2));
    expect(minCell).not.toBe(maxCell);
    const colors = report.heatmapMesh.vertexColors ?? [];
    expect(colors[minCell * 6]).not.toEqual(colors[maxCell * 6]);
  });

  it("keeps every cell value finite and non-negative across latitudes", () => {
    for (const latitude of [-30, 0, 39.9, 65]) {
      const report = computeSolarRadiationGrid({ cols: 5, rows: 4, latitude, obstacles: [obstacle] });
      for (const v of report.cellKwhM2) {
        expect(Number.isFinite(v)).toBe(true);
        expect(v).toBeGreaterThanOrEqual(0);
      }
    }
  });

  it("ignores empty obstacle meshes", () => {
    const empty = makeBox(0, 0, 0, { x: 0, y: 0, z: 0 });
    const report = computeSolarRadiationGrid({ cols: 4, rows: 3, obstacles: [empty] });
    expect(report.shadedRatio).toBe(0);
  });
});

/* ===================================================================== */
/* Urban wind canyon                                                    */
/* ===================================================================== */

describe("computeWindCanyon", () => {
  const block = makeBox(12, 12, 20, { x: 40, y: 30, z: 10 });

  it("runs at freestream speed everywhere without obstacles", () => {
    const report = computeWindCanyon({ width: 80, depth: 60, cols: 16, rows: 12, windSpeed: 6, windDirDeg: 90 });
    expect(report.windSpeedsMs.length).toBe(192);
    for (const v of report.windSpeedsMs) expect(v).toBe(6);
    expect(report.meanSpeedMs).toBe(6);
    expect(report.venturiPeakMs).toBe(6);
  });

  it("drops to exactly 0 inside the obstacle footprint", () => {
    const report = computeWindCanyon({
      width: 80,
      depth: 60,
      cols: 16,
      rows: 12,
      windSpeed: 6,
      windDirDeg: 90,
      obstacles: [block],
    });
    // Cell (8, 6) centres at (42.5, 32.5), inside the 34..46 x 24..36 block.
    expect(report.windSpeedsMs[cellIndex(8, 6, 16)]).toBe(0);
  });

  it("shelters the downwind wake while leaving the upwind cell at freestream", () => {
    const report = computeWindCanyon({
      width: 80,
      depth: 60,
      cols: 16,
      rows: 12,
      windSpeed: 6,
      windDirDeg: 90,
      obstacles: [block],
    });
    const upwind = report.windSpeedsMs[cellIndex(2, 6, 16)] as number;
    const wake = report.windSpeedsMs[cellIndex(11, 6, 16)] as number;
    expect(upwind).toBe(6);
    expect(wake).toBeLessThan(upwind * 0.7);
    expect(wake).toBeGreaterThan(0);
  });

  it("accelerates through the gap between twin towers (Venturi)", () => {
    const towerA = makeBox(10, 10, 20, { x: 40, y: 21, z: 10 });
    const towerB = makeBox(10, 10, 20, { x: 40, y: 39, z: 10 });
    const report = computeWindCanyon({
      width: 80,
      depth: 60,
      cols: 16,
      rows: 12,
      windSpeed: 5,
      windDirDeg: 90,
      obstacles: [towerA, towerB],
    });
    expect(report.venturiPeakMs).toBeGreaterThan(5);
    // The between-towers cell (42.5, 32.5) rides the boost directly.
    expect(report.windSpeedsMs[cellIndex(8, 6, 16)] as number).toBeGreaterThan(5);
  });

  it("emits a Viridis heatmap aligned with positions", () => {
    const report = computeWindCanyon({ cols: 8, rows: 6, obstacles: [block] });
    expect(report.heatmapMesh.vertexColors?.length).toBe(report.heatmapMesh.positions.length);
    expectHeatmap(report.heatmapMesh, "viridis");
    expect(report.heatmapMesh.heatmapMeta?.title).toContain("Wind");
  });

  it("keeps comfortRatio in [0, 1] and the mean finite", () => {
    const report = computeWindCanyon({ cols: 10, rows: 8, windSpeed: 9, obstacles: [block] });
    expect(report.comfortRatio).toBeGreaterThanOrEqual(0);
    expect(report.comfortRatio).toBeLessThanOrEqual(1);
    expect(Number.isFinite(report.meanSpeedMs)).toBe(true);
    for (const v of report.windSpeedsMs) expect(v).toBeGreaterThanOrEqual(0);
  });

  it("collapses to all-zero speeds at zero freestream", () => {
    const report = computeWindCanyon({ cols: 6, rows: 5, windSpeed: 0, obstacles: [block] });
    for (const v of report.windSpeedsMs) expect(v).toBe(0);
    expect(report.meanSpeedMs).toBe(0);
    expect(report.venturiPeakMs).toBe(0);
  });

  it("scales the whole field with the freestream speed", () => {
    const calm = computeWindCanyon({ cols: 6, rows: 5, windSpeed: 2, windDirDeg: 90 });
    const fresh = computeWindCanyon({ cols: 6, rows: 5, windSpeed: 8, windDirDeg: 90 });
    for (let i = 0; i < calm.windSpeedsMs.length; i += 1) {
      expect(fresh.windSpeedsMs[i] as number).toBeCloseTo((calm.windSpeedsMs[i] as number) * 4, 9);
    }
  });
});

/* ===================================================================== */
/* UTCI thermal comfort                                                  */
/* ===================================================================== */

describe("computeUtciComfort", () => {
  it("raises UTCI with higher air temperature at fixed wind/radiation", () => {
    const cool = computeUtciComfort({ airTempC: 18, relHumidity: 50, windSpeeds: [2, 2], radiationKwh: [400, 400] });
    const warm = computeUtciComfort({ airTempC: 34, relHumidity: 50, windSpeeds: [2, 2], radiationKwh: [400, 400] });
    expect(warm.meanUtci).toBeGreaterThan(cool.meanUtci);
    expect(warm.utciValues[0] as number).toBeGreaterThan(cool.utciValues[0] as number);
  });

  it("raises UTCI with stronger solar radiation at fixed wind", () => {
    const report = computeUtciComfort({
      airTempC: 28,
      windSpeeds: [1.5, 1.5, 1.5],
      radiationKwh: [0, 600, 1400],
    });
    expect(report.utciValues[1] as number).toBeGreaterThan(report.utciValues[0] as number);
    expect(report.utciValues[2] as number).toBeGreaterThan(report.utciValues[1] as number);
  });

  it("cools warm air as wind speed rises", () => {
    const report = computeUtciComfort({ airTempC: 32, windSpeeds: [0.5, 3, 10], radiationKwh: [300, 300, 300] });
    expect(report.utciValues[1] as number).toBeLessThan(report.utciValues[0] as number);
    expect(report.utciValues[2] as number).toBeLessThan(report.utciValues[1] as number);
  });

  it("keeps comfortableRatio in [0, 1] and returns 0 for empty input", () => {
    const empty = computeUtciComfort();
    expect(empty.utciValues).toEqual([]);
    expect(empty.meanUtci).toBe(0);
    expect(empty.comfortableRatio).toBe(0);
    const mixed = computeUtciComfort({ airTempC: 22, windSpeeds: [1, 2, 3, 4], radiationKwh: [0, 200, 800, 1500] });
    expect(mixed.comfortableRatio).toBeGreaterThanOrEqual(0);
    expect(mixed.comfortableRatio).toBeLessThanOrEqual(1);
  });

  it("aliases utciC / meanUtciC to the primary values", () => {
    const report = computeUtciComfort({ airTempC: 25, windSpeeds: [1, 4], radiationKwh: [100, 900] });
    expect(report.utciC).toEqual(report.utciValues);
    expect(report.meanUtciC).toBe(report.meanUtci);
    const mean = report.utciValues.reduce((s, v) => s + v, 0) / report.utciValues.length;
    expect(report.meanUtci).toBeCloseTo(mean, 12);
  });

  it("clamps negative and NaN wind speeds to the 0.5 m/s floor", () => {
    const baseline = computeUtciComfort({ airTempC: 30, windSpeeds: [0.5], radiationKwh: [500] });
    const negative = computeUtciComfort({ airTempC: 30, windSpeeds: [-4], radiationKwh: [500] });
    const nan = computeUtciComfort({ airTempC: 30, windSpeeds: [Number.NaN], radiationKwh: [500] });
    expect(negative.utciValues).toEqual(baseline.utciValues);
    expect(nan.utciValues).toEqual(baseline.utciValues);
  });

  it("treats missing radiation entries as zero radiation", () => {
    const short = computeUtciComfort({ airTempC: 28, windSpeeds: [2, 2], radiationKwh: [500] });
    const explicit = computeUtciComfort({ airTempC: 28, windSpeeds: [2, 2], radiationKwh: [500, 0] });
    expect(short.utciValues).toEqual(explicit.utciValues);
    expect(short.utciValues[0] as number).toBeGreaterThan(short.utciValues[1] as number);
  });
});

/* ===================================================================== */
/* Solar-optimized courtyard                                             */
/* ===================================================================== */

describe("generateSolarCourtyard (direct engine)", () => {
  it("builds a finite stepped block mesh on the default site", () => {
    const result = generateSolarCourtyard();
    expectFiniteMesh(result.mesh, 100);
    expect(result.mesh.positions.length).toBeGreaterThan(0);
  });

  it("achieves a FAR reasonably near the 2.6 target", () => {
    const result = generateSolarCourtyard({ targetFar: 2.6 });
    expect(result.achievedFar).toBeGreaterThan(2.6 * 0.55);
    expect(result.achievedFar).toBeLessThan(2.6 * 1.15);
  });

  it("reports positive bounded courtyard sun hours", () => {
    const result = generateSolarCourtyard();
    expect(result.courtyardSunHours).toBeGreaterThan(0);
    expect(result.courtyardSunHours).toBeLessThanOrEqual(4380 * 0.68);
  });

  it("reports a positive PV yield with its annual alias", () => {
    const result = generateSolarCourtyard();
    expect(result.pvYieldMwh).toBeGreaterThan(0);
    expect(result.annualPvYieldMwh).toBe(result.pvYieldMwh);
    expect(Number.isFinite(result.meanSolarKwhM2)).toBe(true);
    expect(result.meanSolarKwhM2).toBeGreaterThan(0);
  });

  it("emits a Turbo heatmap mesh aligned with positions", () => {
    const result = generateSolarCourtyard();
    expect(result.heatmapMesh.vertexColors?.length).toBe(result.heatmapMesh.positions.length);
    expectHeatmap(result.heatmapMesh, "turbo");
  });

  it("builds the taller wing to the north and steps the south wing down", () => {
    const result = generateSolarCourtyard({ siteW: 100, siteD: 80, latitude: 39.9 });
    const maxZWhere = (pred: (y: number) => boolean): number =>
      Math.max(...result.mesh.positions.filter((p) => pred(p[1])).map((p) => p[2]));
    const northMax = maxZWhere((y) => y >= 66);
    const southMax = maxZWhere((y) => y <= 14);
    expect(northMax).toBeGreaterThan(southMax);
    expect(southMax).toBeGreaterThan(0);
  });

  it("terraces the wings over multiple distinct heights", () => {
    const result = generateSolarCourtyard();
    const levels = new Set(
      result.mesh.positions.filter((p) => p[1] >= 66).map((p) => Math.round(p[2] * 100) / 100),
    );
    expect(levels.size).toBeGreaterThanOrEqual(4);
  });

  it("grows PV yield with a larger site", () => {
    const small = generateSolarCourtyard({ siteW: 60, siteD: 50 });
    const large = generateSolarCourtyard({ siteW: 140, siteD: 120 });
    expect(large.pvYieldMwh).toBeGreaterThan(small.pvYieldMwh);
  });
});

/* ===================================================================== */
/* Wind streamline ribbons (direct engine)                                */
/* ===================================================================== */

describe("generateWindStreamlines (direct engine)", () => {
  const block = makeBox(16, 16, 12, { x: 40, y: 30, z: 6 });

  function maxLateralDeviation(curves: { points: { x: number; y: number }[] }[]): number {
    let max = 0;
    for (const curve of curves) {
      const y0 = curve.points[0]?.y ?? 0;
      for (const p of curve.points) max = Math.max(max, Math.abs(p.y - y0));
    }
    return max;
  }

  it("emits exactly ribbonCount curves", () => {
    const result = generateWindStreamlines({ width: 80, depth: 60, windDirDeg: 90, ribbonCount: 5 });
    expect(result.curves.length).toBe(5);
  });

  it("gives every curve at least two finite points at pedestrian height", () => {
    const result = generateWindStreamlines({ width: 80, depth: 60, windDirDeg: 90, ribbonCount: 7, obstacles: [block] });
    expect(result.curves.length).toBeGreaterThanOrEqual(3);
    for (const curve of result.curves) {
      expect(curve.points.length).toBeGreaterThanOrEqual(2);
      for (const p of curve.points) {
        expect(Number.isFinite(p.x) && Number.isFinite(p.y)).toBe(true);
        expect(p.z).toBeCloseTo(2.5, 9);
      }
    }
  });

  it("deflects streamlines around an obstacle that straight flow misses", () => {
    const clear = generateWindStreamlines({ width: 80, depth: 60, windDirDeg: 90, ribbonCount: 5 });
    const blocked = generateWindStreamlines({
      width: 80,
      depth: 60,
      windDirDeg: 90,
      ribbonCount: 5,
      obstacles: [block],
    });
    expect(maxLateralDeviation(blocked.curves)).toBeGreaterThan(maxLateralDeviation(clear.curves) + 1);
  });

  it("emits a Viridis ribbon mesh aligned with positions", () => {
    const result = generateWindStreamlines({ width: 80, depth: 60, ribbonCount: 6, obstacles: [block] });
    expect(result.mesh.vertexColors?.length).toBe(result.mesh.positions.length);
    expect(result.mesh.vertexColors?.length).toBeGreaterThan(0);
    expectHeatmap(result.mesh, "viridis");
    expectFiniteMesh(result.mesh, 10);
  });

  it("clamps ribbonCount into [3, 24]", () => {
    const low = generateWindStreamlines({ width: 80, depth: 60, windDirDeg: 90, ribbonCount: 1 });
    expect(low.curves.length).toBe(3);
    const high = generateWindStreamlines({ width: 80, depth: 60, windDirDeg: 90, ribbonCount: 99 });
    expect(high.curves.length).toBeLessThanOrEqual(24);
    expect(high.curves.length).toBeGreaterThanOrEqual(20);
  });

  it("keeps ribbon points out of the obstacle core", () => {
    const result = generateWindStreamlines({ width: 80, depth: 60, windDirDeg: 90, ribbonCount: 9, obstacles: [block] });
    for (const curve of result.curves) {
      for (const p of curve.points) {
        const inside = p.x > 32 && p.x < 48 && p.y > 22 && p.y < 38;
        expect(inside).toBe(false);
      }
    }
  });
});

/* ===================================================================== */
/* Manifest + PluginRegistry                                             */
/* ===================================================================== */

describe("URBAN_MICROCLIMATE_MANIFEST & plugin identity", () => {
  it("carries the stable id, name, version and official kind", () => {
    expect(URBAN_MICROCLIMATE_PLUGIN_ID).toBe("urban-microclimate");
    expect(URBAN_MICROCLIMATE_MANIFEST.id).toBe("urban-microclimate");
    expect(URBAN_MICROCLIMATE_MANIFEST.name).toContain("Microclimate");
    expect(URBAN_MICROCLIMATE_MANIFEST.version).toBe("1.0.0");
    expect(URBAN_MICROCLIMATE_MANIFEST.kind).toBe("official");
    expect(URBAN_MICROCLIMATE_MANIFEST.description).toContain("Tregenza");
  });

  it("declares the three commands and all six node kinds (showcase command removed)", () => {
    expect(URBAN_MICROCLIMATE_MANIFEST.commands).toEqual([
      "SolarRadiation",
      "WindCanyon",
      "SolarCourtyard",
    ]);
    expect(URBAN_MICROCLIMATE_MANIFEST.commands).not.toContain("ShowcaseSolarCourtyard");
    expect(MICRO_KINDS).toEqual([
      "math.tregenza_sky_dome",
      "math.solar_radiation_grid",
      "math.wind_canyon",
      "math.utci_comfort",
      "solid.solar_courtyard",
      "solid.wind_streamlines",
    ]);
    expect(URBAN_MICROCLIMATE_MANIFEST.nodes).toEqual(MICRO_KINDS);
    expect(URBAN_MICROCLIMATE_MANIFEST.nodeKinds).toEqual(MICRO_KINDS);
  });

  it("cites Ladybug / UTCI sources and is enabled by default", () => {
    expect(URBAN_MICROCLIMATE_MANIFEST.enabledByDefault).toBe(true);
    expect(URBAN_MICROCLIMATE_MANIFEST.citations?.length).toBeGreaterThanOrEqual(2);
    expect(
      URBAN_MICROCLIMATE_MANIFEST.citations?.some((c) => (c.url ?? "").includes("ladybug.tools")),
    ).toBe(true);
    expect(
      URBAN_MICROCLIMATE_MANIFEST.citations?.some((c) => (c.label ?? "").includes("UTCI")),
    ).toBe(true);
    expect(URBAN_MICROCLIMATE_MANIFEST.homepage).toContain("ladybug.tools");
  });

  it("aliases the manifest and plugin objects to the same manifest", () => {
    expect(urbanMicroclimateManifest).toBe(URBAN_MICROCLIMATE_MANIFEST);
    expect(urbanMicroclimatePlugin.manifest).toBe(URBAN_MICROCLIMATE_MANIFEST);
  });

  it("registers alongside mit-una and ucl-space-syntax (3 official plugins)", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.register(mitUnaPlugin);
    registry.register(uclSpaceSyntaxPlugin);
    registry.register(urbanMicroclimatePlugin);
    expect(registry.list().length).toBe(3);
    expect(registry.enabledIds()).toEqual(
      expect.arrayContaining(["mit-una", "ucl-space-syntax", "urban-microclimate"]),
    );
    expect(registry.has("urban-microclimate")).toBe(true);
    expect(registry.isEnabled("urban-microclimate")).toBe(true);
  });

  it("hot-disables and re-enables the microclimate plug-in", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.register(urbanMicroclimatePlugin);
    expect(registry.toggle("urban-microclimate")).toBe(false);
    expect(registry.isEnabled("urban-microclimate")).toBe(false);
    expect(registry.enabledIds()).not.toContain("urban-microclimate");
    expect(registry.toggle("urban-microclimate")).toBe(true);
    expect(registry.isEnabled("urban-microclimate")).toBe(true);
  });
});

/* ===================================================================== */
/* 236-node catalog parity + v9Eval evaluation                          */
/* ===================================================================== */

describe("Q-26B 236-node catalog <-> v9Eval parity", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("keeps the built-in catalog at no fewer than 236 nodes (240 after Q-27B2)", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(236);
  });

  it("contains each microclimate node exactly once with a full spec", () => {
    for (const kind of MICRO_KINDS) {
      expect(byKind.get(kind), kind).toBeDefined();
      expect(catalog.filter((s) => s.kind === kind).length).toBe(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure).toBe(true);
      expect((spec?.description.length ?? 0)).toBeGreaterThan(40);
      expect(spec?.description).toContain("Urban Microclimate");
      expect((spec?.inputs.length ?? 0)).toBeGreaterThan(0);
      expect((spec?.outputs.length ?? 0)).toBeGreaterThan(0);
    }
  });

  it("registers all six kinds in V9_NODE_KINDS and rejects unknown kinds", () => {
    for (const kind of MICRO_KINDS) expect(V9_NODE_KINDS.has(kind)).toBe(true);
    expect(evaluateV9Node("math.does_not_exist", {})).toBeNull();
  });

  it("keeps catalog pin defaults complete (non-null) for the six nodes", () => {
    for (const kind of MICRO_KINDS) {
      const spec = byKind.get(kind);
      for (const pin of [...(spec?.inputs ?? []), ...(spec?.outputs ?? [])]) {
        expect(pin.default_value, `${kind}.${pin.id}`).not.toBeNull();
      }
    }
  });

  it("every manifest-contributed node of all 3 official plugins exists in the catalog", () => {
    for (const kind of mitUnaManifest.nodes ?? []) expect(byKind.has(kind), kind).toBe(true);
    for (const kind of uclSpaceSyntaxManifest.nodes ?? []) expect(byKind.has(kind), kind).toBe(true);
    for (const kind of URBAN_MICROCLIMATE_MANIFEST.nodes ?? []) expect(byKind.has(kind), kind).toBe(true);
  });

  it("evaluates math.tregenza_sky_dome with 145 patch values", () => {
    const out = evaluateV9Node("math.tregenza_sky_dome", {});
    expect(out).not.toBeNull();
    expect(out?.patch_radiation.kind).toBe("FloatList");
    if (out?.patch_radiation.kind === "FloatList") {
      expect(out.patch_radiation.value.length).toBe(145);
      for (const v of out.patch_radiation.value) expect(v).toBeGreaterThanOrEqual(0);
    }
    if (out?.annual_ghi.kind === "Float") expect(out.annual_ghi.value).toBeGreaterThan(0);
    if (out?.direct_fraction.kind === "Float") {
      expect(out.direct_fraction.value).toBeGreaterThanOrEqual(0);
      expect(out.direct_fraction.value).toBeLessThanOrEqual(1);
    }
  });

  it("evaluates math.solar_radiation_grid with a Turbo heatmap", () => {
    const out = evaluateV9Node("math.solar_radiation_grid", {});
    expect(out?.radiation_kwh.kind).toBe("FloatList");
    if (out?.radiation_kwh.kind === "FloatList") expect(out.radiation_kwh.value.length).toBe(120);
    expect(out?.heatmap.kind).toBe("Geometry");
    if (out?.heatmap.kind === "Geometry") expectHeatmap(out.heatmap.value, "turbo");
    if (out?.shaded_ratio.kind === "Float") expect(out.shaded_ratio.value).toBe(0);
  });

  it("evaluates math.wind_canyon with a Viridis heatmap", () => {
    const out = evaluateV9Node("math.wind_canyon", {});
    expect(out?.wind_speeds.kind).toBe("FloatList");
    if (out?.wind_speeds.kind === "FloatList") expect(out.wind_speeds.value.length).toBe(120);
    expect(out?.heatmap.kind).toBe("Geometry");
    if (out?.heatmap.kind === "Geometry") expectHeatmap(out.heatmap.value, "viridis");
    if (out?.venturi_peak.kind === "Float") expect(out.venturi_peak.value).toBeGreaterThan(0);
    if (out?.comfort_ratio.kind === "Float") {
      expect(out.comfort_ratio.value).toBeGreaterThanOrEqual(0);
      expect(out.comfort_ratio.value).toBeLessThanOrEqual(1);
    }
  });

  it("evaluates math.utci_comfort from wind/radiation lists", () => {
    const inputs: Record<string, PinValue> = {
      air_temp_c: fv(28),
      wind_speeds: { kind: "FloatList", value: [1, 3, 6] },
      radiation_kwh: { kind: "FloatList", value: [0, 500, 1200] },
    };
    const out = evaluateV9Node("math.utci_comfort", inputs);
    expect(out?.utci_values.kind).toBe("FloatList");
    if (out?.utci_values.kind === "FloatList") {
      expect(out.utci_values.value.length).toBe(3);
      expect(out.utci_values.value[2] as number).toBeGreaterThan(out.utci_values.value[1] as number);
    }
    if (out?.comfortable_ratio.kind === "Float") {
      expect(out.comfortable_ratio.value).toBeGreaterThanOrEqual(0);
      expect(out.comfortable_ratio.value).toBeLessThanOrEqual(1);
    }
  });

  it("evaluates solid.solar_courtyard with geometry + Turbo heatmap", () => {
    const out = evaluateV9Node("solid.solar_courtyard", {});
    expect(out?.geometry.kind).toBe("Geometry");
    expect(out?.heatmap.kind).toBe("Geometry");
    if (out?.geometry.kind === "Geometry") expectFiniteMesh(out.geometry.value, 100);
    if (out?.heatmap.kind === "Geometry") expectHeatmap(out.heatmap.value, "turbo");
    if (out?.achieved_far.kind === "Float") expect(out.achieved_far.value).toBeGreaterThan(0);
    if (out?.courtyard_sun_hours.kind === "Float") expect(out.courtyard_sun_hours.value).toBeGreaterThan(0);
    if (out?.pv_yield_mwh.kind === "Float") expect(out.pv_yield_mwh.value).toBeGreaterThan(0);
  });

  it("evaluates solid.wind_streamlines with Viridis ribbons + curves", () => {
    const out = evaluateV9Node("solid.wind_streamlines", { ribbon_count: iv(5) });
    expect(out?.geometry.kind).toBe("Geometry");
    if (out?.geometry.kind === "Geometry") expectHeatmap(out.geometry.value, "viridis");
    const curves = out?.curves;
    expect(curves?.kind).toBe("CurveList");
    if (curves?.kind === "CurveList") {
      expect(curves.value.length).toBeGreaterThanOrEqual(3);
      for (const curve of curves.value) expect(curve.points.length).toBeGreaterThanOrEqual(2);
    }
  });

  it("evaluates all six nodes cleanly from their catalog default inputs", () => {
    // localEval delegates node execution to evaluateV9Node; feeding each
    // spec's own defaults must never throw or return null.
    for (const kind of MICRO_KINDS) {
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

describe("microclimate nodes through evaluateGraphLocal", () => {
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

  it("math.solar_radiation_grid emits its Turbo heatmap as a viewport mesh", () => {
    const graph = graphWithViewport("solar", "math.solar_radiation_grid", { cols: iv(6), rows: iv(5) }, "heatmap");
    const res = evaluateGraphLocal(graph);
    expect(res.meshes.length).toBeGreaterThanOrEqual(1);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("turbo");
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
  });

  it("math.wind_canyon emits its Viridis heatmap as a viewport mesh", () => {
    const graph = graphWithViewport("wind", "math.wind_canyon", { cols: iv(6), rows: iv(5) }, "heatmap");
    const res = evaluateGraphLocal(graph);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("viridis");
  });

  it("solid.solar_courtyard emits geometry and its Turbo heatmap", () => {
    const graph = graphWithViewport("courtyard", "solid.solar_courtyard", defaultsFor("solid.solar_courtyard"), "heatmap");
    const res = evaluateGraphLocal(graph);
    expect(res.meshes.length).toBeGreaterThanOrEqual(1);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("turbo");
  });

  it("solid.wind_streamlines emits Viridis ribbons as a viewport mesh", () => {
    // Curves need an output.curve_preview node; that path is covered by the
    // solar-courtyard showcase below (ribbon curves length >= 3 there).
    const graph = graphWithViewport(
      "streamlines",
      "solid.wind_streamlines",
      { ribbon_count: iv(5) },
      "geometry",
    );
    const res = evaluateGraphLocal(graph);
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    expect(heats[0]?.heatmapMeta?.palette).toBe("viridis");
    expect(heats[0]?.vertexColors?.length).toBe(heats[0]?.positions.length);
  });
});

/* ===================================================================== */
/* cloneMesh heatmap preservation                                        */
/* ===================================================================== */

describe("cloneMesh heatmap preservation", () => {
  it("preserves vertexColors and heatmapMeta from a solar heatmap", () => {
    const source = computeSolarRadiationGrid({ cols: 6, rows: 5 }).heatmapMesh;
    const cloned = cloneMesh(source);
    expect(cloned.vertexColors).toEqual(source.vertexColors);
    expect(cloned.vertexColors?.length).toBe(cloned.positions.length);
    expect(cloned.heatmapMeta).toEqual(source.heatmapMeta);
    expect(cloned.heatmapMeta?.palette).toBe("turbo");
  });

  it("deep-copies colors and metadata so edits do not leak back", () => {
    const source = computeWindCanyon({ cols: 6, rows: 5 }).heatmapMesh;
    const cloned = cloneMesh(source);
    expect(cloned.vertexColors).not.toBe(source.vertexColors);
    expect(cloned.heatmapMeta).not.toBe(source.heatmapMeta);
    if (cloned.vertexColors?.[0]) cloned.vertexColors[0][0] = (cloned.vertexColors[0][0] + 1) % 256;
    if (cloned.heatmapMeta) cloned.heatmapMeta.title = "mutated";
    expect(source.vertexColors?.[0]?.[0]).not.toBe(cloned.vertexColors?.[0]?.[0]);
    expect(source.heatmapMeta?.title).not.toBe("mutated");
  });

  it("leaves plain (non-heatmap) meshes without colour fields", () => {
    const plain = generateSolarCourtyard().mesh;
    const cloned = cloneMesh(plain);
    expect(cloned.vertexColors).toBeUndefined();
    expect(cloned.heatmapMeta).toBeUndefined();
    expect(cloned.positions).toEqual(plain.positions);
    expect(cloned.positions).not.toBe(plain.positions);
  });
});

/* ===================================================================== */
/* Showcase regression: CommercialFloorplan + SolarCourtyard             */
/* ===================================================================== */

describe("ShowcaseCommercialFloorplan heatmap preservation (regression)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  function expectWiresValid(graph: BlueprintGraph): void {
    const nodeById = new Map(graph.nodes.map((n) => [n.id, n]));
    for (const wire of graph.wires) {
      const from = nodeById.get(wire.from_node);
      const to = nodeById.get(wire.to_node);
      expect(from, `wire ${wire.id} from`).toBeDefined();
      expect(to, `wire ${wire.id} to`).toBeDefined();
      const fromSpec = byKind.get(from?.kind ?? "");
      const toSpec = byKind.get(to?.kind ?? "");
      expect(fromSpec, from?.kind).toBeDefined();
      expect(toSpec, to?.kind).toBeDefined();
      expect(fromSpec?.outputs.some((p) => p.id === wire.from_pin), `${from?.kind}.${wire.from_pin}`).toBe(true);
      expect(toSpec?.inputs.some((p) => p.id === wire.to_pin), `${to?.kind}.${wire.to_pin}`).toBe(true);
    }
  }

  it("carries the floorplan + VGA + heatmap nodes and wires validly", () => {
    const graph = getShowcaseBlueprint("commercial_floorplan");
    expect(graph.name).toBe("showcase_v9_commercial_floorplan");
    const kinds = graph.nodes.map((n) => n.kind);
    expect(kinds).toContain("solid.commercial_floorplan");
    expect(kinds).toContain("math.vga_analysis");
    expect(kinds).toContain("solid.heatmap_grid");
    expect(kinds).toContain("output.viewport");
    expect(graph.wires.some((w) => w.from_pin === "wall_curves" && w.to_pin === "walls")).toBe(true);
    expect(graph.wires.some((w) => w.from_pin === "integration" && w.to_pin === "values")).toBe(true);
    expectWiresValid(graph);
  });

  it("evaluates cleanly to finite meshes via evaluateGraphLocal", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("commercial_floorplan"));
    expect(res.meshes.length).toBeGreaterThanOrEqual(3);
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
  });

  it("emits at least one mesh carrying vertexColors AND heatmapMeta", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("commercial_floorplan"));
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    for (const mesh of heats) {
      expect(mesh.vertexColors?.length).toBe(mesh.positions.length);
      expect(typeof mesh.heatmapMeta?.title).toBe("string");
      expect(typeof mesh.heatmapMeta?.unit).toBe("string");
      expect(Number.isFinite(mesh.heatmapMeta?.minValue)).toBe(true);
      expect(Number.isFinite(mesh.heatmapMeta?.maxValue)).toBe(true);
    }
  });

  it("keeps those colours intact through cloneMesh", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("commercial_floorplan"));
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    const cloned = cloneMesh(heats[0] as TriMeshData);
    expect(cloned.vertexColors).toEqual(heats[0]?.vertexColors);
    expect(cloned.heatmapMeta).toEqual(heats[0]?.heatmapMeta);
  });
});

describe("ShowcaseSolarCourtyard heatmap preservation (regression)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  function expectWiresValid(graph: BlueprintGraph): void {
    const nodeById = new Map(graph.nodes.map((n) => [n.id, n]));
    for (const wire of graph.wires) {
      const from = nodeById.get(wire.from_node);
      const to = nodeById.get(wire.to_node);
      expect(from, `wire ${wire.id} from`).toBeDefined();
      expect(to, `wire ${wire.id} to`).toBeDefined();
      const fromSpec = byKind.get(from?.kind ?? "");
      const toSpec = byKind.get(to?.kind ?? "");
      expect(fromSpec, from?.kind).toBeDefined();
      expect(toSpec, to?.kind).toBeDefined();
      expect(fromSpec?.outputs.some((p) => p.id === wire.from_pin), `${from?.kind}.${wire.from_pin}`).toBe(true);
      expect(toSpec?.inputs.some((p) => p.id === wire.to_pin), `${to?.kind}.${wire.to_pin}`).toBe(true);
    }
  }

  it("carries the courtyard + streamlines nodes and wires validly", () => {
    const graph = getShowcaseBlueprint("solar_courtyard");
    expect(graph.name).toBe("showcase_v9_solar_courtyard");
    const kinds = graph.nodes.map((n) => n.kind);
    expect(kinds).toContain("solid.solar_courtyard");
    expect(kinds).toContain("solid.wind_streamlines");
    expect(kinds).toContain("output.viewport");
    expect(kinds).toContain("output.curve_preview");
    const courtyard = graph.nodes.find((n) => n.kind === "solid.solar_courtyard");
    expect(courtyard?.params.target_far).toEqual(fv(2.6));
    expect(graph.wires.some((w) => w.from_pin === "heatmap" && w.to_pin === "geometry")).toBe(true);
    expect(graph.wires.some((w) => w.from_pin === "curves" && w.to_pin === "curve")).toBe(true);
    expectWiresValid(graph);
  });

  it("evaluates cleanly to finite meshes and curves via evaluateGraphLocal", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("solar_courtyard"));
    expect(res.meshes.length).toBeGreaterThanOrEqual(3);
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
    expect(res.curves.length).toBeGreaterThanOrEqual(3);
  });

  it("emits at least one mesh carrying vertexColors AND heatmapMeta (Turbo solar)", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("solar_courtyard"));
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    const turbo = heats.filter((m) => m.heatmapMeta?.palette === "turbo");
    expect(turbo.length).toBeGreaterThanOrEqual(1);
    for (const mesh of turbo) {
      expect(mesh.vertexColors?.length).toBe(mesh.positions.length);
      expect(mesh.heatmapMeta?.maxValue).toBeGreaterThan(mesh.heatmapMeta?.minValue ?? -Infinity);
    }
  });

  it("also preserves the Viridis wind-streamline ribbons", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("solar_courtyard"));
    const heats = heatmapMeshes(res.meshes);
    const viridis = heats.filter((m) => m.heatmapMeta?.palette === "viridis");
    expect(viridis.length).toBeGreaterThanOrEqual(1);
    for (const mesh of viridis) expect(mesh.vertexColors?.length).toBe(mesh.positions.length);
  });

  it("keeps those colours intact through cloneMesh", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("solar_courtyard"));
    const heats = heatmapMeshes(res.meshes);
    expect(heats.length).toBeGreaterThanOrEqual(1);
    const cloned = cloneMesh(heats[0] as TriMeshData);
    expect(cloned.vertexColors).toEqual(heats[0]?.vertexColors);
    expect(cloned.heatmapMeta).toEqual(heats[0]?.heatmapMeta);
  });

  it("buildSolarCourtyardShowcase matches the getShowcaseBlueprint route", () => {
    const direct = buildSolarCourtyardShowcase();
    const routed = getShowcaseBlueprint("solar_courtyard");
    expect(direct.name).toBe(routed.name);
    expect(direct.nodes.map((n) => n.kind)).toEqual(routed.nodes.map((n) => n.kind));
    expect(direct.wires.length).toBe(routed.wires.length);
  });
});
