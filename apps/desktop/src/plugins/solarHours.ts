import { position, seasonDate, type Solar } from "../render/solar";
import type { ParameterSchema, ParameterValues, PluginCommand } from "./sdk";
import { factorFields, publishGrid, solveGrid } from "./viewFactors";

export const solarFields: ParameterSchema = {
  ...factorFields,
  Metric: { type: "string", choices: ["SolarHours", "Direct", "Diffuse", "Direct+Diffuse"], default: "SolarHours" },
  Period: { type: "string", label: "日期 / 大寒 / 冬至 / 全年", choices: ["Date", "GreatCold", "WinterSolstice", "Year"], default: "Date" },
  Date: { type: "string", label: "YYYY-MM-DD（留空沿用场景）" },
  Latitude: { type: "number", min: -90, max: 90 },
  Longitude: { type: "number", min: -180, max: 180 },
  UTC: { type: "number", min: -12, max: 14 },
  North: { type: "number", label: "北向顺时针角度" },
  StepsPerHour: { type: "number", default: 4, min: 1, max: 60 },
  DNI: { type: "number", default: 800, min: 0 },
  DHI: { type: "number", default: 120, min: 0 },
  Hourly: { type: "string", label: "逐时 JSON [[DNI,DHI],…]" },
  AnnualOutput: { type: "string", default: "Year", choices: ["Year", "Day", "Hour"] },
  Threshold: { type: "number", label: "评估期累计日照阈值 (h)", default: 2, min: 0 },
};

export function resolveSite(p: ParameterValues, scene?: Solar) {
  const site = {
    latitude: Number(p.Latitude ?? scene?.latitude ?? 39.9),
    longitude: Number(p.Longitude ?? scene?.longitude ?? 116.4),
    utc: Number(p.UTC ?? scene?.utc ?? 8),
    north: Number(p.North ?? scene?.north ?? 0),
  };
  const date = String(p.Date ?? scene?.date ?? "2026-12-21");
  if (!/^[1-9]\d{3}-\d\d-\d\d$/.test(date) || !Number.isFinite(Date.parse(date))
    || new Date(date).toISOString().slice(0, 10) !== date) throw new Error("无效日期 YYYY-MM-DD");
  return { site, date };
}

export function solarSchedule(p: ParameterValues, scene?: Solar) {
  const { site, date } = resolveSite(p, scene);
  const year = Number(date.slice(0, 4)), annual = p.Period === "Year";
  // Great Cold occurs at apparent longitude 300° following the previous March equinox.
  const first = annual ? year + "-01-01" : p.Period === "GreatCold" ? seasonDate(year - 1, 300 / 90, site.utc)
    : p.Period === "WinterSolstice" ? seasonDate(year, 3, site.utc) : date;
  const hours = annual ? (Date.UTC(year + 1, 0) - Date.parse(first)) / 3600000 : 24;
  const groupHours = !annual || p.AnnualOutput === "Hour" ? 1 : p.AnnualOutput === "Day" ? 24 : hours;
  const stepsPerHour = Number(p.StepsPerHour);
  if (!Number.isInteger(stepsPerHour)) throw new Error("StepsPerHour 必须是整数");
  const groups = hours / groupHours;
  if (groups * Number(p.Rows) * Number(p.Cols) > 250000) throw new Error("超过 25 万行，请缩小网格或按日、年汇总");
  const hourly = p.Hourly ? JSON.parse(String(p.Hourly)) : Array(hours).fill([p.DNI, p.DHI]);
  if (!Array.isArray(hourly) || hourly.length !== hours || hourly.some(pair => !Array.isArray(pair)
    || pair.length !== 2 || pair.some(v => !Number.isFinite(v) || v < 0 || !Number.isFinite(Math.fround(v))))) {
    throw new Error("需 " + hours + " 组非负逐时 [DNI,DHI]");
  }
  const weather = new Float32Array(hours * stepsPerHour * 4);
  const diffuse = new Float64Array(groups);
  const dates = Array.from({ length: hours / 24 }, (_, i) => new Date(Date.parse(first) + i * 86400000).toISOString().slice(0, 10));
  const rad = Math.PI / 180;
  for (let h = 0; h < hours; h++) {
    const [dni, dhi] = hourly[h];
    for (let j = 0; j < stepsPerHour; j++) {
      const minutes = (h % 24 + (j + 0.5) / stepsPerHour) * 60;
      const { altitude, azimuth } = position({ ...site, date: dates[Math.floor(h / 24)], minutes });
      const r = Math.cos(altitude * rad);
      weather.set([r * Math.cos(azimuth * rad), r * Math.sin(azimuth * rad), Math.sin(altitude * rad), dni],
        (h * stepsPerHour + j) * 4);
      if (altitude > 0) diffuse[Math.floor(h / groupHours)] += dhi / (1000 * stepsPerHour);
    }
  }
  return { site, dates, diffuse, groups, schedule: { stepsPerHour, groupHours, weather } };
}

export const solarHours: PluginCommand = {
  fields: solarFields, schema: solarFields,
  async handler({ host, parameters: p, report }) {
    try {
      const scene = host.readScene();
      const { site, dates, groups, schedule, diffuse } = solarSchedule(p, scene.sun?.site);
      const grid = await solveGrid(host, p, { schedule }, scene);
      const { solar, probes, factors, cols, rows } = grid;
      if (solar?.length !== 2 * cols * rows * groups) throw new Error("Incomplete solar series");
      const values: number[] = [], data = [];
      const metric = String(p.Metric), intervalHours = schedule.groupHours;
      let meets = 0;
      for (let i = 0; i < cols * rows; i++) {
        const SVF = factors[i * 8];
        let duration = 0, direct = 0, sky = 0;
        for (let g = 0; g < groups; g++) {
          const index = (i * groups + g) * 2;
          const sunHours = solar[index], directKwhM2 = solar[index + 1], diffuseKwhM2 = diffuse[g] * SVF;
          duration += sunHours;
          direct += directKwhM2;
          sky += diffuseKwhM2;
          data.push({ probe: i, date: dates[Math.floor(g * intervalHours / 24)], hour: g * intervalHours % 24,
            intervalHours, thresholdRate: 0, thresholdHours: Number(p.Threshold), x: probes[i*6], y: probes[i*6+1], z: probes[i*6+2], SVF, sunHours, directKwhM2, diffuseKwhM2,
            directWm2: directKwhM2 * 1000 / intervalHours, diffuseWm2: diffuseKwhM2 * 1000 / intervalHours, ...site });
        }
        if (duration + 1e-10 >= Number(p.Threshold)) meets++;
        values.push(metric === "SolarHours" ? duration : metric === "Direct" ? direct : metric === "Diffuse" ? sky : direct + sky);
      }
      const thresholdRate = meets / values.length;
      await publishGrid(host, grid, metric, metric === "SolarHours" ? "h" : "kWh/m²", values);
      for (const row of data) row.thresholdRate = thresholdRate;
      report?.({ rows: data });
      host.log("result", "SolarHours · " + dates[0] + " · ≥ " + p.Threshold + " h · " + meets + "/" + values.length);
    } catch (error) { host.log("error", String(error)); }
    return true;
  },
};
