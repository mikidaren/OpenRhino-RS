import { officialCommands } from "./commandNames";
import { commands } from "./commands/urban15MinCity";
/*
 * 15-Minute City plugin — pure TypeScript (Wave Q-30B-Core).
 * Walkshed isochrones (8-neighbour street-grid Dijkstra to transit stops),
 * Shannon land-use entropy with a 0..100 "city-15" score, a concentric
 * transit-oriented (TOD) district masterplan, and stepped transit-corridor
 * streetwall blocks. Deterministic: no randomness anywhere. Distances are
 * metres, walk times are minutes at the given walk speed (default 1.35 m/s).
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, HeatmapMetadata, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";
import { colormapTurbo, colormapViridis } from "./structuralKarambaPlugin";

type Rgb = [number, number, number];
const WALK_MPS = 1.35;
const FLOOR_H = 3.4;
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const clamp01 = (v: number): number => clamp(finiteOr(v, 0), 0, 1);
const distM = (ax: number, ay: number, bx: number, by: number): number => Math.hypot(ax - bx, ay - by);
const walkMin = (metres: number, speedMps: number): number => metres / Math.max(1e-9, speedMps) / 60;
const bx = (w: number, d: number, h: number, x: number, y: number, z: number): TriMeshData => makeBox(w, d, h, { x, y, z });

function planCurve(name: string, layer: string, color: Rgb, points: Vec3[], closed: boolean): CurveData {
  const curve = emptyCurveData();
  curve.name = name; curve.layer = layer; curve.color = [...color] as Rgb;
  curve.kind = "Polyline"; curve.closed = closed; curve.points = points;
  return curve;
}

/** Flat coloured grid heatmap at z = 0.25 (vertexColors per vertex). */
function buildGridHeatmap(args: {
  name: string; layer: string; title: string; unit: string; palette: HeatmapMetadata["palette"];
  width: number; depth: number; cols: number; rows: number; values: readonly number[];
  colorFor: (v: number) => Rgb; originX?: number; originY?: number;
}): TriMeshData {
  const { name, layer, title, unit, palette, width, depth, cols, rows, values, colorFor } = args;
  const originX = args.originX ?? 0, originY = args.originY ?? 0;
  const cellW = width / Math.max(1, cols), cellD = depth / Math.max(1, rows);
  const mesh = emptyMeshData(name);
  mesh.layer = layer; mesh.color = [34, 197, 94]; mesh.vertexColors = [];
  let maxValue = 0;
  for (const v of values) maxValue = Math.max(maxValue, finiteOr(v, 0));
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const x0 = originX + col * cellW, x1 = x0 + cellW, y0 = originY + row * cellD, y1 = y0 + cellD;
    const color = colorFor(finiteOr(values[row * cols + col] ?? 0, 0) / Math.max(1e-9, maxValue));
    const quad: [number, number, number][] = [[x0, y0, 0.25], [x1, y0, 0.25], [x1, y1, 0.25], [x0, y0, 0.25], [x1, y1, 0.25], [x0, y1, 0.25]];
    const base = mesh.positions.length;
    for (const v of quad) { mesh.positions.push(v); mesh.normals.push([0, 0, 1]); (mesh.vertexColors ??= []).push([...color] as Rgb); }
    mesh.indices.push(base, base + 1, base + 2, base + 3, base + 4, base + 5);
  }
  mesh.heatmapMeta = { title, unit, minValue: 0, maxValue, palette };
  return mesh;
}

/* ---------------- 1. Walkshed isochrones (Dijkstra) ---------------- */
export interface IsochroneWalkshedOptions {
  width?: number; depth?: number; cols?: number; rows?: number; walkSpeedMps?: number; transitStops?: number;
}
export interface IsochroneWalkshedReport {
  walkTimeMin: number[]; pctWithin5Min: number; pctWithin10Min: number; pctWithin15Min: number;
  meanWalkMin: number; heatmapMesh: TriMeshData; contourCurves: CurveData[];
}

/** Min walk time (min) from every grid cell to the nearest transit stop. */
export function computeIsochroneWalkshed(opts: IsochroneWalkshedOptions = {}): IsochroneWalkshedReport {
  const width = Math.max(20, positiveOr(opts.width ?? 600, 600));
  const depth = Math.max(20, positiveOr(opts.depth ?? 480, 480));
  const cols = clampInt(opts.cols ?? 16, 4, 64), rows = clampInt(opts.rows ?? 12, 4, 64);
  const speed = positiveOr(opts.walkSpeedMps ?? WALK_MPS, WALK_MPS);
  const stopCount = clampInt(opts.transitStops ?? 2, 1, 8);
  const cellW = width / cols, cellD = depth / rows;
  const stops: Vec3[] = [];
  for (let i = 0; i < stopCount; i += 1) {
    const x = stopCount === 1 ? width * 0.5 : width * ((i + 1) / (stopCount + 1));
    stops.push({ x, y: depth * 0.5, z: 0.25 });
  }
  const n = cols * rows;
  const dist = new Array<number>(n).fill(Infinity);
  const heap: [number, number][] = []; // [time, cell] binary heap
  const push = (item: [number, number]): void => {
    heap.push(item);
    for (let i = heap.length - 1; i > 0;) {
      const p = (i - 1) >> 1;
      if ((heap[p] as [number, number])[0] <= (heap[i] as [number, number])[0]) break;
      [heap[p], heap[i]] = [heap[i] as [number, number], heap[p] as [number, number]]; i = p;
    }
  };
  const pop = (): [number, number] | undefined => {
    const top = heap[0]; const last = heap.pop();
    if (last !== undefined && heap.length > 0) {
      heap[0] = last;
      for (let i = 0;;) {
        const l = 2 * i + 1, r = l + 1; let m = i;
        if (l < heap.length && (heap[l] as [number, number])[0] < (heap[m] as [number, number])[0]) m = l;
        if (r < heap.length && (heap[r] as [number, number])[0] < (heap[m] as [number, number])[0]) m = r;
        if (m === i) break;
        [heap[m], heap[i]] = [heap[i] as [number, number], heap[m] as [number, number]]; i = m;
      }
    }
    return top;
  };
  for (const s of stops) {
    const c = clampInt(Math.floor(s.x / cellW), 0, cols - 1), r = clampInt(Math.floor(s.y / cellD), 0, rows - 1);
    const idx = r * cols + c;
    if (dist[idx] !== 0) { dist[idx] = 0; push([0, idx]); }
  }
  while (heap.length > 0) {
    const [t, idx] = pop() as [number, number];
    if (t > (dist[idx] as number)) continue;
    const c = idx % cols, r = Math.floor(idx / cols);
    for (let dr = -1; dr <= 1; dr += 1) for (let dc = -1; dc <= 1; dc += 1) {
      if (dc === 0 && dr === 0) continue;
      const nc = c + dc, nr = r + dr;
      if (nc < 0 || nr < 0 || nc >= cols || nr >= rows) continue;
      const ni = nr * cols + nc;
      const nt = t + walkMin(Math.hypot(dc * cellW, dr * cellD), speed);
      if (nt < (dist[ni] as number)) { dist[ni] = nt; push([nt, ni]); }
    }
  }
  const times = dist.map((v) => (Number.isFinite(v) ? v : 0));
  const pct = (thr: number): number => (times.filter((v) => v <= thr).length / Math.max(1, n)) * 100;
  const meanWalkMin = times.reduce((a, b) => a + b, 0) / Math.max(1, n);
  const heatmapMesh = buildGridHeatmap({
    name: "WalkshedHeatmap", layer: "Analysis", title: "15-Min City Walkshed", unit: "min", palette: "viridis",
    width, depth, cols, rows, values: times, colorFor: (t) => colormapViridis(t),
  });
  const at = (x: number, y: number): number => {
    const c = clampInt(Math.floor(x / cellW), 0, cols - 1), r = clampInt(Math.floor(y / cellD), 0, rows - 1);
    return times[r * cols + c] as number;
  };
  const cx = stops.reduce((a, s) => a + s.x, 0) / stops.length;
  const cy = stops.reduce((a, s) => a + s.y, 0) / stops.length;
  const contourCurves: CurveData[] = [];
  for (const thr of [5, 10, 15] as const) {
    const pts: Vec3[] = [];
    for (let k = 0; k < 24; k += 1) {
      const a = (k / 24) * Math.PI * 2, dx = Math.cos(a), dy = Math.sin(a);
      const edge = Math.min(dx > 1e-9 ? (width - cx) / dx : dx < -1e-9 ? cx / -dx : Infinity,
        dy > 1e-9 ? (depth - cy) / dy : dy < -1e-9 ? cy / -dy : Infinity);
      let lo = 0, hi = Math.min(edge, Math.hypot(width, depth));
      for (let it = 0; it < 18; it += 1) {
        const mid = 0.5 * (lo + hi);
        if (at(cx + dx * mid, cy + dy * mid) <= thr) lo = mid; else hi = mid;
      }
      pts.push({ x: clamp(cx + dx * lo, 0, width), y: clamp(cy + dy * lo, 0, depth), z: 0.4 });
    }
    contourCurves.push(planCurve(`${thr}-Min Isochrone`, "Analysis", [34, 197, 94], pts, true));
  }
  return { walkTimeMin: times, pctWithin5Min: pct(5), pctWithin10Min: pct(10), pctWithin15Min: pct(15), meanWalkMin, heatmapMesh, contourCurves };
}

/* ---------------- 2. Land-use entropy + city-15 score ---------------- */
export interface LandUseEntropyOptions {
  residentialGfa?: number; commercialGfa?: number; officeGfa?: number; civicGfa?: number; parkAreaM2?: number; siteAreaM2?: number;
}
export interface LandUseEntropyReport {
  shannonEntropy: number; jobsHousingRatio: number; netFar: number; greenPerCapitaM2: number; city15Score: number;
}
const M2_GFA_PER_RESIDENT = 35;

/** Normalised Shannon entropy over res/com/office/civic/park shares + balanced-mix score. */
export function computeLandUseEntropy(opts: LandUseEntropyOptions = {}): LandUseEntropyReport {
  const nonNeg = (v: number | undefined, def: number): number => Math.max(0, finiteOr(v ?? def, def));
  const residentialGfa = nonNeg(opts.residentialGfa, 45000);
  const commercialGfa = nonNeg(opts.commercialGfa, 18000);
  const officeGfa = nonNeg(opts.officeGfa, 24000);
  const civicGfa = nonNeg(opts.civicGfa, 9000);
  const parkAreaM2 = nonNeg(opts.parkAreaM2, 16000);
  const siteAreaM2 = nonNeg(opts.siteAreaM2, 120000);
  const shares = [residentialGfa, commercialGfa, officeGfa, civicGfa, parkAreaM2];
  const total = shares.reduce((a, b) => a + b, 0);
  let entropy = 0;
  if (total > 0) for (const v of shares) { const p = v / total; if (p > 0) entropy -= p * Math.log(p); }
  const shannonEntropy = clamp01(entropy / Math.log(shares.length));
  const jobs = commercialGfa + officeGfa;
  const jobsHousingRatio = residentialGfa > 0 ? jobs / residentialGfa : jobs > 0 ? 10 : 0;
  const totalGfa = residentialGfa + commercialGfa + officeGfa + civicGfa;
  const netFar = siteAreaM2 > 0 ? totalGfa / siteAreaM2 : 0;
  const residents = residentialGfa / M2_GFA_PER_RESIDENT;
  const greenPerCapitaM2 = residents > 0 ? parkAreaM2 / residents : 0;
  const jobsBalance = jobsHousingRatio > 0 ? clamp01(1 - Math.abs(Math.log2(jobsHousingRatio)) / 2) : 0;
  const farScore = clamp01(1 - Math.abs(netFar - 2.5) / 2.5);
  const greenScore = clamp01(greenPerCapitaM2 / 15);
  const city15Score = clamp(100 * (0.4 * shannonEntropy + 0.25 * jobsBalance + 0.2 * greenScore + 0.15 * farScore), 0, 100);
  return { shannonEntropy, jobsHousingRatio, netFar, greenPerCapitaM2, city15Score };
}

/* ---------------- 3. TOD district masterplan ---------------- */
export interface TodDistrictOptions {
  siteW?: number; siteD?: number; targetFar?: number; gridCols?: number; gridRows?: number; parkRatio?: number;
}
export interface TodDistrictReport {
  mesh: TriMeshData; heatmapMesh: TriMeshData; greenwayCurves: CurveData[];
  achievedFar: number; city15Score: number; pctWithin10Min: number; totalGfaM2: number;
}

/** Concentric density-graded mixed-use blocks around a central transit canopy. */
export function generateTodDistrictMasterplan(opts: TodDistrictOptions = {}): TodDistrictReport {
  const siteW = Math.max(40, positiveOr(opts.siteW ?? 360, 360));
  const siteD = Math.max(40, positiveOr(opts.siteD ?? 280, 280));
  const targetFar = clamp(positiveOr(opts.targetFar ?? 3.2, 3.2), 0.2, 10);
  const cols = clampInt(opts.gridCols ?? 6, 2, 12), rows = clampInt(opts.gridRows ?? 4, 2, 10);
  const parkRatio = clamp01(finiteOr(opts.parkRatio ?? 0.22, 0.22));
  const cellW = siteW / cols, cellD = siteD / rows, cx = siteW * 0.5, cy = siteD * 0.5;
  interface Cell { col: number; row: number; x: number; y: number; dNorm: number; walk: number }
  const cells: Cell[] = [];
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const x = (col + 0.5) * cellW, y = (row + 0.5) * cellD;
    const dNorm = Math.hypot((x - cx) / Math.max(1, siteW * 0.5), (y - cy) / Math.max(1, siteD * 0.5));
    cells.push({ col, row, x, y, dNorm, walk: walkMin(distM(x, y, cx, cy), WALK_MPS) });
  }
  const parkCount = clampInt(Math.round(cells.length * parkRatio), 0, Math.max(0, cells.length - 1));
  const parkSet = new Set([...cells.keys()].sort((a, b) => (cells[b] as Cell).dNorm - (cells[a] as Cell).dNorm).slice(0, parkCount));
  const weight = (dNorm: number): number => 0.35 + 1.65 * Math.exp(-1.8 * dNorm * dNorm);
  const built = cells.filter((_, i) => !parkSet.has(i));
  const meanWeight = built.reduce((a, c) => a + weight(c.dNorm), 0) / Math.max(1, built.length);
  const coverage = 0.62;
  const builtFraction = built.length / Math.max(1, cells.length);
  const avgFloors = targetFar / Math.max(0.05, coverage * builtFraction);
  const ox = -siteW * 0.5, oy = -siteD * 0.5; // centre the whole district on the world origin
  const parts: TriMeshData[] = [bx(siteW, siteD, 0.3, ox + cx, oy + cy, -0.15)]; // ground plate (top z=0, below heatmap z=0.25)
  let totalGfaM2 = 0;
  for (let i = 0; i < cells.length; i += 1) {
    const c = cells[i] as Cell;
    const px = c.x + ox, py = c.y + oy;
    if (parkSet.has(i)) { parts.push(bx(cellW * 0.8, cellD * 0.8, 0.15, px, py, 0.075)); continue; }
    const floors = clamp(Math.round(avgFloors * weight(c.dNorm) / Math.max(1e-9, meanWeight)), 1, 36);
    const fw = cellW * coverage, fd = cellD * coverage;
    const h = floors * FLOOR_H;
    // Stepped podium (full parcel) + slim tower shaft (82%) + recessed crown on tall blocks.
    const podiumH = Math.min(6, h * 0.3);
    parts.push(bx(fw, fd, podiumH, px, py, podiumH * 0.5));
    const shaftH = h - podiumH;
    if (shaftH > 1e-9) parts.push(bx(fw * 0.82, fd * 0.82, shaftH, px, py, podiumH + shaftH * 0.5));
    if (h > 20) parts.push(bx(fw * 0.48, fd * 0.48, 2.4, px, py, h + 1.2));
    totalGfaM2 += fw * fd * floors;
  }
  // Central transit hub at (0, 0): columns + stepped/vaulted canopy over the station plaza.
  const canopyW = Math.min(siteW * 0.24, cellW * 1.5), canopyD = Math.min(siteD * 0.18, cellD * 1.5);
  for (const sx of [-1, 1] as const) for (const sy of [-1, 1] as const) {
    parts.push(bx(0.9, 0.9, 5.8, sx * (canopyW * 0.5 - 1.2), sy * (canopyD * 0.5 - 1.2), 2.9)); // corner columns
    parts.push(bx(0.5, 0.5, 6.3, sx * canopyW * 0.18, sy * canopyD * 0.18, 3.15)); // inner vault columns
  }
  parts.push(bx(canopyW, canopyD, 0.5, 0, 0, 6.05)); // lower canopy slab
  parts.push(bx(canopyW * 0.7, canopyD * 0.72, 0.4, 0, 0, 6.5)); // stepped mid vault
  parts.push(bx(canopyW * 0.42, canopyD * 0.44, 0.35, 0, 0, 6.875)); // crown skylight cap
  parts.push(bx(canopyW * 0.7, canopyD * 0.6, 3.2, 0, 0, 1.9)); // station pavilion
  const mesh = mergeMeshes(parts, "TodDistrictMasterplan");
  mesh.layer = "Urban 15-Min"; mesh.color = [186, 198, 212];
  const heatmapMesh = buildGridHeatmap({
    name: "TodWalkshedHeatmap", layer: "Analysis", title: "15-Min City Walkshed", unit: "min", palette: "viridis",
    width: siteW, depth: siteD, cols, rows, values: cells.map((c) => c.walk), colorFor: (t) => colormapViridis(t),
    originX: ox, originY: oy,
  });
  const pctWithin10Min = (cells.filter((c) => c.walk <= 10).length / Math.max(1, cells.length)) * 100;
  const achievedFar = totalGfaM2 / Math.max(1, siteW * siteD);
  const farCloseness = clamp01(1 - Math.abs(achievedFar - targetFar) / Math.max(0.1, targetFar));
  const city15Score = clamp(55 * (pctWithin10Min / 100) + 25 * clamp01(parkRatio / 0.3) + 20 * farCloseness, 0, 100);
  const inset = 5;
  const greenwayCurves = [
    planCurve("TOD Greenway EW", "Urban 15-Min::Greenway", [34, 197, 94],
      [{ x: ox + 2, y: oy + cy, z: 0.45 }, { x: ox + siteW - 2, y: oy + cy, z: 0.45 }], false),
    planCurve("TOD Greenway NS", "Urban 15-Min::Greenway", [34, 197, 94],
      [{ x: ox + cx, y: oy + 2, z: 0.45 }, { x: ox + cx, y: oy + siteD - 2, z: 0.45 }], false),
    planCurve("TOD Perimeter Greenway", "Urban 15-Min::Greenway", [34, 197, 94], [
      { x: ox + inset, y: oy + inset, z: 0.45 }, { x: ox + siteW - inset, y: oy + inset, z: 0.45 },
      { x: ox + siteW - inset, y: oy + siteD - inset, z: 0.45 }, { x: ox + inset, y: oy + siteD - inset, z: 0.45 },
    ], true),
  ];
  return { mesh, heatmapMesh, greenwayCurves, achievedFar, city15Score, pctWithin10Min, totalGfaM2 };
}

/* ---------------- 4. Transit corridor blocks ---------------- */
export interface TransitCorridorOptions {
  corridorLength?: number; corridorWidth?: number; stationSpacing?: number; maxFloors?: number; streetWidth?: number;
}
export interface TransitCorridorReport {
  mesh: TriMeshData; heatmapMesh: TriMeshData; corridorCurves: CurveData[];
  meanWalkMin: number; totalGfaM2: number; stationCount: number;
}

/** Linear boulevard with station canopies and height-stepped streetwall blocks. */
export function generateTransitCorridorBlocks(opts: TransitCorridorOptions = {}): TransitCorridorReport {
  const L = Math.max(40, positiveOr(opts.corridorLength ?? 320, 320));
  const W = Math.max(30, positiveOr(opts.corridorWidth ?? 140, 140));
  const spacing = Math.max(40, positiveOr(opts.stationSpacing ?? 160, 160));
  const maxFloors = clampInt(opts.maxFloors ?? 18, 3, 40);
  const streetWidth = clamp(positiveOr(opts.streetWidth ?? 24, 24), 8, W * 0.6);
  const cy = W * 0.5;
  const stationCount = Math.max(1, Math.floor(L / spacing) + 1);
  const stationXs: number[] = [];
  for (let i = 0; i < stationCount; i += 1) stationXs.push(Math.min(i * spacing, L));
  const nearestStationDist = (x: number, y: number): number =>
    Math.min(...stationXs.map((sx) => distM(x, y, sx, cy)));
  const bandDepth = Math.max(10, (W - streetWidth) / 2);
  const segCount = Math.max(2, Math.ceil(L / clamp(spacing * 0.5, 20, 90)));
  const segLen = L / segCount;
  const falloff = Math.max(40, spacing * 0.75);
  const parts: TriMeshData[] = [bx(L, streetWidth, 0.3, L * 0.5, cy, -0.15)]; // boulevard (top z=0, below heatmap z=0.25)
  let totalGfaM2 = 0;
  for (const side of [-1, 1] as const) {
    const yC = cy + side * (streetWidth * 0.5 + bandDepth * 0.5);
    for (let i = 0; i < segCount; i += 1) {
      const xC = (i + 0.5) * segLen;
      const dSt = Math.min(...stationXs.map((sx) => Math.abs(xC - sx)));
      const floors = clamp(Math.round(maxFloors * (1 - 0.65 * Math.min(1, dSt / falloff))), 2, maxFloors);
      const fw = segLen * 0.84, fd = bandDepth * 0.8;
      parts.push(bx(fw, fd, floors * FLOOR_H, xC, yC, floors * FLOOR_H * 0.5 + 0.3));
      totalGfaM2 += fw * fd * floors;
    }
  }
  for (const sx of stationXs) {
    parts.push(bx(20, streetWidth + 8, 0.6, sx, cy, 5.4)); // station canopy
    for (const ox of [-8, 8] as const) for (const oy of [-1, 1] as const) {
      parts.push(bx(0.7, 0.7, 5.2, sx + ox, cy + oy * streetWidth * 0.5, 2.9));
    }
  }
  const mesh = mergeMeshes(parts, "TransitCorridorBlocks");
  mesh.layer = "Urban 15-Min"; mesh.color = [186, 198, 212];
  const cols = clampInt(Math.round(L / 20), 8, 32), rows = clampInt(Math.round(W / 20), 4, 16);
  const cellW = L / cols, cellD = W / rows;
  const values: number[] = [];
  for (let r = 0; r < rows; r += 1) for (let c = 0; c < cols; c += 1) {
    values.push(walkMin(nearestStationDist((c + 0.5) * cellW, (r + 0.5) * cellD), WALK_MPS));
  }
  const heatmapMesh = buildGridHeatmap({
    name: "StationCatchmentHeatmap", layer: "Analysis", title: "Station Catchment Walk Time", unit: "min", palette: "turbo",
    width: L, depth: W, cols, rows, values, colorFor: (t) => colormapTurbo(t),
  });
  const meanWalkMin = values.reduce((a, b) => a + b, 0) / Math.max(1, values.length);
  const corridorCurves = [
    planCurve("Transit Corridor Axis", "Urban 15-Min::Corridor", [6, 182, 212],
      [{ x: 0, y: cy, z: 0.6 }, { x: L, y: cy, z: 0.6 }], false),
    planCurve("North Streetwall Line", "Urban 15-Min::Corridor", [6, 182, 212],
      [{ x: 0, y: cy + streetWidth * 0.5, z: 0.6 }, { x: L, y: cy + streetWidth * 0.5, z: 0.6 }], false),
    planCurve("South Streetwall Line", "Urban 15-Min::Corridor", [6, 182, 212],
      [{ x: 0, y: cy - streetWidth * 0.5, z: 0.6 }, { x: L, y: cy - streetWidth * 0.5, z: 0.6 }], false),
  ];
  return { mesh, heatmapMesh, corridorCurves, meanWalkMin, totalGfaM2, stationCount };
}

/* ---------------- Plug-in manifest ---------------- */
export const URBAN_15MIN_PLUGIN_ID = "urban-15min-city";
export const URBAN_15MIN_NODE_KINDS = [
  "math.isochrone_walkshed", "math.land_use_entropy", "solid.tod_district_masterplan", "solid.transit_corridor_blocks",
] as const;
export const URBAN_15MIN_COMMANDS = officialCommands.urban15MinCity;
export const urban15MinManifest: PluginManifest = {
  id: URBAN_15MIN_PLUGIN_ID,
  name: "15-Minute City — Walkshed, Entropy & TOD",
  version: "1.0.0",
  author: "TOMO3D Architecture Lab (15-Minute City / TOD)",
  description: "Walkshed isochrone Dijkstra, Shannon land-use entropy with a city-15 score, concentric TOD district masterplans, and stepped transit-corridor blocks.",
  kind: "official",
  commands: [...URBAN_15MIN_COMMANDS],
  nodes: [...URBAN_15MIN_NODE_KINDS],
  citations: [
    { label: "Moreno et al. (2021) — Introducing the 15-Minute City: sustainability, resilience and place identity.", url: "https://doi.org/10.3390/urbansci5040086" },
    { label: "Shannon (1948) — A Mathematical Theory of Communication (entropy).", url: "https://doi.org/10.1002/j.1538-7305.1948.tb01338.x" },
  ],
};
export const urban15MinPlugin: Tomo3DPlugin = { manifest: urban15MinManifest, commands };
export default urban15MinPlugin;
