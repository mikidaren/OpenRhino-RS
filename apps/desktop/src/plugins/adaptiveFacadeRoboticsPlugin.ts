import { officialCommands } from "./commandNames";
import { commands } from "./commands/adaptiveFacadeRobotics";
/*
 * Adaptive facade & robotic timber plugin — pure TypeScript (Wave Q-31B-Core).
 * Solar-driven adaptive shading louvers (SHGC load / cooling savings / daylight
 * autonomy), CNC finger-joint & dovetail toolpaths for robotic timber beams,
 * a kinetic origami facade with folding louvers and 3D sun rays, and a segmented
 * double-curved robotic timber pavilion of mitred cassettes. Deterministic:
 * no randomness anywhere. Facades lie in the XZ plane (x across, z up, sun on
 * the -y side); heatmaps are vertical grids just in front of the facade plane.
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, HeatmapMetadata, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";
import { colormapTurbo, colormapViridis } from "./structuralKarambaPlugin";

type Rgb = [number, number, number];
type Pt = [number, number, number];
const DEG = Math.PI / 180;
const SHGC = 0.45;

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const clamp01 = (v: number): number => clamp(finiteOr(v, 0), 0, 1);
const bx = (w: number, d: number, h: number, x: number, y: number, z: number): TriMeshData =>
  makeBox(w, d, h, { x, y, z });

function curve(name: string, layer: string, color: Rgb, points: Vec3[], closed = false): CurveData {
  const c = emptyCurveData();
  c.name = name; c.layer = layer; c.color = [...color] as Rgb;
  c.closed = closed; c.points = points;
  return c;
}

/** Push one flat quad; when `color` is given it is pushed per-vertex (heatmap-safe). */
function pushQuad(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt, color?: Rgb): void {
  const base = mesh.positions.length;
  const u: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
  const v: Pt = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
  const nx = u[1] * v[2] - u[2] * v[1], ny = u[2] * v[0] - u[0] * v[2], nz = u[0] * v[1] - u[1] * v[0];
  const nl = Math.hypot(nx, ny, nz) || 1;
  for (const p of [a, b, c, d]) {
    mesh.positions.push([p[0], p[1], p[2]]);
    mesh.normals.push([nx / nl, ny / nl, nz / nl]);
    if (color) (mesh.vertexColors ??= []).push([color[0], color[1], color[2]]);
  }
  mesh.indices.push(base, base + 1, base + 2, base, base + 2, base + 3);
}

function pushTri(mesh: TriMeshData, a: Pt, b: Pt, c: Pt): void {
  const base = mesh.positions.length;
  const u: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
  const v: Pt = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
  const nx = u[1] * v[2] - u[2] * v[1], ny = u[2] * v[0] - u[0] * v[2], nz = u[0] * v[1] - u[1] * v[0];
  const nl = Math.hypot(nx, ny, nz) || 1;
  for (const p of [a, b, c]) { mesh.positions.push([...p] as Pt); mesh.normals.push([nx / nl, ny / nl, nz / nl]); }
  mesh.indices.push(base, base + 1, base + 2);
}

/** Vertical XZ heatmap grid at constant y (just in front of a facade plane). */
function facadeHeatmap(args: {
  name: string; title: string; unit: string; palette: "turbo" | "viridis";
  width: number; height: number; cols: number; rows: number; values: readonly number[]; y: number;
}): TriMeshData {
  const { name, title, unit, palette, width, height, cols, rows, values, y } = args;
  const mesh = emptyMeshData(name);
  mesh.layer = "Analysis"; mesh.color = [249, 115, 22]; mesh.vertexColors = [];
  let minV = Infinity, maxV = -Infinity;
  for (const v of values) { const f = finiteOr(v, 0); minV = Math.min(minV, f); maxV = Math.max(maxV, f); }
  if (!Number.isFinite(minV)) { minV = 0; maxV = 0; }
  const range = maxV - minV, cellW = width / cols, cellH = height / rows, x0 = -width / 2;
  const colorFor = palette === "turbo" ? colormapTurbo : colormapViridis;
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const v = finiteOr(values[row * cols + col] ?? 0, 0);
    const color = colorFor(range > 1e-12 ? clamp01((v - minV) / range) : 0);
    const xa = x0 + col * cellW, xb = xa + cellW, za = row * cellH, zb = za + cellH;
    pushQuad(mesh, [xa, y, za], [xb, y, za], [xb, y, zb], [xa, y, zb], color);
  }
  const meta: HeatmapMetadata = { title, unit, minValue: minV, maxValue: maxV, palette };
  mesh.heatmapMeta = meta;
  return mesh;
}

/* ---------------- shared solar / louver cell model ---------------- */
interface SolarCell { irradianceWm2: number; angleDeg: number; transmission: number; loadWm2: number; aperture: number }

function solarCell(col: number, row: number, cols: number, rows: number, sunAltDeg: number, sunAzDeg: number): SolarCell {
  const alt = clamp(finiteOr(sunAltDeg, 42), 0, 90);
  const azDiff = (((finiteOr(sunAzDeg, 150) - 180) % 360) + 540) % 360 - 180; // vs. south (-y) facade normal
  const altR = alt * DEG, diffR = azDiff * DEG;
  const facing = Math.max(0, Math.cos(altR) * Math.cos(diffR)); // beam on a vertical facade
  const dni = 880 * Math.pow(Math.max(0, Math.sin(altR)), 0.65);
  const diffuse = 130 * (0.4 + 0.6 * Math.sin(altR));
  const xN = (col + 0.5) / cols, zN = (row + 0.5) / rows;
  const side = 1 + 0.18 * (-Math.sin(diffR)) * (1 - 2 * xN); // sun-side edge hotter
  const irradiance = Math.max(0, (dni * facing + diffuse) * side * (0.92 + 0.16 * zN));
  const aligned = clamp01(facing * (0.85 + 0.3 * zN));
  const cutoff = clamp(90 - alt, 0, 90); // horizontal-louver cutoff for this altitude
  const angleDeg = clamp(cutoff * (0.55 + 0.65 * aligned) + 8 * aligned - 4 * (1 - zN), 10, 82);
  const transmission = clamp01(0.06 + 0.94 * Math.pow(Math.max(0, Math.cos(angleDeg * DEG)), 1.15) * (1 - 0.3 * aligned));
  const aperture = clamp01(Math.cos(angleDeg * DEG) * (1 - 0.25 * aligned) + 0.03);
  return { irradianceWm2: irradiance, angleDeg, transmission, loadWm2: irradiance * SHGC * transmission, aperture };
}

function sunDirection(sunAltDeg: number, sunAzDeg: number): Pt {
  // Unit vector pointing from the facade toward the sun (azimuth from north/+y, clockwise).
  const altR = clamp(finiteOr(sunAltDeg, 42), 0, 90) * DEG, azR = finiteOr(sunAzDeg, 150) * DEG;
  return [Math.cos(altR) * Math.sin(azR), Math.cos(altR) * Math.cos(azR), Math.sin(altR)];
}

function pathLength(curves: readonly CurveData[]): number {
  let total = 0;
  for (const c of curves) for (let i = 1; i < c.points.length; i += 1) {
    const a = c.points[i - 1] as Vec3, b = c.points[i] as Vec3;
    total += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
  }
  return total;
}

/* ---------------- 1. Adaptive shading solar ---------------- */
export interface AdaptiveShadingSolarOptions {
  facadeW?: number; facadeH?: number; cols?: number; rows?: number;
  sunAltDeg?: number; sunAzDeg?: number; targetLux?: number;
}
export interface AdaptiveShadingSolarResult {
  louverAnglesDeg: number[]; unshadedShgcKw: number; shadedShgcKw: number;
  coolingSavingsPct: number; daylightAutonomyPct: number; heatmapMesh: TriMeshData;
}

export function computeAdaptiveShadingSolar(opts: AdaptiveShadingSolarOptions = {}): AdaptiveShadingSolarResult {
  const facadeW = Math.max(4, positiveOr(opts.facadeW ?? 48, 48));
  const facadeH = Math.max(4, positiveOr(opts.facadeH ?? 36, 36));
  const cols = clampInt(opts.cols ?? 12, 1, 64), rows = clampInt(opts.rows ?? 9, 1, 64);
  const sunAlt = finiteOr(opts.sunAltDeg ?? 42, 42), sunAz = finiteOr(opts.sunAzDeg ?? 150, 150);
  const targetLux = positiveOr(opts.targetLux ?? 500, 500);
  const cellArea = (facadeW * facadeH) / (cols * rows);
  const louverAnglesDeg: number[] = [], loads: number[] = [];
  let unshaded = 0, shaded = 0, daSum = 0;
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const cell = solarCell(col, row, cols, rows, sunAlt, sunAz);
    louverAnglesDeg.push(cell.angleDeg); loads.push(cell.loadWm2);
    unshaded += cell.irradianceWm2 * SHGC * cellArea; shaded += cell.loadWm2 * cellArea;
    const lux = 70 + cell.irradianceWm2 * clamp01(cell.transmission * 0.85 + 0.08) * 0.85;
    daSum += clamp01(lux / targetLux);
  }
  const unshadedShgcKw = unshaded / 1000, shadedShgcKw = shaded / 1000;
  const heatmapMesh = facadeHeatmap({
    name: "AdaptiveFacadeSolarLoad", title: "Adaptive Facade Solar Load", unit: "W/m²", palette: "turbo",
    width: facadeW, height: facadeH, cols, rows, values: loads, y: -0.35,
  });
  return {
    louverAnglesDeg, unshadedShgcKw, shadedShgcKw,
    coolingSavingsPct: unshadedShgcKw > 0 ? clamp((1 - shadedShgcKw / unshadedShgcKw) * 100, 0, 95) : 0,
    daylightAutonomyPct: (daSum / Math.max(1, cols * rows)) * 100, heatmapMesh,
  };
}

/* ---------------- 2. Robotic timber toolpath ---------------- */
export interface RoboticTimberToolpathOptions {
  spanM?: number; bayCount?: number; beamDepth?: number; kerfMm?: number; feedRateMmS?: number;
}
export interface RoboticTimberToolpathResult {
  jointCount: number; totalCutLengthM: number; cycleTimeMin: number; wasteRatioPct: number; toolpaths: CurveData[];
}

export function computeRoboticTimberToolpath(opts: RoboticTimberToolpathOptions = {}): RoboticTimberToolpathResult {
  const spanM = Math.max(1, positiveOr(opts.spanM ?? 18, 18));
  const bayCount = clampInt(opts.bayCount ?? 8, 1, 64);
  const beamDepth = positiveOr(opts.beamDepth ?? 0.32, 0.32);
  const kerfMm = Math.max(0, finiteOr(opts.kerfMm ?? 4.5, 4.5));
  const feedRate = positiveOr(opts.feedRateMmS ?? 65, 65);
  const beamW = 0.18, segLen = spanM / bayCount, toolpaths: CurveData[] = [];
  // Four joints per bay segment: finger + dovetail profiles at both segment ends.
  for (let bay = 0; bay < bayCount; bay += 1) {
    const xA = -spanM / 2 + bay * segLen, xB = xA + segLen;
    for (const [xEnd, lead] of [[xA, -1], [xB, 1]] as const) {
      for (let kind = 0; kind < 2; kind += 1) {
        const yOff = kind === 0 ? 0 : beamDepth * 0.55;
        const pts: Vec3[] = [{ x: xEnd + lead * 0.3, y: -beamW / 2 + yOff, z: 0 }];
        if (kind === 0) { // finger joint: zig-zag teeth across the beam depth
          for (let t = 0; t <= 6; t += 1) pts.push({ x: xEnd, y: -beamW / 2 + yOff + (t / 6) * beamW, z: (t % 2 === 0 ? 0 : beamDepth) });
        } else { // dovetail: trapezoidal profile flaring across the depth
          const zs = [0, beamDepth * 0.34, beamDepth * 0.66, beamDepth];
          zs.forEach((z, i) => pts.push({ x: xEnd, y: yOff + (i / 3 - 0.5) * beamW * (0.55 + 0.3 * (i / 3)), z }));
        }
        pts.push({ x: xEnd + lead * 0.3, y: (pts[pts.length - 1] as Vec3).y, z: (pts[pts.length - 1] as Vec3).z });
        toolpaths.push(curve(kind === 0 ? "FingerJointToolpath" : "DovetailToolpath", "Robotic Timber",
          kind === 0 ? [217, 119, 6] : [14, 165, 233], pts));
      }
    }
  }
  const totalCutLengthM = pathLength(toolpaths);
  const timberVolumeM3 = spanM * 4 * 0.18 * 0.24; // four longitudinal lamellae lines
  const wasteRatioPct = clamp((100 * totalCutLengthM * (kerfMm / 1000) * beamDepth) / timberVolumeM3, 0, 95);
  return {
    jointCount: toolpaths.length, totalCutLengthM,
    cycleTimeMin: (totalCutLengthM * 1000) / (feedRate * 60), wasteRatioPct, toolpaths,
  };
}

/* ---------------- facade frame shared by the kinetic facade ---------------- */
function facadeFrame(width: number, height: number, cols: number, rows: number, name: string): TriMeshData {
  const parts: TriMeshData[] = [bx(width, 0.08, height, 0, 0.22, height / 2)]; // glazed backdrop
  for (let c = 0; c <= cols; c += 1) parts.push(bx(0.18, 0.3, height, -width / 2 + (c * width) / cols, 0, height / 2));
  for (let r = 0; r <= rows; r += 1) parts.push(bx(width, 0.28, 0.18, 0, 0, (r * height) / rows));
  const mesh = mergeMeshes(parts, name);
  mesh.layer = "Adaptive Facade"; mesh.color = [192, 206, 218];
  return mesh;
}

/* ---------------- 3. Kinetic origami facade ---------------- */
export interface KineticOrigamiFacadeOptions {
  facadeW?: number; facadeH?: number; cols?: number; rows?: number; sunAltDeg?: number; sunAzDeg?: number;
}
export interface KineticOrigamiFacadeResult {
  mesh: TriMeshData; heatmapMesh: TriMeshData; sunRays: CurveData[];
  coolingSavingsPct: number; meanApertureRatio: number; panelCount: number;
}

export function generateKineticOrigamiFacade(opts: KineticOrigamiFacadeOptions = {}): KineticOrigamiFacadeResult {
  const facadeW = Math.max(4, positiveOr(opts.facadeW ?? 42, 42));
  const facadeH = Math.max(4, positiveOr(opts.facadeH ?? 28, 28));
  const cols = clampInt(opts.cols ?? 10, 1, 64), rows = clampInt(opts.rows ?? 7, 1, 64);
  const sunAlt = finiteOr(opts.sunAltDeg ?? 38, 38), sunAz = finiteOr(opts.sunAzDeg ?? 145, 145);
  const cellW = facadeW / cols, cellH = facadeH / rows, panelCount = cols * rows;
  const panels = emptyMeshData("KineticOrigamiPanels");
  const loads: number[] = [];
  let unshaded = 0, shaded = 0, apertureSum = 0;
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const cell = solarCell(col, row, cols, rows, sunAlt, sunAz);
    loads.push(cell.loadWm2); apertureSum += cell.aperture;
    unshaded += cell.irradianceWm2 * SHGC; shaded += cell.loadWm2;
    const x0 = -facadeW / 2 + col * cellW, x1 = x0 + cellW, z0 = row * cellH, z1 = z0 + cellH;
    const cx = (x0 + x1) / 2, cz = (z0 + z1) / 2;
    // Origami pyramid panel: alternating fold direction, depth driven by the louver angle.
    const fold = (0.12 + (cell.angleDeg / 90) * 0.5) * (cellW * 0.4);
    const cy = ((col + row) % 2 === 0 ? -1 : 1) * fold - 0.05;
    const bl: Pt = [x0, 0, z0], br: Pt = [x1, 0, z0], tr: Pt = [x1, 0, z1], tl: Pt = [x0, 0, z1], ctr: Pt = [cx, cy, cz];
    pushTri(panels, bl, br, ctr); pushTri(panels, br, tr, ctr); pushTri(panels, tr, tl, ctr); pushTri(panels, tl, bl, ctr);
    // Solar-driven folding louver slat across the panel centre, tilted by the cell angle.
    const aR = cell.angleDeg * DEG, chord = cellH * 0.34, inset = cellW * 0.12;
    const sy = -0.1 - Math.abs(cy) * 0.4, dz = (chord / 2) * Math.cos(aR), dy = (chord / 2) * Math.sin(aR);
    pushQuad(panels,
      [x0 + inset, sy + dy, cz - dz], [x1 - inset, sy + dy, cz - dz],
      [x1 - inset, sy - dy, cz + dz], [x0 + inset, sy - dy, cz + dz]);
  }
  const mesh = mergeMeshes([facadeFrame(facadeW, facadeH, cols, rows, "KineticOrigamiFacade"), panels], "KineticOrigamiFacade");
  mesh.layer = "Adaptive Facade"; mesh.color = [192, 206, 218];
  const heatmapMesh = facadeHeatmap({
    name: "FacadeSolarLoadHeatmap", title: "Adaptive Facade Solar Load", unit: "W/m²", palette: "turbo",
    width: facadeW, height: facadeH, cols, rows, values: loads, y: -0.45,
  });
  const toSun = sunDirection(sunAlt, sunAz);
  const travel: Pt = [-toSun[0], -toSun[1], -toSun[2]];
  const sunRays: CurveData[] = [];
  const rayCols = Math.min(cols, 4), rayRows = Math.min(rows, 3);
  for (let r = 0; r < rayRows; r += 1) for (let c = 0; c < rayCols; c += 1) {
    const hit: Pt = [-facadeW / 2 + ((c + 0.5) / rayCols) * facadeW, 0, ((r + 0.5) / rayRows) * facadeH];
    const start: Pt = [hit[0] - travel[0] * 16, hit[1] - travel[1] * 16, hit[2] - travel[2] * 16];
    const end: Pt = [hit[0] + travel[0] * 1.5, hit[1] + travel[1] * 1.5, hit[2] + travel[2] * 1.5];
    sunRays.push(curve("Sun Ray", "Solar", [249, 115, 22],
      [{ x: start[0], y: start[1], z: start[2] }, { x: hit[0], y: hit[1], z: hit[2] }, { x: end[0], y: end[1], z: end[2] }]));
  }
  return {
    mesh, heatmapMesh, sunRays,
    coolingSavingsPct: unshaded > 0 ? clamp((1 - shaded / unshaded) * 100, 0, 95) : 0,
    meanApertureRatio: clamp01(apertureSum / Math.max(1, panelCount)), panelCount,
  };
}

/* ---------------- 4. Robotic timber pavilion ---------------- */
export interface RoboticTimberPavilionOptions {
  spanX?: number; spanY?: number; rise?: number; rings?: number; sectors?: number;
}
export interface RoboticTimberPavilionResult {
  mesh: TriMeshData; heatmapMesh: TriMeshData; toolpaths: CurveData[];
  cassetteCount: number; totalCutLengthM: number; timberVolumeM3: number;
}

export function generateRoboticTimberPavilion(opts: RoboticTimberPavilionOptions = {}): RoboticTimberPavilionResult {
  const spanX = Math.max(4, positiveOr(opts.spanX ?? 22, 22));
  const spanY = Math.max(4, positiveOr(opts.spanY ?? 16, 16));
  const rise = positiveOr(opts.rise ?? 5.8, 5.8);
  const rings = clampInt(opts.rings ?? 4, 1, 16), sectors = clampInt(opts.sectors ?? 12, 3, 48);
  const rx = spanX / 2, ry = spanY / 2;
  // Dome surface point at radial fraction rho (0 = apex, 1 = base perimeter) and angle theta.
  const domePt = (rho: number, theta: number): Pt => {
    const z = rise * Math.pow(Math.max(0, Math.cos(rho * Math.PI * 0.5)), 0.8);
    return [rx * rho * Math.cos(theta), ry * rho * Math.sin(theta), z];
  };
  const quadNormal = (a: Pt, b: Pt, c: Pt, d: Pt): Pt => {
    const u: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v: Pt = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
    const n: Pt = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const l = Math.hypot(n[0], n[1], n[2]) || 1;
    return [n[0] / l, n[1] / l, n[2] / l];
  };
  const triArea = (a: Pt, b: Pt, c: Pt): number => {
    const u: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v: Pt = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    return 0.5 * Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]);
  };
  const skin = emptyMeshData("RoboticTimberPavilionCassettes");
  const heat = emptyMeshData("CassetteMitreComplexityHeatmap");
  heat.layer = "Analysis"; heat.color = [33, 145, 140]; heat.vertexColors = [];
  const toolpaths: CurveData[] = [], complexities: number[] = [];
  const prevNormals: (Pt | null)[] = new Array<Pt | null>(sectors).fill(null);
  let cassetteArea = 0;
  for (let ring = 0; ring < rings; ring += 1) {
    const rho0 = ring / rings, rho1 = (ring + 1) / rings;
    for (let s = 0; s < sectors; s += 1) {
      const t0 = (s / sectors) * Math.PI * 2, t1 = ((s + 1) / sectors) * Math.PI * 2;
      const a = domePt(rho0, t0), b = domePt(rho0, t1), c = domePt(rho1, t1), d = domePt(rho1, t0);
      pushQuad(skin, a, b, c, d);
      cassetteArea += triArea(a, b, c) + triArea(a, c, d);
      const n = quadNormal(a, b, c, d);
      const prev = prevNormals[s];
      const bend = prev ? Math.acos(clamp(n[0] * prev[0] + n[1] * prev[1] + n[2] * prev[2], -1, 1)) / DEG : 0;
      const twist = Math.abs(Math.sin(t0)) * (1 - rho0) * 6 + Math.abs(Math.cos(t0)) * rho0 * 4;
      complexities.push(clamp(4 + bend * 0.55 + twist + rho0 * 5, 2, 60));
      prevNormals[s] = n;
      // Closed CNC mitre toolpath, inset toward the cassette centroid.
      const cen: Pt = [(a[0] + b[0] + c[0] + d[0]) / 4, (a[1] + b[1] + c[1] + d[1]) / 4, (a[2] + b[2] + c[2] + d[2]) / 4];
      const inset = [a, b, c, d].map((p): Vec3 => ({
        x: p[0] + (cen[0] - p[0]) * 0.14 + n[0] * 0.1,
        y: p[1] + (cen[1] - p[1]) * 0.14 + n[1] * 0.1,
        z: p[2] + (cen[2] - p[2]) * 0.14 + n[2] * 0.1,
      }));
      toolpaths.push(curve("CassetteMitreToolpath", "Robotic Timber", [14, 165, 233], [...inset, { ...inset[0] } as Vec3], true));
    }
  }
  // Heatmap quads ride the same dome surface, coloured by mitre complexity (normalised after the pass).
  let minV = Infinity, maxV = -Infinity;
  for (const v of complexities) { minV = Math.min(minV, v); maxV = Math.max(maxV, v); }
  let idx = 0;
  for (let ring = 0; ring < rings; ring += 1) {
    const rho0 = ring / rings, rho1 = (ring + 1) / rings;
    for (let s = 0; s < sectors; s += 1) {
      const t0 = (s / sectors) * Math.PI * 2, t1 = ((s + 1) / sectors) * Math.PI * 2;
      const a = domePt(rho0, t0), b = domePt(rho0, t1), c = domePt(rho1, t1), d = domePt(rho1, t0);
      const n = quadNormal(a, b, c, d), off = 0.12;
      const lift = (p: Pt): Pt => [p[0] + n[0] * off, p[1] + n[1] * off, p[2] + n[2] * off];
      const v = complexities[idx++] ?? minV;
      const color = colormapViridis(maxV > minV ? clamp01((v - minV) / (maxV - minV)) : 0);
      pushQuad(heat, lift(a), lift(b), lift(c), lift(d), color);
    }
  }
  if (!Number.isFinite(minV)) { minV = 0; maxV = 0; }
  heat.heatmapMeta = { title: "Cassette Mitre Complexity", unit: "deg", minValue: minV, maxValue: maxV, palette: "viridis" };
  const parts: TriMeshData[] = [skin];
  for (let s = 0; s < sectors; s += 1) { // base pedestals at each perimeter sector point
    const p = domePt(1, (s / sectors) * Math.PI * 2);
    parts.push(bx(0.7, 0.7, 0.5, p[0], p[1], 0.25));
  }
  const mesh = mergeMeshes(parts, "RoboticTimberPavilion");
  mesh.layer = "Robotic Timber"; mesh.color = [202, 164, 110];
  const timberVolumeM3 = cassetteArea * 0.085 + sectors * 0.7 * 0.7 * 0.5;
  return {
    mesh, heatmapMesh: heat, toolpaths, cassetteCount: rings * sectors,
    totalCutLengthM: pathLength(toolpaths), timberVolumeM3,
  };
}

/* ---------------- plug-in descriptor ---------------- */
export const ADAPTIVE_FACADE_PLUGIN_ID = "adaptive-facade-robotics";
export const ADAPTIVE_FACADE_NODE_KINDS = [
  "math.adaptive_shading_solar", "math.robotic_timber_toolpath",
  "solid.kinetic_origami_facade", "solid.robotic_timber_pavilion",
] as const;
export const ADAPTIVE_FACADE_COMMANDS = officialCommands.adaptiveFacadeRobotics;

export const adaptiveFacadeRoboticsManifest: PluginManifest = {
  id: ADAPTIVE_FACADE_PLUGIN_ID,
  name: "Adaptive Facade & Robotic Timber",
  version: "1.0.0",
  author: "TOMO3D",
  description: "Solar-driven adaptive shading louvers, CNC robotic timber toolpaths, kinetic origami facades, and segmented double-curved timber pavilions.",
  kind: "official",
  commands: [...ADAPTIVE_FACADE_COMMANDS],
  nodes: [...ADAPTIVE_FACADE_NODE_KINDS],
  citations: [
    { label: "DeKay, M. & Brown, G. Z. (2014). Sun, Wind, and Light: Architectural Design Strategies (4th ed.). Wiley." },
    { label: "Gramazio, F. & Kohler, M. (2008). Digital Materiality in Architecture. Lars Müller." },
    { label: "Knaack, U., Klein, T., Bilow, M. & Auer, T. (2014). Facades: Principles of Construction. Birkhäuser." },
  ],
};

export const adaptiveFacadeRoboticsPlugin: Tomo3DPlugin = { manifest: adaptiveFacadeRoboticsManifest, commands };
export default adaptiveFacadeRoboticsPlugin;
