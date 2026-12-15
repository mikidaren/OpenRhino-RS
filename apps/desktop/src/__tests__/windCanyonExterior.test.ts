import { describe, expect, it } from "vitest";
import { buildCatalog, bv, fv, iv } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { makeBox } from "../core/geometry/meshBuilders";
import { runMicroclimateCommand } from "../plugins/microclimateCommands";
import { computeWindCanyon } from "../plugins/urbanMicroclimatePlugin";
import type { PinValue, TriMeshData } from "../types/blueprint";

const domain = { width: 8, depth: 8, cols: 4, rows: 4, windDirDeg: 0 };
const halfFootprint = makeBox(4, 8, 4, { x: 2, y: 4, z: 2 });
const fullFootprint = makeBox(8, 8, 4, { x: 4, y: 4, z: 2 });
const halfExterior = Array.from({ length: 16 }, (_, index) => index % 4 >= 2);

function blueprint(windSpeed: number, obstacles: TriMeshData[]) {
  return evaluateV9Node("math.wind_canyon", {
    width: fv(domain.width),
    depth: fv(domain.depth),
    cols: iv(domain.cols),
    rows: iv(domain.rows),
    wind_dir_deg: fv(domain.windDirDeg),
    wind_speed: fv(windSpeed),
    obstacles: { kind: "GeometryList", value: obstacles },
  });
}

function command(windSpeed: number, obstacles: TriMeshData[]) {
  const values: Record<string, number> = {
    Width: domain.width, Depth: domain.depth, Cols: domain.cols, Rows: domain.rows,
    WindDir: domain.windDirDeg, WindSpeed: windSpeed,
  };
  return runMicroclimateCommand("WindCanyon", true, ([key = ""], fallback) => values[key] ?? fallback, obstacles);
}

describe("WindCanyon exterior sample eligibility", () => {
  it("keeps all samples with no obstacle and does not count 9 m/s as comfortable", () => {
    const report = computeWindCanyon({ ...domain, windSpeed: 9 });
    expect(report.exteriorMask).toEqual(Array(16).fill(true));
    expect(report).toMatchObject({
      eligibleCells: 16, excludedCells: 0, qualifyingCells: 0,
      meanSpeedMs: 9, venturiPeakMs: 9, comfortRatio: 0,
    });
  });

  it("keeps the speeds and heatmap grid aligned but excludes footprint zeros from all metrics", () => {
    const report = computeWindCanyon({ ...domain, windSpeed: 9, obstacles: [halfFootprint] });
    const open = computeWindCanyon({ ...domain, windSpeed: 9 });
    expect(report.exteriorMask).toEqual(halfExterior);
    expect(report.windSpeedsMs).toEqual(halfExterior.map((eligible) => eligible ? 9 : 0));
    expect(report.heatmapMesh.positions).toEqual(open.heatmapMesh.positions);
    expect(report.heatmapMesh.indices).toEqual(open.heatmapMesh.indices);
    expect(report.heatmapMesh.vertexColors).toHaveLength(open.heatmapMesh.positions.length);
    expect(report).toMatchObject({
      eligibleCells: 8, excludedCells: 8, qualifyingCells: 0,
      meanSpeedMs: 9, venturiPeakMs: 9, comfortRatio: 0,
    });
  });

  it("forms the ratio of qualifying exterior wake samples to all exterior samples", () => {
    const report = computeWindCanyon({
      width: 80, depth: 80, cols: 16, rows: 16, windSpeed: 6, windDirDeg: 90,
      obstacles: [makeBox(20, 20, 20, { x: 40, y: 40, z: 10 })],
    });
    const sampled = report.windSpeedsMs.filter((_, index) => report.exteriorMask[index]);
    const qualifying = sampled.filter((speed) => speed <= 4).length;
    expect(report.excludedCells).toBe(16);
    expect(sampled).toHaveLength(240);
    expect(qualifying).toBeGreaterThan(0);
    expect(qualifying).toBeLessThan(sampled.length);
    expect(report.qualifyingCells).toBe(qualifying);
    expect(report.comfortRatio).toBeCloseTo(qualifying / sampled.length);
    expect(report.meanSpeedMs).toBeCloseTo(sampled.reduce((sum, speed) => sum + speed, 0) / sampled.length);
  });

  it("counts exterior calm zeros as real samples and includes the 4 m/s threshold", () => {
    for (const windSpeed of [0, 4]) {
      const report = computeWindCanyon({ ...domain, windSpeed, obstacles: [halfFootprint] });
      expect(report.exteriorMask).toEqual(halfExterior);
      expect(report).toMatchObject({
        eligibleCells: 8, excludedCells: 8, qualifyingCells: 8,
        meanSpeedMs: windSpeed, venturiPeakMs: windSpeed, comfortRatio: 1,
      });
    }
    const zero = blueprint(0, [halfFootprint]);
    expect(zero).toMatchObject({
      mean_speed: fv(0), comfort_ratio: fv(1), has_exterior: bv(true),
      exterior_mask: { kind: "FloatList", value: halfExterior.map((eligible) => eligible ? 1 : 0) },
      eligible_cells: iv(8), excluded_cells: iv(8), qualifying_cells: iv(8),
    });
  });

  it("reports unavailable metrics for a fully excluded grid instead of calm or 100% comfort", () => {
    const report = computeWindCanyon({ ...domain, windSpeed: 9, obstacles: [fullFootprint] });
    expect(report.exteriorMask).toEqual(Array(16).fill(false));
    expect(report.windSpeedsMs).toEqual(Array(16).fill(0));
    expect(report).toMatchObject({
      eligibleCells: 0, excludedCells: 16, qualifyingCells: 0,
      meanSpeedMs: null, venturiPeakMs: null, comfortRatio: null,
    });
    const result = command(9, [fullFootprint]);
    expect(result?.message).toContain("metrics unavailable: no exterior samples (16 cells excluded)");
    expect(result?.message).not.toMatch(/mean wind|venturi peak|comfort|%/i);
    expect(result?.meshes[0]?.heatmapMeta?.title).toContain("no exterior samples");
    expect(command(4, [halfFootprint])?.message).toContain("comfort 100.0% (8/8 exterior cells");
  });

  it("keeps persisted Float pins compatible and publishes matching frontend catalog/pin kinds", () => {
    const out = blueprint(9, [fullFootprint])!;
    expect(out).toMatchObject({
      mean_speed: fv(0), venturi_peak: fv(0), comfort_ratio: fv(0),
      exterior_mask: { kind: "FloatList", value: Array(16).fill(0) },
      eligible_cells: iv(0), excluded_cells: iv(16), qualifying_cells: iv(0), has_exterior: bv(false),
    });
    const catalog = buildCatalog().find((spec) => spec.kind === "math.wind_canyon")!;
    const actualKinds = Object.fromEntries(Object.entries(out).map(([id, pin]: [string, PinValue]) => [id, pin.kind]));
    expect(actualKinds).toEqual(Object.fromEntries(catalog.outputs.map((pin) => [pin.id, pin.pin_type])));
    expect(catalog.description).toContain("when has_exterior is true");
  });
});
