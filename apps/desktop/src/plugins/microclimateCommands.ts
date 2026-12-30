import type { CurveData, TriMeshData } from "../types/blueprint";
import {
  computeSolarRadiationGrid,
  computeWindCanyon,
  generateSolarCourtyard,
  generateWindStreamlines,
} from "./urbanMicroclimatePlugin";

const fmt = (value: number, digits = 2): string => Number.isFinite(value) ? Number(value).toFixed(digits) : "n/a";

export function runMicroclimateCommand(
  cmd: string,
  enabled: boolean,
  optNum: (aliases: string[], fallback: number) => number,
  obstacles: TriMeshData[] = [],
  reportData?: import("./sdk").PluginInvocation["report"],
): { meshes: TriMeshData[]; curves: CurveData[]; message: string; disabled: boolean } | null {
  if (typeof cmd !== "string") return null;
  const safeObstacles = Array.isArray(obstacles) ? obstacles.filter(Boolean) : [];
  const key = cmd.trim().toLowerCase();
  if (key !== "solarradiation" && key !== "windcanyon" && key !== "solarcourtyard") return null;

  const canonical =
    key === "solarradiation" ? "SolarRadiation" : key === "windcanyon" ? "WindCanyon" : "SolarCourtyard";

  if (!enabled) {
    return {
      meshes: [],
      curves: [],
      message: `${canonical} is disabled; no geometry generated.`,
      disabled: true,
    };
  }

  if (key === "solarradiation") {
    const report = computeSolarRadiationGrid({
      width: optNum(["Width", "width"], 100),
      depth: optNum(["Depth", "depth"], 80),
      cols: Math.round(optNum(["Cols", "cols"], 20)),
      rows: Math.round(optNum(["Rows", "rows"], 16)),
      latitude: optNum(["Latitude", "latitude"], 39.9),
      obstacles: safeObstacles,
    });
    reportData?.({ rows: report.cellKwhM2.map((annualKwhM2, i) => ({
      row: Math.floor(i / report.cols), column: i % report.cols, annualKwhM2,
    })) });
    return {
      meshes: [report.heatmapMesh],
      curves: [],
      message: `SolarRadiation: ${report.cols}x${report.rows} grid, mean ${fmt(report.meanKwhM2)} kWh/m2/year, max ${fmt(report.maxKwhM2)} kWh/m2/year, shaded ${fmt(report.shadedRatio * 100, 1)}%.`,
      disabled: false,
    };
  }

  if (key === "windcanyon") {
    const width = optNum(["Width", "width"], 100);
    const depth = optNum(["Depth", "depth"], 80);
    const windSpeed = optNum(["WindSpeed", "windSpeed", "windspeed"], 4.5);
    const windDirDeg = optNum(["WindDir", "windDir", "windDirDeg", "winddir"], 315);
    const report = computeWindCanyon({
      width,
      depth,
      cols: Math.round(optNum(["Cols", "cols"], 20)),
      rows: Math.round(optNum(["Rows", "rows"], 16)),
      windSpeed,
      windDirDeg,
      obstacles: safeObstacles,
    });
    const streamlines = generateWindStreamlines({ width, depth, windDirDeg, windSpeed, obstacles: safeObstacles });
    const { meanSpeedMs, venturiPeakMs, comfortRatio, eligibleCells, excludedCells, qualifyingCells } = report;
    reportData?.({ rows: report.windSpeedsMs.map((speed, i) => ({
      row: Math.floor(i / report.cols), column: i % report.cols, exterior: report.exteriorMask[i],
      windSpeedMs: report.exteriorMask[i] ? speed : null,
    })) });
    const grid = `WindCanyon: ${report.cols}x${report.rows} grid`;
    const metrics = meanSpeedMs === null || venturiPeakMs === null || comfortRatio === null
      ? `metrics unavailable: no exterior samples (${excludedCells} cells excluded).`
      : `mean wind ${fmt(meanSpeedMs)} m/s, venturi peak ${fmt(venturiPeakMs)} m/s, comfort ${fmt(comfortRatio * 100, 1)}% (${qualifyingCells}/${eligibleCells} exterior cells at or below 4 m/s; ${excludedCells} cells excluded).`;
    return {
      meshes: [report.heatmapMesh, streamlines.mesh],
      curves: streamlines.curves,
      message: `${grid}, ${metrics}`,
      disabled: false,
    };
  }

  const result = generateSolarCourtyard({
    siteW: optNum(["Width", "width", "siteW"], 100),
    siteD: optNum(["Depth", "depth", "siteD"], 80),
    targetFar: optNum(["Far", "far", "targetFar", "FAR"], 2.6),
    latitude: optNum(["Latitude", "latitude"], 39.9),
    southStepRatio: optNum(["SouthStepRatio", "southStepRatio"], 0.45),
  });
  reportData?.({ rows: [{ achievedFar: result.achievedFar, courtyardSunHours: result.courtyardSunHours,
    annualPvYieldMwh: result.annualPvYieldMwh, meanSolarKwhM2: result.meanSolarKwhM2 }] });
  const pvYieldMwh = result.annualPvYieldMwh ?? result.pvYieldMwh;
  return {
    meshes: [result.mesh, result.heatmapMesh],
    curves: [],
    message: `SolarCourtyard: achieved FAR ${fmt(result.achievedFar)}, courtyard sun ${fmt(result.courtyardSunHours, 1)} h, PV yield ${fmt(pvYieldMwh)} MWh/year, mean solar ${fmt(result.meanSolarKwhM2)} kWh/m2/year.`,
    disabled: false,
  };
}
