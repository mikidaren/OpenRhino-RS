import { officialCommands } from "./commandNames";
import { commands } from "./commands/acousticsOdeon";
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, HeatmapMetadata, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";
import { colormapTurbo, colormapViridis } from "./structuralKarambaPlugin";

export const ACOUSTICS_ODEON_PLUGIN_ID = "acoustics-odeon";

export const ACOUSTICS_ODEON_NODE_KINDS = [
  "math.sabine_eyring_rt60",
  "math.auditorium_raytrace",
  "solid.concert_hall_shell",
  "solid.acoustic_canopy_array",
] as const;

export const ACOUSTICS_ODEON_COMMANDS = officialCommands.acousticsOdeon;

export const acousticsOdeonManifest: PluginManifest = {
  id: ACOUSTICS_ODEON_PLUGIN_ID,
  name: "Architectural Acoustics & Auditorium Raytracing (ODEON / ISO 3382)",
  version: "1.0.0",
  author: "TOMO3D Research",
  kind: "official",
  description:
    "Room-acoustic prediction for concert halls and auditoria: Sabine/Eyring reverberation, " +
    "deterministic image-source raytracing with C80 clarity and STI estimates, acoustic shells, " +
    "and suspended canopy reflector arrays with coverage heatmaps.",
  nodes: [...ACOUSTICS_ODEON_NODE_KINDS],
  commands: [...ACOUSTICS_ODEON_COMMANDS],
  citations: [
    {
      label: "ISO 3382-1:2009 Acoustics — Measurement of room acoustic parameters (ISO TC 43/SC 2, 2009)",
    },
    {
      label: "Image method for efficiently simulating small-room acoustics (J. B. Allen & D. A. Berkley, 1979)",
    },
    {
      label: "Reverberation Time in Dead Rooms (C. F. Eyring, 1930)",
    },
  ],
};

export interface SabineRt60Options {
  volumeM3?: number;
  surfaceAreaM2?: number;
  meanAbsorption?: number;
  audienceCount?: number;
  hallTypeCode?: number;
}

export interface SabineRt60Result {
  rt60SabineS: number;
  rt60EyringS: number;
  bandRt60S: number[];
  optimalDeviationS: number;
  iso3382Compliant: boolean;
}

export interface AuditoriumRaytraceOptions {
  length?: number;
  width?: number;
  height?: number;
  cols?: number;
  rows?: number;
  canopyTiltDeg?: number;
}

export interface AuditoriumRaytraceResult {
  clarityC80Db: number[];
  meanC80Db: number;
  meanSti: number;
  earlyEnergyRatio: number;
  heatmapMesh: TriMeshData;
  heatmapMeta: HeatmapMetadata;
  rayCurves: CurveData[];
}

export interface ConcertHallOptions {
  length?: number;
  width?: number;
  height?: number;
  rakeDeg?: number;
  canopyPanels?: number;
  canopyTiltDeg?: number;
}

export interface ConcertHallResult {
  mesh: TriMeshData;
  heatmapMesh: TriMeshData;
  rayCurves: CurveData[];
  rt60EyringS: number;
  meanC80Db: number;
  meanSti: number;
  seatCount: number;
}

export interface AcousticCanopyOptions {
  spanX?: number;
  spanY?: number;
  mountHeight?: number;
  panelRows?: number;
  panelCols?: number;
  targetFocusY?: number;
}

export interface AcousticCanopyResult {
  mesh: TriMeshData;
  heatmapMesh: TriMeshData;
  rayCurves: CurveData[];
  coverageUniformity: number;
  meanGainDb: number;
}

const SPEED_OF_SOUND_MPS = 343;
export const OCTAVE_BANDS_HZ = [125, 250, 500, 1000, 2000, 4000] as const;
const OCTAVE_MULTIPLIERS = [0.78, 0.88, 1.0, 1.06, 1.12, 1.18] as const;
const AIR_ABSORPTION_M = [0.0001, 0.0003, 0.0008, 0.0018, 0.0045, 0.011] as const;
const HALL_RT_TARGETS: ReadonlyArray<readonly [number, number]> = [
  [1.8, 2.1],
  [1.3, 1.6],
  [0.7, 1.0],
];

const clamp = (value: number, min: number, max: number): number => Math.min(max, Math.max(min, value));
const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
const toDb = (ratio: number): number => 10 * Math.log10(Math.max(1e-9, ratio));

const hexRgb = (hex: string): [number, number, number] => {
  const value = hex.replace("#", "");
  return [
    parseInt(value.slice(0, 2), 16),
    parseInt(value.slice(2, 4), 16),
    parseInt(value.slice(4, 6), 16),
  ];
};

const namedBox = (
  name: string,
  layer: string,
  color: string,
  width: number,
  depth: number,
  height: number,
  center: Vec3,
): TriMeshData => {
  const mesh = makeBox(width, depth, height, center);
  mesh.name = name;
  mesh.layer = layer;
  mesh.color = hexRgb(color);
  return mesh;
};

const linspace = (start: number, end: number, count: number): number[] => {
  if (count <= 1) return [(start + end) / 2];
  const values: number[] = [];
  for (let i = 0; i < count; i += 1) values.push(lerp(start, end, i / (count - 1)));
  return values;
};

const mean = (values: readonly number[]): number =>
  values.length === 0 ? 0 : values.reduce((sum, value) => sum + value, 0) / values.length;

const buildHeatmapGrid = (
  name: string,
  xs: readonly number[],
  ys: readonly number[],
  z: number,
  values: readonly number[],
  palette: "viridis" | "turbo",
  title: string,
): { mesh: TriMeshData; meta: HeatmapMetadata } => {
  const mesh = emptyMeshData(name);
  const cols = xs.length;
  const rows = ys.length;
  const colorize = palette === "viridis" ? colormapViridis : colormapTurbo;
  const minValue = Math.min(...values);
  const maxValue = Math.max(...values);
  const span = Math.max(1e-6, maxValue - minValue);
  const vertexColors: [number, number, number][] = [];
  for (let row = 0; row < rows; row += 1) {
    for (let col = 0; col < cols; col += 1) {
      mesh.positions.push([xs[col], ys[row], z]);
      mesh.normals.push([0, 0, 1]);
      vertexColors.push(colorize((values[row * cols + col] - minValue) / span));
    }
  }
  for (let row = 0; row < rows - 1; row += 1) {
    for (let col = 0; col < cols - 1; col += 1) {
      const a = row * cols + col;
      const b = a + 1;
      const c = a + cols;
      const d = c + 1;
      mesh.indices.push(a, c, b, b, c, d);
    }
  }
  mesh.vertexColors = vertexColors;
  mesh.heatmapMeta = { title, unit: "dB", minValue, maxValue, palette };
  const meta: HeatmapMetadata = { title, unit: "dB", minValue, maxValue, palette };
  return { mesh, meta };
};

const makeRayCurve = (name: string, points: Vec3[]): CurveData => {
  const curve = emptyCurveData();
  curve.name = name;
  curve.points = points;
  return curve;
};

const reflectionPoint = (
  plane: "ceiling" | "left" | "right",
  source: Vec3,
  receiver: Vec3,
  width: number,
  height: number,
): Vec3 => {
  const { x: sx, y: sy, z: sz } = source;
  const { x: rx, y: ry, z: rz } = receiver;
  if (plane === "ceiling") {
    const imageZ = 2 * height - sz;
    const t = (height - imageZ) / (rz - imageZ);
    return { x: sx + t * (rx - sx), y: sy + t * (ry - sy), z: height };
  }
  const wallY = plane === "left" ? -width / 2 : width / 2;
  const imageY = 2 * wallY - sy;
  const t = (wallY - imageY) / (ry - imageY);
  return { x: sx + t * (rx - sx), y: wallY, z: sz + t * (rz - sz) };
};

export function computeSabineEyringRt60(opts: SabineRt60Options = {}): SabineRt60Result {
  const volumeM3 = positiveOr(opts.volumeM3 ?? 15000, 15000);
  const surfaceAreaM2 = positiveOr(opts.surfaceAreaM2 ?? 4200, 4200);
  const meanAbsorption = clamp(finiteOr(opts.meanAbsorption ?? 0.22, 0.22), 0.01, 0.99);
  const audienceCount = clampInt(opts.audienceCount ?? 1200, 0, 10000);
  const hallTypeCode = clampInt(opts.hallTypeCode ?? 0, 0, 2);

  const aAud = audienceCount * 0.48;
  const aSabine = Math.max(1, surfaceAreaM2 * meanAbsorption + aAud);
  const alphaEff = clamp(aSabine / surfaceAreaM2, 0.02, 0.95);
  const rt60SabineS = (0.161 * volumeM3) / aSabine;
  const rt60EyringS = (0.161 * volumeM3) / (-surfaceAreaM2 * Math.log(1 - alphaEff));

  const bandRt60S = OCTAVE_BANDS_HZ.map((_, band) => {
    const airAbsorption = 4 * AIR_ABSORPTION_M[band] * volumeM3;
    return (0.161 * volumeM3 * OCTAVE_MULTIPLIERS[band]) / (aSabine + airAbsorption);
  });

  const target = HALL_RT_TARGETS[hallTypeCode] ?? HALL_RT_TARGETS[0];
  const optimalRt60S = (target[0] + target[1]) / 2;
  const optimalDeviationS = Math.abs(rt60EyringS - optimalRt60S);
  const iso3382Compliant = rt60EyringS >= target[0] - 0.05 && rt60EyringS <= target[1] + 0.05;

  return { rt60SabineS, rt60EyringS, bandRt60S, optimalDeviationS, iso3382Compliant };
}

export function computeAuditoriumRaytrace(opts: AuditoriumRaytraceOptions = {}): AuditoriumRaytraceResult {
  const length = positiveOr(opts.length ?? 42, 42);
  const width = positiveOr(opts.width ?? 26, 26);
  const height = positiveOr(opts.height ?? 16, 16);
  const cols = clampInt(opts.cols ?? 14, 2, 200);
  const rows = clampInt(opts.rows ?? 10, 2, 200);
  const canopyTiltDeg = finiteOr(opts.canopyTiltDeg ?? 12, 12);
  const canopyTiltRad = (canopyTiltDeg * Math.PI) / 180;
  const absorption = 0.18;

  const source: Vec3 = { x: 4, y: 0, z: 2.2 };
  const receiverXs = linspace(8, length - 2, cols);
  const receiverYs = linspace(-width / 2 + 1.5, width / 2 - 1.5, rows);
  const receiverZ = 1.25;

  const roomVolume = length * width * height;
  const roomSurface = 2 * (length * width + length * height + width * height);
  const rt60 = computeSabineEyringRt60({
    volumeM3: roomVolume,
    surfaceAreaM2: roomSurface,
    meanAbsorption: absorption,
    audienceCount: Math.round(length * width * 0.4),
    hallTypeCode: 0,
  }).rt60EyringS;

  const c80Values: number[] = [];
  const earlyRatios: number[] = [];
  const receivers: Vec3[] = [];

  for (let row = 0; row < rows; row += 1) {
    for (let col = 0; col < cols; col += 1) {
      const rx = receiverXs[col];
      const ry = receiverYs[row];
      const rz = receiverZ;
      receivers.push({ x: rx, y: ry, z: rz });

      const dx = rx - source.x;
      const dy = ry - source.y;
      const dz = rz - source.z;
      const canopyZ = clamp(height - Math.tan(canopyTiltRad) * Math.max(0, rx - source.x), 4, height);
      const paths: Array<{ distance: number; order: number }> = [
        { distance: Math.sqrt(dx * dx + dy * dy + dz * dz), order: 0 },
        { distance: Math.sqrt(dx * dx + dy * dy + Math.pow(2 * canopyZ - source.z - rz, 2)), order: 1 },
        { distance: Math.sqrt(dx * dx + Math.pow(ry + width, 2) + dz * dz), order: 1 },
        { distance: Math.sqrt(dx * dx + Math.pow(ry - width, 2) + dz * dz), order: 1 },
        { distance: Math.sqrt(Math.pow(rx - (2 * length - source.x), 2) + dy * dy + dz * dz), order: 1 },
        {
          distance: Math.sqrt(dx * dx + Math.pow(ry + width, 2) + Math.pow(rz - (2 * height - source.z), 2)),
          order: 2,
        },
        {
          distance: Math.sqrt(dx * dx + Math.pow(ry - width, 2) + Math.pow(rz - (2 * height - source.z), 2)),
          order: 2,
        },
      ];

      let earlyEnergy = 0;
      let lateEnergy = 0;
      for (const path of paths) {
        const energy = Math.pow(1 - absorption, path.order) / Math.max(1e-3, path.distance * path.distance);
        if (path.distance / SPEED_OF_SOUND_MPS <= 0.08) earlyEnergy += energy;
        else lateEnergy += energy;
      }
      const diffuseTail = (earlyEnergy + lateEnergy) * Math.exp((-6.91 * 0.08) / Math.max(0.05, rt60)) * 0.35;
      const lateTotal = lateEnergy + diffuseTail;
      c80Values.push(clamp(toDb(earlyEnergy / Math.max(1e-9, lateTotal)), -15, 30));
      earlyRatios.push(earlyEnergy / Math.max(1e-9, earlyEnergy + lateTotal));
    }
  }

  const meanC80Db = mean(c80Values);
  const meanSti = clamp(0.5 + 0.055 * meanC80Db, 0.15, 0.96);
  const earlyEnergyRatio = mean(earlyRatios);
  const { mesh: heatmapMesh, meta: heatmapMeta } = buildHeatmapGrid(
    "Auditorium C80 Heatmap",
    receiverXs,
    receiverYs,
    receiverZ,
    c80Values,
    "viridis",
    "Acoustic Clarity C80",
  );

  const rayCurves: CurveData[] = [];
  const planes: Array<"ceiling" | "left" | "right"> = ["ceiling", "left", "right"];
  for (let i = 0; i < 12; i += 1) {
    const receiver = receivers[(i * 7) % receivers.length];
    const plane = planes[i % planes.length];
    const hit = reflectionPoint(plane, source, receiver, width, height);
    rayCurves.push(makeRayCurve(`Auditorium Ray ${i + 1}`, [source, hit, receiver]));
  }

  return {
    clarityC80Db: c80Values,
    meanC80Db,
    meanSti,
    earlyEnergyRatio,
    heatmapMesh,
    heatmapMeta,
    rayCurves,
  };
}

export function generateConcertHallShell(opts: ConcertHallOptions = {}): ConcertHallResult {
  const length = positiveOr(opts.length ?? 44, 44);
  const width = positiveOr(opts.width ?? 26, 26);
  const height = positiveOr(opts.height ?? 16, 16);
  const rakeDeg = finiteOr(opts.rakeDeg ?? 10, 10);
  const canopyPanels = clampInt(opts.canopyPanels ?? 7, 1, 40);
  const canopyTiltDeg = finiteOr(opts.canopyTiltDeg ?? 12, 12);
  const rakeRad = (rakeDeg * Math.PI) / 180;

  const parts: TriMeshData[] = [];
  parts.push(namedBox("Stage", "acoustics", "#a8763e", 6, width - 2, 2.0, { x: -length / 2 + 3, y: 0, z: 1.0 }));

  const tierCount = 6;
  const tierDepth = (length - 14) / tierCount;
  const seatsPerTier = Math.max(1, Math.floor((width - 4) / 0.55));
  for (let tier = 0; tier < tierCount; tier += 1) {
    const tierX = -length / 2 + 8 + tier * tierDepth + tierDepth / 2;
    const tierZ = 0.4 + Math.tan(rakeRad) * (tier * tierDepth);
    parts.push(namedBox(`Audience Tier ${tier + 1}`, "acoustics", "#6d5a45", tierDepth - 0.4, width - 4, 0.4, { x: tierX, y: 0, z: tierZ }));
  }

  const ribCount = 10;
  for (let rib = 0; rib < ribCount; rib += 1) {
    const ribX = lerp(-length / 2 + 8, length / 2 - 3, rib / Math.max(1, ribCount - 1));
    const ribDepth = rib % 2 === 0 ? 0.65 : 0.3;
    for (const side of [-1, 1]) {
      parts.push(
        namedBox(
          `Diffuser Rib ${rib + 1}${side < 0 ? "L" : "R"}`,
          "acoustics",
          "#b08d57",
          1.4,
          ribDepth,
          height - 3,
          { x: ribX, y: side * (width / 2 - 0.5), z: height / 2 },
        ),
      );
    }
  }

  parts.push(namedBox("Rear Balcony", "acoustics", "#7a6448", 2.4, width - 4, 1.2, { x: length / 2 - 2, y: 0, z: 4.2 }));
  parts.push(namedBox("Rear Wall", "acoustics", "#8a7355", 0.8, width, height, { x: length / 2 - 0.4, y: 0, z: height / 2 }));

  for (let panel = 0; panel < canopyPanels; panel += 1) {
    const panelX = lerp(-6, length / 2 - 8, panel / Math.max(1, canopyPanels - 1));
    const panelZ = height - 1.2 - panel * 0.3;
    parts.push(namedBox(`Canopy Reflector ${panel + 1}`, "acoustics", "#d8c3a0", 3.2, width - 6, 0.15, { x: panelX, y: 0, z: panelZ }));
  }

  const mesh = mergeMeshes(parts, "Concert Hall Shell");
  mesh.layer = "acoustics";
  mesh.color = hexRgb("#8b6f47");
  const seatCount = tierCount * seatsPerTier * 8;

  const rt60 = computeSabineEyringRt60({
    volumeM3: length * width * height,
    surfaceAreaM2: 2 * (length * width + length * height + width * height),
    meanAbsorption: 0.2,
    audienceCount: seatCount,
    hallTypeCode: 0,
  });
  const raytrace = computeAuditoriumRaytrace({ length, width, height, canopyTiltDeg });

  const heatmapMesh = raytrace.heatmapMesh;
  heatmapMesh.positions = heatmapMesh.positions.map((point) => {
    const slope = Math.tan(rakeRad) * Math.max(0, point[0]);
    return [point[0] - length / 2, point[1], point[2] + 0.2 + slope];
  });
  heatmapMesh.heatmapMeta = {
    title: raytrace.heatmapMeta?.title ?? "Acoustic Clarity C80",
    unit: raytrace.heatmapMeta?.unit ?? "dB",
    minValue: raytrace.heatmapMeta?.minValue ?? Math.min(...raytrace.clarityC80Db),
    maxValue: raytrace.heatmapMeta?.maxValue ?? Math.max(...raytrace.clarityC80Db),
    palette: "viridis",
  };

  const rayCurves = raytrace.rayCurves.map((curve) => ({
    ...curve,
    points: curve.points.map((p) => ({ x: p.x - length / 2, y: p.y, z: p.z })),
  }));

  return {
    mesh,
    heatmapMesh,
    rayCurves,
    rt60EyringS: rt60.rt60EyringS,
    meanC80Db: raytrace.meanC80Db,
    meanSti: raytrace.meanSti,
    seatCount,
  };
}

export function generateAcousticCanopyArray(opts: AcousticCanopyOptions = {}): AcousticCanopyResult {
  const spanX = positiveOr(opts.spanX ?? 22, 22);
  const spanY = positiveOr(opts.spanY ?? 18, 18);
  const mountHeight = positiveOr(opts.mountHeight ?? 11.5, 11.5);
  const panelRows = clampInt(opts.panelRows ?? 5, 1, 20);
  const panelCols = clampInt(opts.panelCols ?? 4, 1, 20);
  const targetFocusY = finiteOr(opts.targetFocusY ?? 26, 26);

  interface Panel {
    x: number;
    y: number;
    z: number;
    tiltRad: number;
  }

  const panels: Panel[] = [];
  const parts: TriMeshData[] = [];
  const panelXs = linspace(-spanX / 2 + 1.5, spanX / 2 - 1.5, panelCols);
  const panelYs = linspace(-spanY / 2 + 1.2, spanY / 2 - 1.2, panelRows);

  for (let col = 0; col < panelCols; col += 1) {
    for (let row = 0; row < panelRows; row += 1) {
      const tiltDeg = ((col + row) % 2 === 0 ? 1 : -1) * (8 + (row % 3) * 2);
      const tiltRad = (tiltDeg * Math.PI) / 180;
      const panelZ = mountHeight - 0.4 - (col % 3) * 0.25;
      panels.push({ x: panelXs[col], y: panelYs[row], z: panelZ, tiltRad });
      parts.push(
        namedBox(`Reflector ${col}-${row}`, "acoustics", "#c49a5c", 2.4, 1.8, 0.12, { x: panelXs[col], y: panelYs[row], z: panelZ }),
      );
      for (const corner of [-1, 1]) {
        parts.push(
          namedBox(
            `Hanger ${col}-${row}-${corner}`,
            "acoustics",
            "#7d7d7d",
            0.08,
            0.08,
            0.7,
            { x: panelXs[col] + corner * 0.9, y: panelYs[row] + corner * 0.6, z: mountHeight - 0.35 },
          ),
        );
      }
    }
  }

  const mesh = mergeMeshes(parts, "Acoustic Canopy Array");
  mesh.layer = "acoustics";
  mesh.color = hexRgb("#c49a5c");

  const gridXs = linspace(-spanX / 2, spanX / 2, 22);
  const gridYs = linspace(-spanY / 2, spanY / 2, 18);
  const gainDb: number[] = [];
  for (let row = 0; row < gridYs.length; row += 1) {
    for (let col = 0; col < gridXs.length; col += 1) {
      const px = gridXs[col];
      const py = gridYs[row];
      let gain = 0;
      for (const panel of panels) {
        const dx = px - panel.x;
        const dy = py - panel.y;
        const dz = 1.25 - panel.z;
        const distanceSq = dx * dx + dy * dy + dz * dz;
        const directivity = Math.abs(Math.cos(panel.tiltRad)) * Math.abs(dz) / Math.sqrt(distanceSq);
        gain += (directivity / (distanceSq + 1)) * 40;
      }
      const focus = Math.exp(-Math.pow((py - (targetFocusY - spanY / 2)) / spanY, 2));
      gainDb.push(toDb(1 + gain * (0.6 + 0.4 * focus)));
    }
  }

  const meanGainDb = mean(gainDb);
  const variance = mean(gainDb.map((value) => Math.pow(value - meanGainDb, 2)));
  const coverageUniformity = clamp(1 - Math.sqrt(variance) / Math.max(1e-6, Math.abs(meanGainDb)), 0, 1);
  const { mesh: heatmapMesh, meta: heatmapMeta } = buildHeatmapGrid(
    "Canopy Gain Heatmap",
    gridXs,
    gridYs,
    1.25,
    gainDb,
    "turbo",
    "Canopy Acoustic Gain",
  );
  heatmapMesh.heatmapMeta = { ...heatmapMeta, palette: "turbo" };

  const rayCurves: CurveData[] = [];
  const source: Vec3 = { x: 0, y: 0, z: 1.2 };
  for (let i = 0; i < 12; i += 1) {
    const panel = panels[(i * 5) % panels.length];
    const hit: Vec3 = { x: panel.x, y: panel.y, z: panel.z };
    const receiver: Vec3 = { x: gridXs[(i * 3) % gridXs.length], y: gridYs[(i * 5) % gridYs.length], z: 1.25 };
    rayCurves.push(makeRayCurve(`Canopy Ray ${i + 1}`, [source, hit, receiver]));
  }

  return { mesh, heatmapMesh, rayCurves, coverageUniformity, meanGainDb };
}

export const acousticsOdeonPlugin: Tomo3DPlugin = {
  manifest: acousticsOdeonManifest, commands,
  selfCheck() {
    const actual = computeSabineEyringRt60({ volumeM3: 1000, surfaceAreaM2: 500, meanAbsorption: 0.2, audienceCount: 0 });
    const error = Math.abs(actual.rt60SabineS - 1.61);
    if (error > 1e-10) throw new Error("Sabine Δ = " + error + " s");
    return "Sabine · Δ " + error.toExponential(2) + " s";
  },
};
export default acousticsOdeonPlugin;
