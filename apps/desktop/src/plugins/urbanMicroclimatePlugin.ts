import { officialCommands } from "./commandNames";
import { commands } from "./commands/urbanMicroclimate";
/*
 * Urban Microclimate & Solar plug-in — pure TypeScript (Wave Q-26B1).
 *
 * Browser port of the Rust `microclimate_v9` engine (Ladybug / Tregenza):
 * 145-patch Tregenza sky dome integrated over 12 months of solar positions,
 * annual solar-radiation and pedestrian-wind grid heatmaps (obstacle AABBs),
 * a Broede-inspired UTCI comfort approximation, a solar-optimized stepped
 * courtyard block generator, and potential-flow wind streamline ribbons.
 * Azimuths are degrees clockwise from north (+Y), +X east; `windDirDeg` is
 * the azimuth toward which the wind blows (90 deg = +X).
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";

/* ===================================================================== */
/* Small helpers                                                          */
/* ===================================================================== */

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
function clampFinite(v: number, lo: number, hi: number, fallback: number): number {
  return clamp(finiteOr(v, fallback), lo, hi);
}
function sanitizeLatitude(latDeg: number): number {
  return clampFinite(latDeg, -66.5, 66.5, 39.9);
}
function compassToXy(dirDeg: number): [number, number] {
  const rad = (finiteOr(dirDeg, 315) * Math.PI) / 180;
  return [Math.sin(rad), Math.cos(rad)];
}

/* ===================================================================== */
/* Colormaps (5-stop smooth linear interpolation, Rust stops verbatim)    */
/* ===================================================================== */

type Rgb = [number, number, number];
type Stop = readonly [number, Rgb];
const TURBO_STOPS: readonly Stop[] = [
  [0.0, [48, 18, 59]],
  [0.25, [40, 188, 235]],
  [0.5, [164, 252, 60]],
  [0.75, [251, 126, 33]],
  [1.0, [122, 4, 3]],
];
const VIRIDIS_STOPS: readonly Stop[] = [
  [0.0, [68, 1, 84]],
  [0.25, [59, 82, 139]],
  [0.5, [33, 145, 140]],
  [0.75, [94, 201, 98]],
  [1.0, [253, 231, 37]],
];

function sampleRamp(t: number, stops: readonly Stop[]): Rgb {
  const x = Number.isFinite(t) ? clamp(t, 0, 1) : 0;
  for (let i = 1; i < stops.length; i += 1) {
    const [t1, c1] = stops[i] as Stop;
    if (x <= t1) {
      const [t0, c0] = stops[i - 1] as Stop;
      const span = t1 - t0;
      const f = span > 0 ? (x - t0) / span : 0;
      return [
        Math.round(c0[0] + (c1[0] - c0[0]) * f),
        Math.round(c0[1] + (c1[1] - c0[1]) * f),
        Math.round(c0[2] + (c1[2] - c0[2]) * f),
      ];
    }
  }
  return [...(stops[stops.length - 1] as Stop)[1]] as Rgb;
}

/** Turbo ramp (dark purple → blue → green → orange → dark red). */
export function colormapTurbo(t: number): Rgb {
  return sampleRamp(t, TURBO_STOPS);
}

/** Viridis ramp (dark purple → blue → teal → green → yellow). */
export function colormapViridis(t: number): Rgb {
  return sampleRamp(t, VIRIDIS_STOPS);
}

/* ===================================================================== */
/* Tregenza sky dome                                                      */
/* ===================================================================== */

export interface TregenzaSkyPatch {
  index: number;
  altitudeDeg: number;
  azimuthDeg: number;
  direction: Vec3;
  annualKwhM2: number;
}
export interface TregenzaSkyDomeReport {
  latitudeDeg: number;
  albedo: number;
  cloudCover: number;
  patches: TregenzaSkyPatch[];
  annualGhiKwhM2: number;
  annualGhi: number;
  directFraction: number;
}

const BAND_COUNTS = [30, 30, 24, 24, 18, 12, 6, 1] as const;
const BAND_ALT_CENTERS = [6, 18, 30, 42, 54, 66, 78, 90] as const;
const BAND_BOUNDS = [0, 12, 24, 36, 48, 60, 72, 84, 90] as const;

function directionFromAltAz(altitudeDeg: number, azimuthDeg: number): Vec3 {
  const alt = (altitudeDeg * Math.PI) / 180;
  const az = (azimuthDeg * Math.PI) / 180;
  return { x: Math.cos(alt) * Math.sin(az), y: Math.cos(alt) * Math.cos(az), z: Math.sin(alt) };
}

/** Solar altitude/azimuth (deg, azimuth clockwise from north). */
function solarPosition(latitudeDeg: number, dayOfYear: number, hour: number): [number, number] {
  const phi = (latitudeDeg * Math.PI) / 180;
  const decl = ((23.44 * Math.PI) / 180) * Math.sin((2 * Math.PI * (284 + dayOfYear)) / 365);
  const hourAngle = ((15 * (hour - 12)) * Math.PI) / 180;
  const sinAlt = clamp(
    Math.sin(phi) * Math.sin(decl) + Math.cos(phi) * Math.cos(decl) * Math.cos(hourAngle),
    -1,
    1,
  );
  const alt = (Math.asin(sinAlt) * 180) / Math.PI;
  const east = -Math.cos(decl) * Math.sin(hourAngle);
  const north = Math.sin(decl) * Math.cos(phi) - Math.cos(decl) * Math.cos(hourAngle) * Math.sin(phi);
  const az = ((Math.atan2(east, north) * 180) / Math.PI + 360) % 360;
  return [alt, az];
}

export function tregenzaSkyDome(
  opts: { latitude?: number; albedo?: number; cloudCover?: number } = {},
): TregenzaSkyDomeReport {
  const latitude = sanitizeLatitude(opts.latitude ?? 39.9);
  const albedo = clampFinite(opts.albedo ?? 0.2, 0, 0.9, 0.2);
  const cloud = clampFinite(opts.cloudCover ?? 0.25, 0, 1, 0.25);

  const weights = new Array<number>(145).fill(0);
  const patchDirs: Vec3[] = [];
  const diffuseWeights: number[] = [];
  BAND_COUNTS.forEach((count, band) => {
    const altCenter = BAND_ALT_CENTERS[band] as number;
    const lo = BAND_BOUNDS[band] as number;
    const hi = BAND_BOUNDS[band + 1] as number;
    const solidBand =
      band === 7
        ? 2 * Math.PI * (1 - Math.sin((lo * Math.PI) / 180))
        : 2 * Math.PI * (Math.sin((hi * Math.PI) / 180) - Math.sin((lo * Math.PI) / 180));
    const solidPatch = solidBand / count;
    for (let i = 0; i < count; i += 1) {
      const az = count === 1 ? 0 : ((i + 0.5) * 360) / count;
      patchDirs.push(
        band === 7 ? { x: 0, y: 0, z: 1 } : directionFromAltAz(altCenter, az),
      );
      diffuseWeights.push(solidPatch * Math.sin((altCenter * Math.PI) / 180));
    }
  });
  const diffuseNorm = diffuseWeights.reduce((s, w) => s + w, 0);
  const bandOffset = (band: number): number =>
    BAND_COUNTS.slice(0, band).reduce((s, c) => s + c, 0);

  const monthDays = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  const cloudAttenuation = clamp(1 - 0.72 * cloud * cloud, 0.05, 1);
  const diffuseFraction = (0.1 + 0.3 * cloud) * (1 + 0.15 * albedo);
  let dayStart = 0;
  let directTotal = 0;

  for (const days of monthDays) {
    const dayOfYear = dayStart + days * 0.5;
    dayStart += days;
    for (let hourStep = 0; hourStep < 12; hourStep += 1) {
      const hour = 6.5 + hourStep;
      const [alt, az] = solarPosition(latitude, dayOfYear, hour);
      if (alt <= 0.05) continue;
      const sinAlt = Math.max(Math.sin((alt * Math.PI) / 180), 1e-6);
      const airMass = 1 / sinAlt;
      const transmittance = Math.pow(0.7, Math.pow(airMass, 0.678));
      const directKwh = (1361 * transmittance * sinAlt * cloudAttenuation * days) / 1000;
      const diffuseKwh = (1361 * transmittance * sinAlt * diffuseFraction * days) / 1000;
      directTotal += directKwh;

      if (diffuseNorm > 0 && diffuseKwh > 0) {
        diffuseWeights.forEach((w, idx) => {
          weights[idx] = (weights[idx] as number) + (diffuseKwh * w) / diffuseNorm;
        });
      }

      const candidates: [number, number][] =
        alt >= 84
          ? [[144, 1]]
          : (() => {
              const band = Math.min(6, Math.floor(alt / 12));
              const count = BAND_COUNTS[band] as number;
              const azBin = Math.floor((az / 360) * count) % count;
              const off = bandOffset(band);
              const v: [number, number][] = [
                [off + azBin, 0.74],
                [off + ((azBin + count - 1) % count), 0.08],
                [off + ((azBin + 1) % count), 0.08],
              ];
              if (band > 0) {
                const c2 = BAND_COUNTS[band - 1] as number;
                v.push([bandOffset(band - 1) + (Math.floor((az / 360) * c2) % c2), 0.05]);
              }
              if (band < 6) {
                const c2 = BAND_COUNTS[band + 1] as number;
                v.push([bandOffset(band + 1) + (Math.floor((az / 360) * c2) % c2), 0.05]);
              }
              return v;
            })();
      const fracSum = candidates.reduce((s, c) => s + c[1], 0);
      if (fracSum > 0) {
        for (const [idx, frac] of candidates) {
          weights[idx] = (weights[idx] as number) + (directKwh * frac) / fracSum;
        }
      }
    }
  }

  const annualGhi = Math.max(0, weights.reduce((s, w) => s + w, 0));
  const patches: TregenzaSkyPatch[] = [];
  BAND_COUNTS.forEach((count, band) => {
    for (let i = 0; i < count; i += 1) {
      const index = patches.length;
      patches.push({
        index,
        altitudeDeg: BAND_ALT_CENTERS[band] as number,
        azimuthDeg: count === 1 ? 0 : ((i + 0.5) * 360) / count,
        direction: patchDirs[index] as Vec3,
        annualKwhM2: Math.max(0, weights[index] as number),
      });
    }
  });

  return {
    latitudeDeg: latitude,
    albedo,
    cloudCover: cloud,
    patches,
    annualGhiKwhM2: annualGhi,
    annualGhi,
    directFraction: annualGhi > 0 ? clamp(directTotal / annualGhi, 0, 1) : 0,
  };
}

/* ===================================================================== */
/* Obstacle AABBs, ray cast, grid heatmaps                                */
/* ===================================================================== */

interface Aabb {
  min: Vec3;
  max: Vec3;
  height: number;
  centerX: number;
  centerY: number;
  sizeX: number;
  sizeY: number;
}

function collectAabbs(obstacles: readonly TriMeshData[] | undefined): Aabb[] {
  const out: Aabb[] = [];
  for (const mesh of obstacles ?? []) {
    if (!mesh || mesh.positions.length === 0) continue;
    const min = { x: Infinity, y: Infinity, z: Infinity };
    const max = { x: -Infinity, y: -Infinity, z: -Infinity };
    for (const p of mesh.positions) {
      if (!p.every(Number.isFinite)) continue;
      min.x = Math.min(min.x, p[0]); min.y = Math.min(min.y, p[1]); min.z = Math.min(min.z, p[2]);
      max.x = Math.max(max.x, p[0]); max.y = Math.max(max.y, p[1]); max.z = Math.max(max.z, p[2]);
    }
    if (![min.x, min.y, min.z, max.x, max.y, max.z].every(Number.isFinite)) continue;
    const sizeX = max.x - min.x;
    const sizeY = max.y - min.y;
    const sizeZ = max.z - min.z;
    if (sizeX <= 1e-12 || sizeY <= 1e-12 || sizeZ <= 1e-12) continue;
    out.push({
      min, max,
      height: Math.max(0, sizeZ),
      centerX: 0.5 * (min.x + max.x),
      centerY: 0.5 * (min.y + max.y),
      sizeX, sizeY,
    });
  }
  return out;
}

function rayHitsBox(origin: Vec3, dir: Vec3, b: Aabb): boolean {
  const mins = [b.min.x, b.min.y, b.min.z];
  const maxs = [b.max.x, b.max.y, b.max.z];
  const org = [origin.x, origin.y, origin.z];
  const d = [dir.x, dir.y, dir.z];
  let tMin = -Infinity;
  let tMax = Infinity;
  for (let axis = 0; axis < 3; axis += 1) {
    const di = d[axis] as number;
    if (Math.abs(di) < 1e-12) {
      if ((org[axis] as number) < (mins[axis] as number) || (org[axis] as number) > (maxs[axis] as number)) return false;
    } else {
      const inv = 1 / di;
      let t1 = ((mins[axis] as number) - (org[axis] as number)) * inv;
      let t2 = ((maxs[axis] as number) - (org[axis] as number)) * inv;
      if (t1 > t2) [t1, t2] = [t2, t1];
      tMin = Math.max(tMin, t1);
      tMax = Math.min(tMax, t2);
      if (tMax < tMin) return false;
    }
  }
  return tMax > 1e-4 && tMax > tMin;
}

function gridShape(width: number, depth: number, cols: number, rows: number): [number, number, number, number] {
  return [positiveOr(width, 80), positiveOr(depth, 60), clampInt(cols, 1, 256), clampInt(rows, 1, 256)];
}

function valuesMinMax(values: readonly number[]): [number, number] {
  let min = Infinity;
  let max = -Infinity;
  for (const raw of values) {
    const v = finiteOr(raw, 0);
    min = Math.min(min, v);
    max = Math.max(max, v);
  }
  return Number.isFinite(min) && Number.isFinite(max) ? [min, max] : [0, 0];
}

/** Push one coloured quad (2 triangles, [0,0,1] normals) keeping colours aligned. */
function addColoredQuad(
  mesh: TriMeshData,
  a: [number, number, number], b: [number, number, number],
  c: [number, number, number], d: [number, number, number],
  color: Rgb,
): void {
  const base = mesh.positions.length;
  const verts: [number, number, number][] = [a, b, c, a, c, d];
  for (const v of verts) {
    mesh.positions.push(v);
    mesh.normals.push([0, 0, 1]);
    (mesh.vertexColors ??= []).push([...color] as Rgb);
  }
  mesh.indices.push(base, base + 1, base + 2, base + 3, base + 4, base + 5);
}

export function buildGridHeatmap(args: {
  name: string; layer: string; title: string; unit: string;
  width: number; depth: number; cols: number; rows: number;
  values: readonly (number | null)[]; turbo: boolean;
}): TriMeshData {
  const { name, layer, title, unit, width, depth, cols, rows, values, turbo } = args;
  const [minV, maxV] = valuesMinMax(values.filter((v): v is number => v !== null));
  const range = maxV - minV;
  const cellW = width / Math.max(1, cols);
  const cellD = depth / Math.max(1, rows);
  const mesh = emptyMeshData(name);
  mesh.layer = layer;
  mesh.color = turbo ? [251, 126, 33] : [33, 145, 140];
  mesh.vertexColors = [];
  for (let row = 0; row < rows; row += 1) {
    for (let col = 0; col < cols; col += 1) {
      const raw = values[row * cols + col];
      if (raw === null) continue;
      const v = finiteOr(raw ?? 0, 0);
      const norm = range > 1e-12 ? clamp((v - minV) / range, 0, 1) : 0;
      const color = turbo ? colormapTurbo(norm) : colormapViridis(norm);
      const x0 = col * cellW;
      const x1 = x0 + cellW;
      const y0 = row * cellD;
      const y1 = y0 + cellD;
      addColoredQuad(mesh, [x0, y0, 0.18], [x1, y0, 0.18], [x1, y1, 0.18], [x0, y1, 0.18], color);
    }
  }
  mesh.heatmapMeta = { title, unit, minValue: minV, maxValue: maxV, palette: turbo ? "turbo" : "viridis" };
  return mesh;
}

/* ===================================================================== */
/* Annual solar radiation grid                                            */
/* ===================================================================== */

export interface SolarRadiationGridReport {
  cols: number;
  rows: number;
  cellKwhM2: number[];
  meanKwhM2: number;
  maxKwhM2: number;
  shadedRatio: number;
  heatmapMesh: TriMeshData;
}

export function computeSolarRadiationGrid(
  opts: {
    width?: number; depth?: number; cols?: number; rows?: number;
    latitude?: number; obstacles?: TriMeshData[];
  } = {},
): SolarRadiationGridReport {
  const [width, depth, cols, rows] = gridShape(opts.width ?? 80, opts.depth ?? 60, opts.cols ?? 12, opts.rows ?? 10);
  const dome = tregenzaSkyDome({ latitude: opts.latitude ?? 39.9, albedo: 0.2, cloudCover: 0.25 });
  const unshadedGhi = dome.annualGhiKwhM2;
  const aabbs = collectAabbs(opts.obstacles);
  const sunlit = dome.patches.filter((p) => p.direction.z > 0.05 && p.annualKwhM2 > 0);
  const cellW = width / cols;
  const cellD = depth / rows;
  const cellKwhM2: number[] = [];
  for (let row = 0; row < rows; row += 1) {
    for (let col = 0; col < cols; col += 1) {
      const origin: Vec3 = { x: (col + 0.5) * cellW, y: (row + 0.5) * cellD, z: 0.1 };
      let total = 0;
      if (aabbs.length === 0) {
        total = unshadedGhi;
      } else {
        for (const patch of sunlit) {
          if (!aabbs.some((b) => rayHitsBox(origin, patch.direction, b))) total += patch.annualKwhM2;
        }
      }
      cellKwhM2.push(Math.max(0, finiteOr(total, 0)));
    }
  }
  const n = Math.max(1, cellKwhM2.length);
  const meanKwhM2 = cellKwhM2.reduce((s, v) => s + v, 0) / n;
  const [, maxKwhM2] = valuesMinMax(cellKwhM2);
  const shadedCount =
    unshadedGhi > 0 ? cellKwhM2.filter((v) => v < 0.75 * unshadedGhi).length : 0;
  return {
    cols, rows, cellKwhM2, meanKwhM2, maxKwhM2,
    shadedRatio: shadedCount / n,
    heatmapMesh: buildGridHeatmap({
      name: "Solar_Radiation_Heatmap", layer: "Microclimate::Solar",
      title: "Annual Solar Radiation", unit: "kWh/m²·yr",
      width, depth, cols, rows, values: cellKwhM2, turbo: true,
    }),
  };
}

/* ===================================================================== */
/* Urban wind canyon                                                      */
/* ===================================================================== */

export interface WindCanyonReport {
  cols: number;
  rows: number;
  windSpeedsMs: number[];
  /** One entry per grid cell, true for an exterior sample; masked speeds are display placeholders. */
  exteriorMask: boolean[];
  eligibleCells: number;
  excludedCells: number;
  qualifyingCells: number;
  meanSpeedMs: number | null;
  venturiPeakMs: number | null;
  comfortRatio: number | null;
  heatmapMesh: TriMeshData;
}

export function computeWindCanyon(
  opts: {
    width?: number; depth?: number; cols?: number; rows?: number;
    windSpeed?: number; windDirDeg?: number; obstacles?: TriMeshData[];
  } = {},
): WindCanyonReport {
  const [width, depth, cols, rows] = gridShape(opts.width ?? 80, opts.depth ?? 60, opts.cols ?? 12, opts.rows ?? 10);
  const freestream = Math.max(0, finiteOr(opts.windSpeed ?? 4.5, 4.5));
  const [ux, uy] = compassToXy(opts.windDirDeg ?? 315);
  const px = -uy;
  const py = ux;
  const aabbs = collectAabbs(opts.obstacles);

  const venturis: { midX: number; midY: number; radius: number; boost: number }[] = [];
  for (let i = 0; i < aabbs.length; i += 1) {
    for (let j = i + 1; j < aabbs.length; j += 1) {
      const a = aabbs[i] as Aabb;
      const b = aabbs[j] as Aabb;
      const href = Math.min(a.height, b.height);
      if (href <= 0.1) continue;
      const dx = Math.max(Math.max(a.min.x - b.max.x, b.min.x - a.max.x), 0);
      const dy = Math.max(Math.max(a.min.y - b.max.y, b.min.y - a.max.y), 0);
      const gap = Math.hypot(dx, dy);
      if (gap >= 1.2 * href) continue;
      const sepX = b.centerX - a.centerX;
      const sepY = b.centerY - a.centerY;
      const lateralSep = Math.abs(sepX * px + sepY * py);
      const alongSep = Math.abs(sepX * ux + sepY * uy);
      if (lateralSep < 0.5 * alongSep) continue;
      const closeness = clamp(1 - gap / (1.2 * href), 0, 1);
      const hw = href / Math.max(1, gap);
      const boost = clamp(1.15 + 0.4 * closeness * (0.5 + 0.5 * (hw / (hw + 1))), 1.15, 1.55);
      venturis.push({ midX: 0.5 * (a.centerX + b.centerX), midY: 0.5 * (a.centerY + b.centerY), radius: 0.75 * href + gap, boost });
    }
  }

  const cellW = width / cols;
  const cellD = depth / rows;
  const windSpeedsMs: number[] = [];
  const exteriorMask: boolean[] = [];
  let eligibleCells = 0;
  let qualifyingCells = 0;
  let speedSum = 0;
  let speedPeak = 0;
  for (let row = 0; row < rows; row += 1) {
    for (let col = 0; col < cols; col += 1) {
      const cx = (col + 0.5) * cellW;
      const cy = (row + 0.5) * cellD;
      if (aabbs.some((b) => cx >= b.min.x && cx <= b.max.x && cy >= b.min.y && cy <= b.max.y)) {
        windSpeedsMs.push(0);
        exteriorMask.push(false);
        continue;
      }
      let speed = freestream;
      for (const b of aabbs) {
        if (b.height <= 0.1) continue;
        const rx = cx - b.centerX;
        const ry = cy - b.centerY;
        const down = rx * ux + ry * uy;
        const lateral = rx * px + ry * py;
        const halfAlong = 0.5 * (b.sizeX * Math.abs(ux) + b.sizeY * Math.abs(uy));
        const halfLat = 0.5 * (b.sizeX * Math.abs(px) + b.sizeY * Math.abs(py));
        const distDownFace = down - halfAlong;
        const wakeLen = 2.5 * b.height;
        if (distDownFace > 0 && distDownFace <= wakeLen) {
          const spread = halfLat + 0.35 * b.height * (distDownFace / wakeLen);
          if (Math.abs(lateral) <= spread) {
            const frac = clamp(distDownFace / wakeLen, 0, 1);
            const factor = 0.3 + 0.55 * frac;
            const edge = spread > 0 ? Math.abs(lateral) / spread : 0;
            speed = Math.min(speed, freestream * (factor + (1 - factor) * edge * edge * 0.5));
          }
        }
      }
      for (const v of venturis) {
        if (Math.hypot(cx - v.midX, cy - v.midY) <= v.radius) speed = Math.max(speed, freestream * v.boost);
      }
      const sample = Math.max(0, finiteOr(speed, 0));
      windSpeedsMs.push(sample);
      exteriorMask.push(true);
      eligibleCells += 1;
      speedSum += sample;
      speedPeak = Math.max(speedPeak, sample);
      if (sample <= 4.0) qualifyingCells += 1;
    }
  }

  return {
    cols, rows, windSpeedsMs, exteriorMask,
    eligibleCells, excludedCells: windSpeedsMs.length - eligibleCells, qualifyingCells,
    meanSpeedMs: eligibleCells ? speedSum / eligibleCells : null,
    venturiPeakMs: eligibleCells ? speedPeak : null,
    comfortRatio: eligibleCells ? qualifyingCells / eligibleCells : null,
    heatmapMesh: buildGridHeatmap({
      name: "Urban_Wind_Heatmap", layer: "Microclimate::Wind",
      title: eligibleCells ? "Pedestrian Wind Speed" : "Pedestrian Wind Speed (no exterior samples)", unit: "m/s",
      width, depth, cols, rows, values: windSpeedsMs, turbo: false,
    }),
  };
}

/* ===================================================================== */
/* UTCI thermal comfort (Broede-inspired approximation)                   */
/* ===================================================================== */

export interface UtciComfortReport {
  utciValues: number[];
  utciC: number[];
  meanUtci: number;
  meanUtciC: number;
  comfortableRatio: number;
}

export function computeUtciComfort(
  opts: { airTempC?: number; relHumidity?: number; windSpeeds?: number[]; radiationKwh?: number[] } = {},
): UtciComfortReport {
  const ta = clampFinite(opts.airTempC ?? 28, -60, 60, 28);
  const rh = clampFinite(opts.relHumidity ?? 55, 0, 100, 55);
  const es = 6.112 * Math.exp((17.67 * ta) / (ta + 243.5));
  const pa = (rh / 100) * es;
  const winds = opts.windSpeeds ?? [];
  const rads = opts.radiationKwh ?? [];
  const utciValues = winds.map((windRaw, i) => {
    const v = clampFinite(windRaw, 0.5, 17, 0.5);
    const rad = Math.max(0, finiteOr(rads[i] ?? 0, 0));
    const dtMrt = clamp((rad / 1200) * 14, 0, 30);
    const solarTerm = 0.32 * dtMrt * clamp(1 - 0.025 * (v - 0.5), 0.4, 1);
    const windCooling = 1.35 * Math.log(v / 0.5);
    const humidityTerm = 0.045 * (pa - 10) + 0.02 * (v - 0.5) * (pa - 12) * 0.05;
    return finiteOr(ta + solarTerm - windCooling + humidityTerm, ta);
  });
  const n = utciValues.length;
  const meanUtci = n > 0 ? utciValues.reduce((s, v) => s + v, 0) / n : 0;
  return {
    utciValues,
    utciC: [...utciValues],
    meanUtci,
    meanUtciC: meanUtci,
    comfortableRatio: n > 0 ? utciValues.filter((v) => v >= 9 && v <= 26).length / n : 0,
  };
}

/* ===================================================================== */
/* Solar-optimized courtyard block                                        */
/* ===================================================================== */

export interface SolarCourtyardResult {
  mesh: TriMeshData;
  heatmapMesh: TriMeshData;
  achievedFar: number;
  courtyardSunHours: number;
  pvYieldMwh: number;
  annualPvYieldMwh: number;
  meanSolarKwhM2: number;
}

function pushTieredWing(
  parts: TriMeshData[], x0: number, x1: number, y0: number, y1: number, height: number,
  acc: { roofArea: number; floorEquivArea: number },
): void {
  const tiers: [number, number][] = [[0.7, 0], [0.9, 1.2], [1.0, 2.4]];
  let prev = 0;
  for (const [topFrac, insetRaw] of tiers) {
    const zTop = height * topFrac;
    const tierH = Math.max(0.01, zTop - height * prev);
    const insetX = Math.min(insetRaw, (x1 - x0) * 0.25);
    const insetY = Math.min(insetRaw, (y1 - y0) * 0.25);
    const w = Math.max(0.5, x1 - insetX - (x0 + insetX));
    const d = Math.max(0.5, y1 - insetY - (y0 + insetY));
    parts.push(makeBox(w, d, tierH, { x: 0.5 * (x0 + x1), y: 0.5 * (y0 + y1), z: height * prev + tierH * 0.5 }));
    acc.floorEquivArea += (w * d * tierH) / 3.2;
    prev = topFrac;
  }
  const pw = Math.max(1, x1 - x0 - 2);
  const pd = Math.max(1, y1 - y0 - 2);
  const pcx = 0.5 * (x0 + x1);
  const pcy = 0.5 * (y0 + y1);
  parts.push(makeBox(pw, pd, 0.18, { x: pcx, y: pcy, z: height + 0.5 }));
  for (const sx of [-1, 1]) {
    for (const sy of [-1, 1]) {
      parts.push(makeBox(0.35, 0.35, 0.5, { x: pcx + sx * (pw * 0.5 - 0.4), y: pcy + sy * (pd * 0.5 - 0.4), z: height + 0.25 }));
    }
  }
  acc.roofArea += pw * pd;
}

export function generateSolarCourtyard(
  opts: {
    siteW?: number; siteD?: number; targetFar?: number;
    latitude?: number; southStepRatio?: number;
  } = {},
): SolarCourtyardResult {
  const siteW = positiveOr(opts.siteW ?? 100, 100);
  const siteD = positiveOr(opts.siteD ?? 80, 80);
  const targetFar = clampFinite(opts.targetFar ?? 2.6, 0.1, 12, 2.6);
  const latitude = sanitizeLatitude(opts.latitude ?? 39.9);
  const stepRatio = clampFinite(opts.southStepRatio ?? 0.45, 0.25, 0.85, 0.45);
  const northern = latitude >= 0;

  const t = clamp(Math.min(siteW, siteD) * 0.16, 3, 22);
  const siteArea = siteW * siteD;
  const courtW = Math.max(1, siteW - 2 * t);
  const courtD = Math.max(1, siteD - 2 * t);
  const aNorth = siteW * t;
  const aSouth = siteW * t;
  const aEast = t * Math.max(0, siteD - 2 * t);
  const aWest = aEast;
  const footprint = aNorth + aSouth + aEast + aWest;
  const aTall = northern ? aNorth : aSouth;
  const aStep = northern ? aSouth : aNorth;
  const midFactor = 0.5 * (1 + stepRatio);
  const denom = aTall + stepRatio * aStep + midFactor * (aEast + aWest);
  const avgHeightNeeded = (targetFar * siteArea * 3.2) / Math.max(1, footprint);
  const tallH = denom > 0 ? clamp((avgHeightNeeded * footprint) / denom, 6, 90) : 18;
  const stepH = tallH * stepRatio;
  const midH = tallH * midFactor;
  const northH = northern ? tallH : stepH;
  const southH = northern ? stepH : tallH;

  const parts: TriMeshData[] = [];
  const acc = { roofArea: 0, floorEquivArea: 0 };
  pushTieredWing(parts, 0, siteW, siteD - t, siteD, northH, acc);
  pushTieredWing(parts, 0, siteW, 0, t, southH, acc);
  pushTieredWing(parts, siteW - t, siteW, t, siteD - t, midH, acc);
  pushTieredWing(parts, 0, t, t, siteD - t, midH, acc);

  const achievedFar = acc.floorEquivArea / Math.max(1, siteArea);
  const ground = makeBox(courtW, courtD, 0.1, { x: siteW * 0.5, y: siteD * 0.5, z: -0.05 });
  const mesh = mergeMeshes([...parts, ground], "SolarCourtyardBlock");
  mesh.layer = "Microclimate::Courtyard";

  const grid = computeSolarRadiationGrid({ width: siteW, depth: siteD, cols: 12, rows: 10, latitude, obstacles: parts });
  const unshaded = Math.max(1, tregenzaSkyDome({ latitude }).annualGhiKwhM2);
  const cellW = siteW / grid.cols;
  const cellD = siteD / grid.rows;
  let courtSum = 0;
  let courtCount = 0;
  for (let row = 0; row < grid.rows; row += 1) {
    for (let col = 0; col < grid.cols; col += 1) {
      const cx = (col + 0.5) * cellW;
      const cy = (row + 0.5) * cellD;
      if (cx >= t && cx <= siteW - t && cy >= t && cy <= siteD - t) {
        courtSum += grid.cellKwhM2[row * grid.cols + col] as number;
        courtCount += 1;
      }
    }
  }
  const courtMean = courtCount > 0 ? courtSum / courtCount : grid.meanKwhM2;
  const courtyardSunHours = Math.max(0, clamp(courtMean / unshaded, 0, 1) * 4380 * 0.68);
  const pvYieldMwh = Math.max(0, (acc.roofArea * unshaded * 0.9 * 0.18) / 1000);

  return {
    mesh,
    heatmapMesh: grid.heatmapMesh,
    achievedFar,
    courtyardSunHours,
    pvYieldMwh,
    annualPvYieldMwh: pvYieldMwh,
    meanSolarKwhM2: grid.meanKwhM2,
  };
}

/* ===================================================================== */
/* Wind streamline ribbons (potential-flow doublet + RK2)                 */
/* ===================================================================== */

export interface WindStreamlinesResult {
  mesh: TriMeshData;
  curves: CurveData[];
}

export function generateWindStreamlines(
  opts: {
    width?: number; depth?: number; windDirDeg?: number;
    windSpeed?: number; ribbonCount?: number; obstacles?: TriMeshData[];
  } = {},
): WindStreamlinesResult {
  const width = positiveOr(opts.width ?? 80, 80);
  const depth = positiveOr(opts.depth ?? 60, 60);
  const freestream = Math.max(0, finiteOr(opts.windSpeed ?? 4.5, 4.5));
  const count = clampInt(opts.ribbonCount ?? 9, 3, 24);
  const [ux, uy] = compassToXy(opts.windDirDeg ?? 315);
  const px = -uy;
  const py = ux;
  const cylinders = collectAabbs(opts.obstacles).map((b) => ({
    cx: b.centerX,
    cy: b.centerY,
    radius: Math.max(0.5, 0.5 * Math.hypot(b.sizeX, b.sizeY)),
  }));

  const velocity = (x: number, y: number): [number, number, number] => {
    let ox = freestream * ux;
    let oy = freestream * uy;
    for (const c of cylinders) {
      const rx = x - c.cx;
      const ry = y - c.cy;
      const r2 = Math.max(c.radius * c.radius, rx * rx + ry * ry);
      const a2 = c.radius * c.radius;
      const dot = freestream * (ux * rx + uy * ry);
      ox += (2 * a2 * dot * rx) / (r2 * r2) - (freestream * ux * a2) / r2;
      oy += (2 * a2 * dot * ry) / (r2 * r2) - (freestream * uy * a2) / r2;
    }
    return [ox, oy, Math.hypot(ox, oy)];
  };

  const stepLen = clamp(Math.max(width, depth) / 90, 0.4, 2);
  const margin = 4;
  const ocx = width * 0.5;
  const ocy = depth * 0.5;
  const hp = (width * Math.abs(px) * 0.5 + depth * Math.abs(py) * 0.5);

  const curves: CurveData[] = [];
  const curveSpeeds: number[][] = [];
  let globalMaxSpeed = Math.max(0, freestream);

  for (let i = 0; i < count; i += 1) {
    const frac = count === 1 ? 0.5 : i / (count - 1);
    const offset = (frac - 0.5) * 2 * hp * 0.85;
    const baseX = ocx + px * offset;
    const baseY = ocy + py * offset;
    let sMin = -Infinity;
    let sMax = Infinity;
    let ok = true;
    const axes: [number, number, number, number][] = [
      [baseX, ux, -margin, width + margin],
      [baseY, uy, -margin, depth + margin],
    ];
    for (const [base, u, lo, hi] of axes) {
      if (Math.abs(u) < 1e-12) {
        if (base < lo || base > hi) ok = false;
      } else {
        let s1 = (lo - base) / u;
        let s2 = (hi - base) / u;
        if (s1 > s2) [s1, s2] = [s2, s1];
        sMin = Math.max(sMin, s1);
        sMax = Math.min(sMax, s2);
      }
    }
    if (!ok || sMax <= sMin || !Number.isFinite(sMin) || !Number.isFinite(sMax)) continue;

    const points: Vec3[] = [];
    const speeds: number[] = [];
    let x = baseX + ux * sMin;
    let y = baseY + uy * sMin;
    const maxSteps = Math.min(600, Math.floor((sMax - sMin) / stepLen) + 4);
    for (let step = 0; step <= maxSteps; step += 1) {
      const [vx, vy, speed] = velocity(x, y);
      const sp = speed > 1e-9 ? speed : freestream;
      const dx = sp > 1e-9 ? vx / sp : ux;
      const dy = sp > 1e-9 ? vy / sp : uy;
      if (speed > globalMaxSpeed) globalMaxSpeed = speed;
      points.push({ x, y, z: 2.5 });
      speeds.push(speed);
      const [mvx, mvy, mspeed] = velocity(x + dx * stepLen * 0.5, y + dy * stepLen * 0.5);
      let mdx = ux;
      let mdy = uy;
      if (mspeed > 1e-9 && freestream > 0) { mdx = mvx / mspeed; mdy = mvy / mspeed; }
      else if (freestream > 0) { mdx = dx; mdy = dy; }
      x += mdx * stepLen;
      y += mdy * stepLen;
      for (const c of cylinders) {
        const rx = x - c.cx;
        const ry = y - c.cy;
        const r = Math.hypot(rx, ry);
        if (r < c.radius && r > 1e-9) { x = c.cx + (rx / r) * c.radius; y = c.cy + (ry / r) * c.radius; }
        else if (r <= 1e-9) { x = c.cx - ux * c.radius; y = c.cy - uy * c.radius; }
      }
      if (x < -margin - stepLen || x > width + margin + stepLen || y < -margin - stepLen || y > depth + margin + stepLen) break;
    }
    if (points.length >= 2) {
      const curve = emptyCurveData();
      curve.name = `Wind Streamline ${curves.length + 1}`;
      curve.layer = "Microclimate::Wind";
      curve.kind = "Polyline";
      curve.closed = false;
      curve.points = points;
      curves.push(curve);
      curveSpeeds.push(speeds);
    }
  }

  const normDenominator = Math.max(globalMaxSpeed * 1.05, freestream * 1.5, 1e-9);
  const mesh = emptyMeshData("WindStreamlineRibbons");
  mesh.layer = "Microclimate::Wind";
  mesh.color = [33, 145, 140];
  mesh.vertexColors = [];
  curves.forEach((curve, ci) => {
    const speeds = curveSpeeds[ci] as number[];
    for (let i = 0; i + 1 < curve.points.length; i += 1) {
      const a = curve.points[i] as Vec3;
      const b = curve.points[i + 1] as Vec3;
      const segX = b.x - a.x;
      const segY = b.y - a.y;
      const len = Math.hypot(segX, segY);
      if (len < 1e-9) continue;
      const nx = -segY / len;
      const ny = segX / len;
      const half = 0.18;
      const sp = finiteOr(speeds[i] ?? freestream, freestream);
      const color = colormapViridis(clamp(sp / normDenominator, 0, 1));
      addColoredQuad(
        mesh,
        [a.x + nx * half, a.y + ny * half, 2.5],
        [a.x - nx * half, a.y - ny * half, 2.5],
        [b.x - nx * half, b.y - ny * half, 2.5],
        [b.x + nx * half, b.y + ny * half, 2.5],
        color,
      );
    }
  });
  mesh.heatmapMeta = {
    title: "Wind Streamline Velocity",
    unit: "m/s",
    minValue: 0,
    maxValue: globalMaxSpeed,
    palette: "viridis",
  };
  return { mesh, curves };
}

/* ===================================================================== */
/* Plug-in manifest                                                       */
/* ===================================================================== */

export const URBAN_MICROCLIMATE_PLUGIN_ID = "urban-microclimate";
export const URBAN_MICROCLIMATE_NODE_KINDS = [
  "math.tregenza_sky_dome",
  "math.solar_radiation_grid",
  "math.wind_canyon",
  "math.utci_comfort",
  "solid.solar_courtyard",
  "solid.wind_streamlines",
] as const;

/** TS manifest plus the Rust manifest's extra identity fields at runtime. */
export type UrbanMicroclimateManifest = PluginManifest & {
  referenceUrl: string;
  nodeKinds: string[];
  enabledByDefault: boolean;
};

export const URBAN_MICROCLIMATE_MANIFEST: UrbanMicroclimateManifest = {
  id: URBAN_MICROCLIMATE_PLUGIN_ID,
  solverBackend: "hybrid",
  name: "Urban Microclimate & Solar",
  version: "1.0.0",
  author: "TOMO3D Environmental Lab (Ladybug / Tregenza)",
  description:
    "145-patch Tregenza sky dome, annual solar radiation, urban wind canyon, UTCI thermal comfort, and solar-envelope courtyard synthesis.",
  kind: "official",
  commands: [...officialCommands.urbanMicroclimate],
  nodes: [...URBAN_MICROCLIMATE_NODE_KINDS],
  nodeKinds: [...URBAN_MICROCLIMATE_NODE_KINDS],
  referenceUrl: "https://www.ladybug.tools/",
  homepage: "https://www.ladybug.tools/",
  enabledByDefault: true,
  citations: [
    {
      label: "Ladybug Tools — Tregenza sky dome and annual solar radiation analysis.",
      url: "https://www.ladybug.tools/",
    },
    {
      label: "Bröde, P. et al. (2012). Deriving the operational procedure for the Universal Thermal Climate Index (UTCI).",
      doi: "10.1007/s00484-011-0454-1",
      url: "https://doi.org/10.1007/s00484-011-0454-1",
    },
  ],
};

export const urbanMicroclimateManifest = URBAN_MICROCLIMATE_MANIFEST;

export const urbanMicroclimatePlugin: Tomo3DPlugin = { manifest: URBAN_MICROCLIMATE_MANIFEST, commands,
  selfCheck: async () => (await import("./canyonCheck")).canyonCheck(),
};

export default urbanMicroclimatePlugin;
