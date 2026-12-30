import { describe, expect, it } from "vitest";
import * as ac from "./acousticsOdeonPlugin";
import * as ad from "./adaptiveFacadeRoboticsPlugin";
import * as bc from "./buildingCodePlugin";
import * as cr from "./crowdPedsimPlugin";
import * as ur from "./urban15MinCityPlugin";

const isFiniteNum = (v: any): boolean => typeof v === "number" && Number.isFinite(v);
const checkMesh = (m: any) => {
  if (!m) return;
  for (const p of m.positions ?? []) for (const c of p) expect(Number.isFinite(c)).toBe(true);
  for (const n of m.normals ?? []) for (const c of n) expect(Number.isFinite(c)).toBe(true);
  for (const i of m.indices ?? []) expect(Number.isInteger(i) && i >= 0).toBe(true);
  if (m.heatmapMeta) {
    expect(Number.isFinite(m.heatmapMeta.minValue)).toBe(true);
    expect(Number.isFinite(m.heatmapMeta.maxValue)).toBe(true);
    expect(m.heatmapMeta.maxValue).toBeGreaterThanOrEqual(m.heatmapMeta.minValue);
  }
  if (m.vertexColors) for (const c of m.vertexColors) for (const ch of c) expect(Number.isFinite(ch)).toBe(true);
};

describe("fuzz", () => {
  it("acoustics", () => {
    const cases = [
      {}, { volumeM3: 0, surfaceAreaM2: 0, meanAbsorption: 0, audienceCount: 0 },
      { volumeM3: NaN, surfaceAreaM2: NaN, meanAbsorption: NaN, audienceCount: NaN },
      { length: 0, width: 0, height: 0 }, { spanX: 0, spanY: 0, mountHeight: 0, panelRows: 0, panelCols: 0 },
    ];
    for (const c of cases) {
      try {
        const r1 = ac.computeSabineEyringRt60(c as any);
        expect(Object.values(r1).every((v:any)=> typeof v==="boolean" || (Array.isArray(v)? v.every(Number.isFinite): Number.isFinite(v)))).toBe(true);
        const r2 = ac.computeAuditoriumRaytrace(c as any);
        checkMesh(r2.heatmapMesh); expect(Number.isFinite(r2.meanC80Db)).toBe(true);
        const r3 = ac.generateConcertHallShell(c as any);
        checkMesh(r3.mesh); checkMesh(r3.heatmapMesh);
        const r4 = ac.generateAcousticCanopyArray(c as any);
        checkMesh(r4.mesh); checkMesh(r4.heatmapMesh); expect(Number.isFinite(r4.coverageUniformity)).toBe(true);
      } catch (e) { throw new Error("acoustics crash: "+String(e)); }
    }
  });
  it("adaptive", () => {
    const cases = [{}, { facadeW: 0, facadeH: 0, cols: 0, rows: 0 }, { spanM: 0, bayCount: 0 }, { facadeW: 0, facadeH:0, cols:0, rows:0 }, { spanX:0, spanY:0, rise:0, rings:0, sectors:0 }];
    for (const c of cases) {
      try {
        const r1 = ad.computeAdaptiveShadingSolar(c as any);
        checkMesh(r1.heatmapMesh);
        const r2 = ad.computeRoboticTimberToolpath(c as any);
        expect(Number.isFinite(r2.totalCutLengthM)).toBe(true);
        const r3 = ad.generateKineticOrigamiFacade(c as any);
        checkMesh(r3.mesh); checkMesh(r3.heatmapMesh);
        const r4 = ad.generateRoboticTimberPavilion(c as any);
        checkMesh(r4.mesh); checkMesh(r4.heatmapMesh); expect(Number.isFinite(r4.timberVolumeM3)).toBe(true);
      } catch (e) { throw new Error("adaptive crash: "+String(e)); }
    }
  });
  it("building", () => {
    const cases = [{}, { width: 0, depth: 0, cols: 0, rows: 0 }, { width: 0, depth: 0, floors: 0 }, { width: 0, depth: 0 }];
    for (const c of cases) {
      try {
        const r1 = bc.computeEgressDijkstra(c as any);
        checkMesh(r1.heatmapMesh);
        const r2 = bc.computeDaylightDepth(c as any);
        checkMesh(r2.heatmapMesh);
        const r3 = bc.generateCoreFloorplan(c as any);
        checkMesh(r3.mesh); checkMesh(r3.heatmapMesh);
        const r4 = bc.generateParkingLayout(c as any);
        checkMesh(r4.mesh);
      } catch (e) { throw new Error("building crash: "+String(e)); }
    }
  });
  it("crowd", () => {
    const cases = [{}, { hallW: 0, hallD: 0, agentCount: 0, steps: 0 }, { occupants: 0 }, { length: 0, width: 0, height: 0 }, { outerRadius: 0, innerRadius: 0, tiers: 0, vomitories: 0 }];
    for (const c of cases) {
      try {
        const r1 = cr.computeSocialForceCrowd(c as any);
        checkMesh(r1.heatmapMesh);
        const r2 = cr.computeFruinLosAudit(c as any);
        expect(Object.values(r2).every((v:any)=>Number.isFinite(v))).toBe(true);
        const r3 = cr.generateTransitConcourseHub(c as any);
        checkMesh(r3.mesh);
        const r4 = cr.generateStadiumVomitoryBowl(c as any);
        checkMesh(r4.mesh); checkMesh(r4.heatmapMesh);
      } catch (e) { throw new Error("crowd crash: "+String(e)); }
    }
  });
  it("urban", () => {
    const cases = [{}, { width: 0, depth: 0, cols: 0, rows: 0 }, { siteW: 0, siteD: 0 }, { corridorLength: 0, corridorWidth: 0 }];
    for (const c of cases) {
      try {
        const r1 = ur.computeIsochroneWalkshed(c as any);
        checkMesh(r1.heatmapMesh);
        const r2 = ur.computeLandUseEntropy(c as any);
        expect(Object.values(r2).every((v:any)=>Number.isFinite(v))).toBe(true);
        const r3 = ur.generateTodDistrictMasterplan(c as any);
        checkMesh(r3.mesh); checkMesh(r3.heatmapMesh);
        const r4 = ur.generateTransitCorridorBlocks(c as any);
        checkMesh(r4.mesh); checkMesh(r4.heatmapMesh);
      } catch (e) { throw new Error("urban crash: "+String(e)); }
    }
  });
});
