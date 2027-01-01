import { stressClass, stressLabels, utciAt, vapourKpa } from "./utci";
import { position } from "../render/solar";
import { surfacePhysics, type MaterialCalibration } from "./experiment";
import type { ParameterSchema, ParameterValues, PluginCommand, PluginScene } from "./sdk";
import { resolveSite, solarFields } from "./solarHours";
import { factorFields, publishGrid, solveGrid } from "./viewFactors";

export const radiantFields: ParameterSchema = {
  ...factorFields,
  Metric: { type: "string", choices: ["MRT", "UTCI", "Shortwave", "Longwave", "Reflected"], default: "MRT" },
  AirC: { type: "number", label: "气温 (°C)", default: 30, min: -50, max: 50 },
  RH: { type: "number", label: "相对湿度 (%)", default: 60, min: 0, max: 100 },
  Wind10: { type: "number", label: "10 m 高度风速 (m/s)", default: 2, min: 0.5, max: 17 },
  Samples: { type: "number", default: 1024, min: 8, max: 65536 },
  Date: solarFields.Date, Latitude: solarFields.Latitude, Longitude: solarFields.Longitude,
  UTC: solarFields.UTC, North: solarFields.North,
  Minutes: { type: "number", label: "当地标准时（自午夜起分钟）", min: 0, max: 1439 },
  DNI: solarFields.DNI, DHI: solarFields.DHI,
  SkyC: { type: "number", label: "天空辐射温度", default: 15, min: -273.14 },
  LowerC: { type: "number", label: "下半球边界温度", default: 30, min: -273.14 },
  SurfaceC: { type: "number", label: "默认表面温度", default: 30, min: -273.14 },
  Albedo: { type: "number", default: 0.2, min: 0, max: 1 },
  Emissivity: { type: "number", default: 0.95, min: 0, max: 1 },
  Calibration: { type: "string", label: "材质或对象标定 JSON" },
  BodyAbsorptivity: { type: "number", default: 0.7, min: 0, max: 1 },
  BodyEmissivity: { type: "number", default: 0.97, min: 0.001, max: 1 },
};

export function radiantInput(scene: PluginScene, p: ParameterValues) {
  const { site, date } = resolveSite(p, scene.sun?.site);
  const minutes = Number(p.Minutes ?? scene.sun?.site.minutes ?? 720);
  const { altitude, azimuth } = position({ ...site, date, minutes });
  const rad = Math.PI / 180, r = Math.cos(rad * altitude);
  const environment = new Float32Array([r*Math.cos(rad*azimuth), r*Math.sin(rad*azimuth), Math.sin(rad*altitude),
    altitude > 0 ? Number(p.DNI) : 0, altitude > 0 ? Number(p.DHI) : 0,
    Number(p.SkyC), Number(p.LowerC), Number(p.BodyAbsorptivity), Number(p.BodyEmissivity)]);
  const calibration: MaterialCalibration = p.Calibration ? JSON.parse(String(p.Calibration)) : {};
  const meshes = scene.meshes.filter(m => !m.heatmapMeta);
  const resolved = surfacePhysics({ ...scene, meshes }, calibration);
  const used = new Set(resolved.filter(s => s.physics).map(s => s.id));
  if (p.Calibration) {
    if (!calibration || !used.size) throw new Error("标定未匹配可见网格或材质");
    for (const id of Object.keys(calibration.objects ?? {}))
      if (!used.has(id)) throw new Error("未匹配对象 " + id);
    const materials = new Set(resolved.map(s => s.materialId));
    for (const id of Object.keys(calibration.materials ?? {}))
      if (!materials.has(id)) throw new Error("未匹配材质 " + id);
  }
  // Tail entries match the three asset class codes. Assets share source faces.
  const surfaces = new Float32Array((meshes.length + 3) * 3);
  for (let i = 0; i < meshes.length + 3; i++) {
    const m = resolved[i]?.physics;
    surfaces.set([m?.albedo ?? Number(p.Albedo), m?.emissivity ?? Number(p.Emissivity),
      m?.temperatureC ?? Number(p.SurfaceC)], 3*i);
  }
  return { radiation: { surfaces, environment }, calibration,
    forcing: { ...site, date, minutes, altitude, azimuth, calibratedMeshes: used.size } };
}

const axes = ["XP", "XN", "YP", "YN", "ZP", "ZN"];
export function fluxRow(flux: Float64Array, index: number) {
  const values: Record<string, number> = {};
  let Shortwave = 0, Longwave = 0, Reflected = 0;
  axes.forEach((axis, k) => {
    const i = 25*index + 4*k, w = k < 4 ? 0.22 : 0.06;
    values["direct"+axis] = flux[i];
    values["diffuse"+axis] = flux[i+1];
    values["reflected"+axis] = flux[i+2];
    values["longwave"+axis] = flux[i+3];
    Shortwave += w*(flux[i]+flux[i+1]+flux[i+2]);
    Reflected += w*flux[i+2];
    Longwave += w*flux[i+3];
  });
  return { MRT: flux[25*index+24], Shortwave, Longwave, Reflected, ...values };
}

export const radiantComfort: PluginCommand = {
  fields: radiantFields, schema: radiantFields,
  async handler({ host, parameters: p, report }) {
    try {
      const airC = Number(p.AirC), wind10 = Number(p.Wind10), rh = Number(p.RH);
      const pressure = vapourKpa(airC, rh);
      // A high vapour pressure invalidates UTCI only. Preserve other radiation metrics.
      const fit = pressure > 5 && p.Metric !== "UTCI" ? null : utciAt(airC, wind10, rh);
      const scene = host.readScene();
      const { radiation, calibration, forcing } = radiantInput(scene, p);
      const grid = await solveGrid(host, p, { radiation }, scene);
      const { probes, factors, radiation: flux, cols, rows } = grid;
      if (flux?.length !== 25*cols*rows || !flux.every(Number.isFinite)) throw new Error("Invalid radiation result");
      const data = Array.from({ length: cols*rows }, (_, i) => {
        const energy = fluxRow(flux, i);
        const UTCI = fit?.(energy.MRT) ?? null;
        const stress = UTCI === null ? (fit ? "MRT 与气温之差超出范围" : "水汽压超过 5 kPa") : stressLabels[stressClass(UTCI)];
        return {
          x: probes[6*i], y: probes[6*i+1], z: probes[6*i+2], SVF: factors[8*i], GVI: factors[8*i+5],
          UTCI, stress, airC, wind10, rh, vapourKpa: pressure, ...energy, ...forcing,
        };
      });
      const metric = p.Metric as "MRT" | "UTCI" | "Shortwave" | "Longwave" | "Reflected";
      const values = data.map(row => row[metric]);
      if (values.every(v => v === null)) throw new Error("没有有效 UTCI 探针，MRT 减气温应在 −30 至 70 °C 之间");
      await publishGrid(host, grid, metric, metric === "MRT" || metric === "UTCI" ? "°C" : "W/m²", values);
      report?.({ rows: data }, calibration);
      host.log("result", "RadiantComfort · " + metric + " · " + data.length + " probes");
    } catch (error) { host.log("error", String(error)); }
    return true;
  },
};
