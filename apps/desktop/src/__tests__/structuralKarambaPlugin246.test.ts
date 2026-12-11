import { describe, expect, it } from "vitest";
import {
  colormapTurbo, colormapViridis, computeEmbodiedCarbonLca, computeThrustNetworkVault,
  computeTrussFea3d, generateFunicularVaultShell, generateTimberGridshell, generateTopoOptCantilever,
} from "../plugins/structuralKarambaPlugin";

const rgb = (c: number[]) => c.length === 3 && c.every((v) => Number.isInteger(v) && v >= 0 && v <= 255);
const finite = (a: number[]) => a.length > 0 && a.every((v) => Number.isFinite(v));
const triCount = (m: any): number => {
  if (Array.isArray(m?.indices)) return m.indices.length / 3;
  if (Array.isArray(m?.triangles)) return m.triangles.length;
  if (Array.isArray(m?.faces)) return m.faces.length;
  return 0;
};
const corners = (h: number[], nx: number, ny: number) => [h[0]!, h[nx]!, h[ny * (nx + 1)]!, h[(ny + 1) * (nx + 1) - 1]!];

describe("colormaps", () => {
  it("turbo at 0 returns integer rgb in 0..255", () => expect(rgb(colormapTurbo(0))).toBe(true));
  it("turbo at 1 returns integer rgb in 0..255", () => expect(rgb(colormapTurbo(1))).toBe(true));
  it("viridis at 0.5 returns integer rgb in 0..255", () => expect(rgb(colormapViridis(0.5))).toBe(true));
  it("clamps t below 0 to t = 0", () => {
    expect(colormapTurbo(-2)).toEqual(colormapTurbo(0));
    expect(colormapViridis(-0.5)).toEqual(colormapViridis(0));
  });
  it("clamps t above 1 to t = 1", () => {
    expect(colormapTurbo(3)).toEqual(colormapTurbo(1));
    expect(colormapViridis(2)).toEqual(colormapViridis(1));
  });
  it("turbo and viridis differ at mid range", () => expect(colormapTurbo(0.5)).not.toEqual(colormapViridis(0.5)));
  it("is deterministic for equal inputs", () => expect(colormapTurbo(0.37)).toEqual(colormapTurbo(0.37)));
  it("stays in gamut across the whole domain", () => {
    for (let t = 0; t <= 1.0001; t += 0.1) {
      expect(rgb(colormapTurbo(t)) && rgb(colormapViridis(t))).toBe(true);
    }
  });
});

describe("computeTrussFea3d", () => {
  it("returns finite member forces and positive totals", () => {
    const r = computeTrussFea3d({});
    expect(finite(r.memberForcesKn)).toBe(true);
    expect(r.totalMassKg).toBeGreaterThan(0);
  });
  it("is deterministic", () => {
    const a = computeTrussFea3d({ span: 12, loadKn: 50 });
    const b = computeTrussFea3d({ span: 12, loadKn: 50 });
    expect(a.maxDeflectionMm).toBe(b.maxDeflectionMm);
  });
  it("deflection grows with load", () => {
    expect(computeTrussFea3d({ loadKn: 20 }).maxDeflectionMm).toBeLessThan(computeTrussFea3d({ loadKn: 80 }).maxDeflectionMm);
  });
  it("deflection grows with span", () => {
    expect(computeTrussFea3d({ span: 8 }).maxDeflectionMm).toBeLessThan(computeTrussFea3d({ span: 20 }).maxDeflectionMm);
  });
  it("orders material stiffness steel < alu < glulam deflection", () => {
    const steel = computeTrussFea3d({ materialCode: 0 }).maxDeflectionMm;
    const alu = computeTrussFea3d({ materialCode: 2 }).maxDeflectionMm;
    const glulam = computeTrussFea3d({ materialCode: 1 }).maxDeflectionMm;
    expect(steel).toBeLessThan(alu);
    expect(alu).toBeLessThan(glulam);
  });
  it("reports a positive deflection ratio and utilization", () => {
    const r = computeTrussFea3d({});
    expect(r.deflectionRatio).toBeGreaterThan(0);
    expect(r.maxUtilization).toBeGreaterThan(0);
  });
  it("reports positive embodied carbon and a turbo heatmap", () => {
    const r = computeTrussFea3d({});
    expect(r.embodiedCarbonKg).toBeGreaterThan(0);
    expect(r.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });
  it("heatmap vertex colors match positions", () => {
    const r = computeTrussFea3d({});
    expect(r.heatmapMesh.vertexColors?.length).toBe(r.heatmapMesh.positions.length);
  });
  it("more bays yields at least as many members", () => {
    expect(computeTrussFea3d({ bays: 8 }).memberForcesKn.length)
      .toBeGreaterThanOrEqual(computeTrussFea3d({ bays: 4 }).memberForcesKn.length);
  });
});

describe("computeThrustNetworkVault", () => {
  it("returns an (nx + 1) * (ny + 1) height grid", () => {
    const r = computeThrustNetworkVault({ nx: 5, ny: 5 });
    expect(r.heightsM.length).toBe((5 + 1) * (5 + 1));
    expect(finite(r.heightsM)).toBe(true);
  });
  it("pins all four corners to z = 0", () => {
    const r = computeThrustNetworkVault({ nx: 5, ny: 5 });
    expect(corners(r.heightsM, 5, 5).every((z) => z === 0)).toBe(true);
  });
  it("crown height equals the maximum height", () => {
    const r = computeThrustNetworkVault({ nx: 6, ny: 6 });
    expect(r.crownHeightM).toBeCloseTo(Math.max(...r.heightsM), 6);
    expect(r.crownHeightM).toBeGreaterThan(0);
  });
  it("has positive thrust and compression", () => {
    const r = computeThrustNetworkVault({});
    expect(r.horizontalThrustKn).toBeGreaterThan(0);
    expect(r.maxCompressionMpa).toBeGreaterThan(0);
  });
  it("raises thrust with force density", () => {
    const lo = computeThrustNetworkVault({ forceDensity: 1 });
    const hi = computeThrustNetworkVault({ forceDensity: 4 });
    expect(hi.horizontalThrustKn).toBeGreaterThan(lo.horizontalThrustKn);
  });
  it("raises crown height with surface load", () => {
    expect(computeThrustNetworkVault({ loadKnM2: 1 }).crownHeightM)
      .toBeLessThan(computeThrustNetworkVault({ loadKnM2: 5 }).crownHeightM);
  });
  it("grows shell volume with span", () => {
    const small = computeThrustNetworkVault({ spanX: 10, spanY: 10 });
    const large = computeThrustNetworkVault({ spanX: 20, spanY: 20 });
    expect(small.shellVolumeM3).toBeGreaterThan(0);
    expect(large.shellVolumeM3).toBeGreaterThan(small.shellVolumeM3);
  });
  it("uses the viridis heatmap with matching color count", () => {
    const r = computeThrustNetworkVault({});
    expect(r.heatmapMesh.heatmapMeta?.palette).toBe("viridis");
    expect(r.heatmapMesh.vertexColors?.length).toBe(r.heatmapMesh.positions.length);
  });
  it("is deterministic", () => {
    expect(computeThrustNetworkVault({ nx: 4, ny: 4 }).heightsM)
      .toEqual(computeThrustNetworkVault({ nx: 4, ny: 4 }).heightsM);
  });
});

describe("computeEmbodiedCarbonLca", () => {
  it("uses the 175 kg/m2 base for system 0 at reference span and floors", () => {
    expect(computeEmbodiedCarbonLca({ gfaM2: 10000, floors: 4, spanM: 6, systemCode: 0 }).carbonIntensityKgM2).toBeCloseTo(175, 6);
  });
  it("maps system codes to the 175/285/420/495 bases", () => {
    const base = [0, 1, 2, 3].map((systemCode) => computeEmbodiedCarbonLca({ gfaM2: 1000, floors: 4, spanM: 6, systemCode }).carbonIntensityKgM2);
    expect(base[0]).toBeCloseTo(175, 6);
    expect(base[1]).toBeCloseTo(285, 6);
    expect(base[2]).toBeCloseTo(420, 6);
    expect(base[3]).toBeCloseTo(495, 6);
  });
  it("applies the 3.5 % span premium per metre beyond 6", () => {
    expect(computeEmbodiedCarbonLca({ gfaM2: 1000, floors: 4, spanM: 12, systemCode: 0 }).carbonIntensityKgM2).toBeCloseTo(175 * 1.21, 6);
  });
  it("applies the 1.2 % floor premium per storey beyond 4", () => {
    expect(computeEmbodiedCarbonLca({ gfaM2: 1000, floors: 8, spanM: 6, systemCode: 0 }).carbonIntensityKgM2).toBeCloseTo(175 * 1.048, 6);
  });
  it("converts total carbon from kg to tonnes via gfa", () => {
    const r = computeEmbodiedCarbonLca({ gfaM2: 10000, floors: 4, spanM: 6, systemCode: 0 });
    expect(r.totalCo2eTonnes).toBeCloseTo((r.carbonIntensityKgM2 * 10000) / 1000, 3);
  });
  it("doubles total carbon when gfa doubles", () => {
    const a = computeEmbodiedCarbonLca({ gfaM2: 5000 });
    const b = computeEmbodiedCarbonLca({ gfaM2: 10000 });
    expect(b.totalCo2eTonnes).toBeCloseTo(2 * a.totalCo2eTonnes, 3);
  });
  it("reports timber savings above 50 %", () => {
    expect(computeEmbodiedCarbonLca({}).timberVsRcSavingsPct).toBeGreaterThan(50);
  });
  it("returns four positive comparison intensities", () => {
    const c = computeEmbodiedCarbonLca({}).comparisonKgM2;
    expect(c.length).toBe(4);
    expect(c.every((v) => v > 0)).toBe(true);
  });
  it("reports RIBA 2030 compliance as a boolean", () => {
    expect(typeof computeEmbodiedCarbonLca({}).riba2030Compliant).toBe("boolean");
  });
});

describe("generateFunicularVaultShell", () => {
  const shell = generateFunicularVaultShell({ nx: 5, ny: 5 });
  it("returns a mesh and a turbo heatmap", () => {
    expect(shell.mesh).toBeTruthy();
    expect(shell.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });
  it("has positive crown height and thrust", () => {
    expect(shell.crownHeightM).toBeGreaterThan(0);
    expect(shell.horizontalThrustKn).toBeGreaterThan(0);
  });
  it("produces rib curves", () => expect(shell.ribCurves.length).toBeGreaterThan(0));
  it("an oculus reduces the triangle count", () => {
    const plain = generateFunicularVaultShell({ nx: 6, ny: 6, oculusRatio: 0 });
    const holed = generateFunicularVaultShell({ nx: 6, ny: 6, oculusRatio: 0.3 });
    expect(triCount(holed.mesh)).toBeLessThan(triCount(plain.mesh));
  });
  it("grows shell volume with span", () => {
    expect(shell.shellVolumeM3).toBeGreaterThan(0);
    expect(generateFunicularVaultShell({ spanX: 12, spanY: 12 }).shellVolumeM3)
      .toBeGreaterThan(generateFunicularVaultShell({ spanX: 6, spanY: 6 }).shellVolumeM3);
  });
  it("reports positive embodied carbon", () => expect(shell.embodiedCarbonKg).toBeGreaterThan(0));
  it("heatmap vertex colors match positions", () => {
    expect(shell.heatmapMesh.vertexColors?.length).toBe(shell.heatmapMesh.positions.length);
  });
  it("is deterministic", () => {
    expect(generateFunicularVaultShell({ nx: 4, ny: 4 }).crownHeightM)
      .toBe(generateFunicularVaultShell({ nx: 4, ny: 4 }).crownHeightM);
  });
});

describe("generateTimberGridshell", () => {
  const grid = generateTimberGridshell({ gridU: 5, gridV: 5 });
  it("produces lamella curves", () => expect(grid.lamellaCurves.length).toBeGreaterThan(0));
  it("refines lamellas with the grid resolution", () => {
    expect(generateTimberGridshell({ gridU: 8, gridV: 8 }).lamellaCurves.length)
      .toBeGreaterThanOrEqual(generateTimberGridshell({ gridU: 4, gridV: 4 }).lamellaCurves.length);
  });
  it("taller rise lengthens members and increases deflection", () => {
    expect(generateTimberGridshell({ rise: 6 }).maxDeflectionMm)
      .toBeGreaterThan(generateTimberGridshell({ rise: 1 }).maxDeflectionMm);
  });
  it("reports positive deflection under load", () => expect(grid.maxDeflectionMm).toBeGreaterThan(0));
  it("grows timber volume with span", () => {
    expect(grid.timberVolumeM3).toBeGreaterThan(0);
    expect(generateTimberGridshell({ spanX: 16, spanY: 16 }).timberVolumeM3)
      .toBeGreaterThan(generateTimberGridshell({ spanX: 8, spanY: 8 }).timberVolumeM3);
  });
  it("reports positive embodied carbon", () => expect(grid.embodiedCarbonKg).toBeGreaterThan(0));
  it("uses the viridis heatmap with matching color count", () => {
    expect(grid.heatmapMesh.heatmapMeta?.palette).toBe("viridis");
    expect(grid.heatmapMesh.vertexColors?.length).toBe(grid.heatmapMesh.positions.length);
  });
  it("is deterministic", () => {
    expect(generateTimberGridshell({ gridU: 4, gridV: 4 }).maxDeflectionMm)
      .toBe(generateTimberGridshell({ gridU: 4, gridV: 4 }).maxDeflectionMm);
  });
});

describe("generateTopoOptCantilever", () => {
  const simp = generateTopoOptCantilever({ volumeFraction: 0.5 });
  it("keeps compliance ratio strictly between 0 and 1", () => {
    expect(simp.complianceRatio).toBeGreaterThan(0);
    expect(simp.complianceRatio).toBeLessThan(1);
  });
  it("reduces mass", () => expect(simp.massReductionPct).toBeGreaterThan(0));
  it("respects the volume budget", () => {
    expect(simp.achievedVolumeFraction).toBeGreaterThan(0);
    expect(simp.achievedVolumeFraction).toBeLessThanOrEqual(0.5);
  });
  it("allows more material as the volume fraction rises", () => {
    expect(generateTopoOptCantilever({ volumeFraction: 0.6 }).achievedVolumeFraction)
      .toBeGreaterThanOrEqual(generateTopoOptCantilever({ volumeFraction: 0.3 }).achievedVolumeFraction);
  });
  it("uses the turbo heatmap with matching color count", () => {
    expect(simp.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
    expect(simp.heatmapMesh.vertexColors?.length).toBe(simp.heatmapMesh.positions.length);
  });
  it("returns a mesh", () => expect(simp.mesh).toBeTruthy());
  it("is deterministic", () => {
    expect(generateTopoOptCantilever({ nx: 12, ny: 8 }).complianceRatio)
      .toBe(generateTopoOptCantilever({ nx: 12, ny: 8 }).complianceRatio);
  });
});
