import { officialCommands } from "./commandNames";
import { commands } from "./commands/buildingCode";
/*
 * Building Core & Fire Egress Code plug-in — pure TypeScript (Wave Q-27B1).
 * Browser port of Rust `building_code_v9` (IBC 2024 / EN 17037): multi-source
 * Dijkstra egress travel distance, perimeter daylight depth, high-rise core
 * floorplans, and double-loaded 90-degree parking layouts. Plan domain is
 * [0, width] x [0, depth] metres; heatmap quads lie at z = 0.08.
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const clampFinite = (v: number, lo: number, hi: number, fb: number): number => clamp(finiteOr(v, fb), lo, hi);
const bx = (w: number, d: number, h: number, x: number, y: number, z: number): TriMeshData =>
  makeBox(w, d, h, { x, y, z });

/* Colormaps (5-stop linear interpolation). */
type Rgb = [number, number, number];
type Stop = readonly [number, Rgb];
const DEPTHMAPX_STOPS: readonly Stop[] = [
  [0.0, [29, 78, 216]], [0.25, [6, 182, 212]], [0.5, [34, 197, 94]],
  [0.75, [234, 179, 8]], [1.0, [220, 38, 38]],
];
const VIRIDIS_STOPS: readonly Stop[] = [
  [0.0, [68, 1, 84]], [0.25, [59, 82, 139]], [0.5, [33, 145, 140]],
  [0.75, [94, 201, 98]], [1.0, [253, 231, 37]],
];
function sampleRamp(t: number, stops: readonly Stop[]): Rgb {
  const x = Number.isFinite(t) ? clamp(t, 0, 1) : 0;
  for (let i = 1; i < stops.length; i += 1) {
    const [t1, c1] = stops[i] as Stop;
    if (x <= t1) {
      const [t0, c0] = stops[i - 1] as Stop;
      const f = t1 > t0 ? (x - t0) / (t1 - t0) : 0;
      return [Math.round(c0[0] + (c1[0] - c0[0]) * f), Math.round(c0[1] + (c1[1] - c0[1]) * f),
        Math.round(c0[2] + (c1[2] - c0[2]) * f)];
    }
  }
  return [...(stops[stops.length - 1] as Stop)[1]] as Rgb;
}
/** depthmapX ramp (blue -> cyan -> green -> yellow -> red). */
export function colormapSpaceSyntax(t: number): Rgb { return sampleRamp(t, DEPTHMAPX_STOPS); }
/** Viridis ramp (dark purple -> blue -> teal -> green -> yellow). */
export function colormapViridis(t: number): Rgb { return sampleRamp(t, VIRIDIS_STOPS); }

/* Obstacle AABBs, grid rasterization, coloured heatmaps. */
interface Aabb { min: Vec3; max: Vec3; height: number; centerX: number; centerY: number; sizeX: number; sizeY: number }

/** Blocking AABBs; thin slabs (<0.8 m) and >90%-footprint meshes are ignored. */
function collectBlockingAabbs(obstacles: readonly TriMeshData[] | undefined, width: number, depth: number): Aabb[] {
  const out: Aabb[] = [];
  const plateArea = Math.max(1e-12, width * depth);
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
    const sizeX = max.x - min.x, sizeY = max.y - min.y, sizeZ = max.z - min.z;
    if (sizeX <= 1e-12 || sizeY <= 1e-12 || sizeZ <= 1e-12) continue;
    if (sizeZ < 0.8 || sizeX * sizeY > 0.9 * plateArea) continue;
    out.push({ min, max, height: sizeZ, centerX: 0.5 * (min.x + max.x), centerY: 0.5 * (min.y + max.y), sizeX, sizeY });
  }
  return out;
}

/** A cell is blocked when its rectangle overlaps a blocking AABB. */
function rasterizeBlocked(aabbs: readonly Aabb[], width: number, depth: number, cols: number, rows: number): boolean[] {
  const blocked = new Array<boolean>(cols * rows).fill(false);
  if (aabbs.length === 0) return blocked;
  const cellW = width / cols, cellD = depth / rows;
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const x0 = col * cellW, y0 = row * cellD;
    blocked[row * cols + col] = aabbs.some((b) =>
      Math.min(x0 + cellW, b.max.x) - Math.max(x0, b.min.x) > 1e-9 &&
      Math.min(y0 + cellD, b.max.y) - Math.max(y0, b.min.y) > 1e-9);
  }
  return blocked;
}

function gridShape(width: number, depth: number, cols: number, rows: number): [number, number, number, number] {
  return [Math.max(8, positiveOr(width, 48)), Math.max(8, positiveOr(depth, 36)),
    clampInt(cols, 4, 48), clampInt(rows, 4, 48)];
}

function addColoredQuad(mesh: TriMeshData, a: Pt3, b: Pt3, c: Pt3, d: Pt3, color: Rgb): void {
  const base = mesh.positions.length;
  for (const v of [a, b, c, a, c, d]) {
    mesh.positions.push(v); mesh.normals.push([0, 0, 1]);
    (mesh.vertexColors ??= []).push([...color] as Rgb);
  }
  mesh.indices.push(base, base + 1, base + 2, base + 3, base + 4, base + 5);
}
type Pt3 = [number, number, number];

function buildGridHeatmap(args: {
  name: string; layer: string; title: string; palette: string; color: Rgb;
  width: number; depth: number; cols: number; rows: number;
  values: readonly number[]; maxValue: number; colorFor: (v: number) => Rgb;
}): TriMeshData {
  const { name, layer, title, palette, color, width, depth, cols, rows, values, maxValue, colorFor } = args;
  const cellW = width / Math.max(1, cols), cellD = depth / Math.max(1, rows);
  const mesh = emptyMeshData(name);
  mesh.layer = layer; mesh.color = [...color] as Rgb; mesh.vertexColors = [];
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const x0 = col * cellW, x1 = x0 + cellW, y0 = row * cellD, y1 = y0 + cellD;
    addColoredQuad(mesh, [x0, y0, 0.18], [x1, y0, 0.18], [x1, y1, 0.18], [x0, y1, 0.18],
      colorFor(finiteOr(values[row * cols + col] ?? 0, 0)));
  }
  mesh.heatmapMeta = { title, unit: "m", minValue: 0, maxValue, palette };
  return mesh;
}

function planCurve(name: string, layer: string, color: Rgb, points: Vec3[], closed: boolean): CurveData {
  const curve = emptyCurveData();
  curve.name = name; curve.layer = layer; curve.color = [...color] as Rgb;
  curve.kind = "Polyline"; curve.closed = closed; curve.points = points;
  return curve;
}

/* Fire egress travel distance (multi-source Dijkstra). */
export interface EgressDijkstraOptions {
  width?: number; depth?: number; cols?: number; rows?: number;
  exits?: Vec3[]; obstacles?: TriMeshData[]; sprinklered?: boolean;
}
export interface EgressReport {
  cols: number; rows: number; travelDistancesM: number[]; maxTravelM: number;
  meanTravelM: number; maxAllowedM: number; ibcCompliant: boolean;
  reachableRatio: number; heatmapMesh: TriMeshData;
}

export function computeEgressDijkstra(opts: EgressDijkstraOptions = {}): EgressReport {
  const [width, depth, cols, rows] = gridShape(opts.width ?? 48, opts.depth ?? 36, opts.cols ?? 16, opts.rows ?? 12);
  const sprinklered = opts.sprinklered ?? true;
  const cellW = width / cols, cellD = depth / rows;
  const blocked = rasterizeBlocked(collectBlockingAabbs(opts.obstacles, width, depth), width, depth, cols, rows);
  const exitPoints: Vec3[] = opts.exits && opts.exits.length > 0
    ? opts.exits.map((p) => ({ x: finiteOr(p.x, 0), y: finiteOr(p.y, 0), z: finiteOr(p.z ?? 0, 0) }))
    : [{ x: 0.35 * width, y: 0.5 * depth, z: 0 }, { x: 0.65 * width, y: 0.5 * depth, z: 0 }];
  // Snap each exit to the nearest walkable cell centre.
  const sources: number[] = [];
  for (const p of exitPoints) {
    let best = -1, bestD2 = Infinity;
    for (let idx = 0; idx < cols * rows; idx += 1) {
      if (blocked[idx]) continue;
      const cx = ((idx % cols) + 0.5) * cellW, cy = (Math.floor(idx / cols) + 0.5) * cellD;
      const d2 = (cx - p.x) ** 2 + (cy - p.y) ** 2;
      if (d2 < bestD2) { bestD2 = d2; best = idx; }
    }
    if (best >= 0 && !sources.includes(best)) sources.push(best);
  }
  // 8-connected multi-source Dijkstra (binary heap keyed by distance).
  const dist = new Array<number>(cols * rows).fill(Infinity);
  const heap: Array<[number, number]> = [];
  const swap = (i: number, j: number): void => { const t = heap[i] as [number, number]; heap[i] = heap[j] as [number, number]; heap[j] = t; };
  const push = (item: [number, number]): void => {
    heap.push(item);
    let i = heap.length - 1;
    while (i > 0) { const par = Math.floor((i - 1) / 2); if ((heap[par] as [number, number])[0] <= (heap[i] as [number, number])[0]) break; swap(par, i); i = par; }
  };
  const pop = (): [number, number] | undefined => {
    const top = heap[0], last = heap.pop();
    if (heap.length === 0 || last === undefined) return top;
    heap[0] = last;
    let i = 0;
    for (;;) {
      let s = i;
      const l = 2 * i + 1, r = l + 1;
      if (l < heap.length && (heap[l] as [number, number])[0] < (heap[s] as [number, number])[0]) s = l;
      if (r < heap.length && (heap[r] as [number, number])[0] < (heap[s] as [number, number])[0]) s = r;
      if (s === i) break;
      swap(s, i); i = s;
    }
    return top;
  };
  for (const s of sources) { dist[s] = 0; push([0, s]); }
  const diag = Math.hypot(cellW, cellD);
  while (heap.length > 0) {
    const popped = pop();
    if (!popped) break;
    const [d, idx] = popped;
    if (d > (dist[idx] as number)) continue;
    const col = idx % cols, row = Math.floor(idx / cols);
    for (let dr = -1; dr <= 1; dr += 1) for (let dc = -1; dc <= 1; dc += 1) {
      if (dc === 0 && dr === 0) continue;
      const nc = col + dc, nr = row + dr;
      if (nc < 0 || nc >= cols || nr < 0 || nr >= rows) continue;
      const nIdx = nr * cols + nc;
      if (blocked[nIdx]) continue;
      const nd = d + (dc !== 0 && dr !== 0 ? diag : dc !== 0 ? cellW : cellD);
      if (nd < (dist[nIdx] as number)) { dist[nIdx] = nd; push([nd, nIdx]); }
    }
  }
  // 0.0 on blocked / unreachable cells; finite distances where reachable.
  const travelDistancesM = dist.map((d) => (Number.isFinite(d) ? d : 0));
  let reachableCount = 0, sum = 0, maxTravelM = 0;
  for (const d of dist) if (Number.isFinite(d)) { reachableCount += 1; sum += d; maxTravelM = Math.max(maxTravelM, d); }
  const meanTravelM = reachableCount > 0 ? sum / reachableCount : 0;
  const reachableRatio = reachableCount / Math.max(1, cols * rows);
  const maxAllowedM = sprinklered ? 60 : 30;
  const ibcCompliant = reachableRatio > 0.5 && maxTravelM <= maxAllowedM;
  const scale = maxTravelM > 1e-6 ? maxTravelM : Math.max(maxAllowedM, 1);
  const heatmapMesh = buildGridHeatmap({
    name: "Egress_Travel_Heatmap", layer: "BuildingCode::Egress", title: "IBC Fire Egress Distance",
    palette: "depthmapx", color: [220, 38, 38], width, depth, cols, rows,
    values: travelDistancesM, maxValue: maxTravelM, colorFor: (v) => colormapSpaceSyntax(v / scale),
  });
  return { cols, rows, travelDistancesM, maxTravelM, meanTravelM, maxAllowedM, ibcCompliant, reachableRatio, heatmapMesh };
}

/* Perimeter daylight depth. */
export interface DaylightDepthOptions {
  width?: number; depth?: number; cols?: number; rows?: number;
  floorHeight?: number; obstacles?: TriMeshData[];
}
export interface DaylightDepthReport {
  cols: number; rows: number; depthsM: number[]; maxDepthM: number;
  meanDepthM: number; daylitThresholdM: number; daylitRatio: number; heatmapMesh: TriMeshData;
}

export function computeDaylightDepth(opts: DaylightDepthOptions = {}): DaylightDepthReport {
  const [width, depth, cols, rows] = gridShape(opts.width ?? 48, opts.depth ?? 36, opts.cols ?? 16, opts.rows ?? 12);
  const cellW = width / cols, cellD = depth / rows;
  const aabbs = collectBlockingAabbs(opts.obstacles, width, depth);
  const blocked = rasterizeBlocked(aabbs, width, depth, cols, rows);
  const daylitThresholdM = 2.5 * clampFinite(opts.floorHeight ?? 4, 2.4, 8.0, 4);
  const depthsM: number[] = [];
  let walkableCount = 0, daylitCount = 0, depthSum = 0, maxDepthM = 0;
  for (let row = 0; row < rows; row += 1) for (let col = 0; col < cols; col += 1) {
    const cx = (col + 0.5) * cellW, cy = (row + 0.5) * cellD;
    const edgeDists = [cx, width - cx, cy, depth - cy];
    let nearest = 0;
    for (let i = 1; i < 4; i += 1) if ((edgeDists[i] as number) < (edgeDists[nearest] as number)) nearest = i;
    // Core shadow penalty: deepest obstacle between the cell and its nearest edge.
    let maxCross = 0;
    for (const b of aabbs) {
      let overlap = 0;
      if (nearest <= 1) {
        if (cy < b.min.y || cy > b.max.y) continue;
        overlap = Math.min(nearest === 0 ? cx : width, b.max.x) - Math.max(nearest === 0 ? 0 : cx, b.min.x);
      } else {
        if (cx < b.min.x || cx > b.max.x) continue;
        overlap = Math.min(nearest === 2 ? cy : depth, b.max.y) - Math.max(nearest === 2 ? 0 : cy, b.min.y);
      }
      if (overlap > maxCross) maxCross = overlap;
    }
    const d = (edgeDists[nearest] as number) + 0.75 * Math.max(0, maxCross);
    depthsM.push(d);
    if (!blocked[row * cols + col]) {
      walkableCount += 1; depthSum += d; maxDepthM = Math.max(maxDepthM, d);
      if (d <= daylitThresholdM) daylitCount += 1;
    }
  }
  const meanDepthM = walkableCount > 0 ? depthSum / walkableCount : 0;
  const daylitRatio = walkableCount > 0 ? daylitCount / walkableCount : 0;
  const denom = daylitThresholdM * 1.5;
  const heatmapMesh = buildGridHeatmap({
    name: "Daylight_Zone_Heatmap", layer: "BuildingCode::Daylight", title: "Perimeter Daylight Depth",
    palette: "viridis", color: [33, 145, 140], width, depth, cols, rows,
    values: depthsM, maxValue: maxDepthM, colorFor: (v) => colormapViridis(1 - clamp(v / denom, 0, 1)),
  });
  return { cols, rows, depthsM, maxDepthM, meanDepthM, daylitThresholdM, daylitRatio, heatmapMesh };
}

/* High-rise core & leasing floorplan. */
export interface CoreFloorplanOptions {
  width?: number; depth?: number; floors?: number; floorHeight?: number; leaseBays?: number;
}
export interface CoreFloorplanResult {
  width: number; depth: number; floors: number; floorHeight: number; leaseBays: number;
  grossAreaM2: number; coreAreaM2: number; leasableAreaM2: number; coreEfficiency: number;
  elevatorCount: number; stairSeparationM: number; maxEgressM: number; ibcCompliant: boolean;
  daylitRatio: number; mesh: TriMeshData; heatmapMesh: TriMeshData; corridorCurves: CurveData[];
}

export function generateCoreFloorplan(opts: CoreFloorplanOptions = {}): CoreFloorplanResult {
  const width = clampFinite(opts.width ?? 48, 24, 90, 48);
  const depth = clampFinite(opts.depth ?? 36, 20, 70, 36);
  const floors = clampInt(opts.floors ?? 24, 4, 80);
  const floorHeight = clampFinite(opts.floorHeight ?? 4, 3.0, 6.0, 4);
  const leaseBays = clampInt(opts.leaseBays ?? 8, 4, 16);
  const grossAreaM2 = width * depth;
  const coreRatio = clamp(0.14 + 0.0022 * floors, 0.14, 0.28);
  const coreAreaM2 = grossAreaM2 * coreRatio;
  const leasableAreaM2 = Math.max(0, grossAreaM2 - coreAreaM2);
  const elevatorCount = clampInt(Math.ceil(floors / 5), 2, 16);
  const coreW = width * Math.sqrt(coreRatio), coreD = depth * Math.sqrt(coreRatio);
  const cx = width * 0.5, cy = depth * 0.5, alongX = width >= depth;
  const halfX = coreW * 0.5, halfY = coreD * 0.5, corridorW = 2.4, wallH = floorHeight * 0.85;
  const stairCentres: Vec3[] = alongX
    ? [{ x: cx - halfX, y: cy, z: 0 }, { x: cx + halfX, y: cy, z: 0 }]
    : [{ x: cx, y: cy - halfY, z: 0 }, { x: cx, y: cy + halfY, z: 0 }];
  const stairSeparationM = Math.hypot((stairCentres[1] as Vec3).x - (stairCentres[0] as Vec3).x,
    (stairCentres[1] as Vec3).y - (stairCentres[0] as Vec3).y);

  const parts: TriMeshData[] = [bx(width, depth, 0.3, cx, cy, -0.15)]; // floor slab top at z = 0
  const coreMesh = bx(coreW, coreD, wallH, cx, cy, wallH * 0.5);
  parts.push(coreMesh);
  const shaftMeshes: TriMeshData[] = [];
  for (let i = 0; i < elevatorCount; i += 1) {
    const t = elevatorCount === 1 ? 0.5 : (i + 0.5) / elevatorCount;
    const sx = alongX ? cx - halfX + 2.4 + t * Math.max(0, coreW - 4.8) : cx;
    const sy = alongX ? cy : cy - halfY + 2.4 + t * Math.max(0, coreD - 4.8);
    const shaft = bx(2.0, 2.0, floorHeight, sx, sy, floorHeight * 0.5);
    shaftMeshes.push(shaft); parts.push(shaft);
  }
  const stairMeshes = stairCentres.map((p) => alongX
    ? bx(3.4, 4.0, wallH, p.x, p.y, wallH * 0.5) : bx(4.0, 3.4, wallH, p.x, p.y, wallH * 0.5));
  parts.push(...stairMeshes);
  // Perimeter columns on an ~8.1 m module.
  const nX = Math.max(2, Math.round(width / 8.1)), nY = Math.max(2, Math.round(depth / 8.1));
  const pushColumn = (x: number, y: number): void => { parts.push(bx(0.55, 0.55, floorHeight, x, y, floorHeight * 0.5)); };
  for (let i = 0; i <= nX; i += 1) { pushColumn((i * width) / nX, 0.35); pushColumn((i * width) / nX, depth - 0.35); }
  for (let j = 1; j < nY; j += 1) { pushColumn(0.35, (j * depth) / nY); pushColumn(width - 0.35, (j * depth) / nY); }
  // Low-sill perimeter glazing frame.
  for (const [w, d, x, y] of [[width, 0.18, cx, 0.09], [width, 0.18, cx, depth - 0.09],
    [0.18, depth, 0.09, cy], [0.18, depth, width - 0.09, cy]] as const) {
    parts.push(bx(w, d, 0.9, x, y, 0.45));
  }
  // Modular tenant demising walls from the corridor loop to the facades.
  for (let i = 1; i < leaseBays; i += 1) {
    const x = (i * width) / leaseBays;
    const nLen = depth - (cy + halfY + corridorW), sLen = cy - halfY - corridorW;
    if (nLen > 0.5) parts.push(bx(0.18, nLen, wallH, x, cy + halfY + corridorW + nLen * 0.5, wallH * 0.5));
    if (sLen > 0.5) parts.push(bx(0.18, sLen, wallH, x, sLen * 0.5, wallH * 0.5));
  }
  const mesh = mergeMeshes(parts, "CoreFloorplan");
  mesh.layer = "BuildingCode::Core"; mesh.color = [148, 163, 184];
  const corridorCurves = [planCurve("Egress Corridor Loop", "BuildingCode::Corridor", [234, 179, 8], [
    { x: cx - halfX - corridorW, y: cy - halfY - corridorW, z: 0.32 },
    { x: cx + halfX + corridorW, y: cy - halfY - corridorW, z: 0.32 },
    { x: cx + halfX + corridorW, y: cy + halfY + corridorW, z: 0.32 },
    { x: cx - halfX - corridorW, y: cy + halfY + corridorW, z: 0.32 },
  ], true)];

  const analysisObstacles = [coreMesh, ...stairMeshes, ...shaftMeshes];
  const cols = clampInt(Math.round(width / 3), 8, 48), rows = clampInt(Math.round(depth / 3), 8, 48);
  const egress = computeEgressDijkstra({ width, depth, cols, rows, exits: stairCentres, obstacles: analysisObstacles, sprinklered: true });
  const daylight = computeDaylightDepth({ width, depth, cols, rows, floorHeight, obstacles: analysisObstacles });
  return {
    width, depth, floors, floorHeight, leaseBays, grossAreaM2, coreAreaM2, leasableAreaM2,
    coreEfficiency: grossAreaM2 > 0 ? leasableAreaM2 / grossAreaM2 : 0,
    elevatorCount, stairSeparationM, maxEgressM: egress.maxTravelM,
    ibcCompliant: egress.ibcCompliant, daylitRatio: daylight.daylitRatio,
    mesh, heatmapMesh: egress.heatmapMesh, corridorCurves,
  };
}

/* Automated underground parking layout. */
export interface ParkingLayoutOptions {
  width?: number; depth?: number; stallW?: number; stallD?: number; aisleW?: number;
}
export interface ParkingLayoutResult {
  width: number; depth: number; stallW: number; stallD: number; aisleW: number;
  moduleDepthM: number; stallCount: number; adaStallCount: number; columnCount: number;
  areaPerStallM2: number; mesh: TriMeshData; aisleCurves: CurveData[];
}

export function generateParkingLayout(opts: ParkingLayoutOptions = {}): ParkingLayoutResult {
  const width = clampFinite(opts.width ?? 72, 24, 160, 72);
  const depth = clampFinite(opts.depth ?? 54, 20, 140, 54);
  const stallW = clampFinite(opts.stallW ?? 2.5, 2.3, 3.2, 2.5);
  const stallD = clampFinite(opts.stallD ?? 5.2, 4.8, 6.0, 5.2);
  const aisleW = clampFinite(opts.aisleW ?? 6.0, 5.5, 7.5, 6.0);
  const moduleDepthM = 2 * stallD + aisleW;
  const stallsPerRow = Math.max(1, Math.floor(Math.max(0, width - 2 * aisleW) / stallW));
  const modules = Math.max(1, Math.floor(depth / moduleDepthM));
  const stallCount = modules * 2 * stallsPerRow;
  const adaStallCount = Math.max(2, Math.ceil(stallCount * 0.04));
  const slabTop = 0.3;

  const parts: TriMeshData[] = [bx(width, depth, 0.3, width * 0.5, depth * 0.5, 0.15)];
  // Tire stops at every stall head; marker bollards on the entry-side ADA stalls.
  let adaSeen = 0;
  for (let m = 0; m < modules; m += 1) {
    const y0 = m * moduleDepthM;
    for (let i = 0; i < stallsPerRow; i += 1) {
      const x = aisleW + (i + 0.5) * stallW;
      parts.push(bx(stallW * 0.64, 0.18, 0.15, x, y0 + 0.35, slabTop + 0.075));
      parts.push(bx(stallW * 0.64, 0.18, 0.15, x, y0 + moduleDepthM - 0.35, slabTop + 0.075));
      if (adaSeen < adaStallCount) {
        parts.push(bx(0.18, 0.18, 1.0, aisleW + i * stallW + 0.2, y0 + 0.35, slabTop + 0.5));
        adaSeen += 1;
      }
    }
  }
  // 8.1 m structural column grid along the back-to-back stall-head lines.
  const columnXs: number[] = [];
  for (let x = aisleW; x <= width - aisleW + 1e-9; x += 8.1) columnXs.push(x);
  if (columnXs.length === 0) columnXs.push(width * 0.5);
  const columnYs: number[] = [];
  for (let m = 0; m <= modules; m += 1) {
    const y = clamp(m * moduleDepthM, 0.3, Math.max(0.3, depth - 0.3));
    if (!columnYs.some((v) => Math.abs(v - y) < 1e-9)) columnYs.push(y);
  }
  for (const x of columnXs) for (const y of columnYs) parts.push(bx(0.55, 0.55, 3.2, x, y, slabTop + 1.6));
  const rampD = Math.min(moduleDepthM, depth);
  parts.push(bx(aisleW, rampD, 0.35, aisleW * 0.5, rampD * 0.5, slabTop + 0.025)); // entry ramp pad

  const mesh = mergeMeshes(parts, "ParkingLayout");
  mesh.layer = "BuildingCode::Parking"; mesh.color = [120, 130, 145];

  const aisleCurves: CurveData[] = [];
  for (let m = 0; m < modules; m += 1) {
    const y = m * moduleDepthM + stallD + aisleW * 0.5;
    aisleCurves.push(planCurve(`Drive Aisle ${m + 1}`, "BuildingCode::Parking", [6, 182, 212],
      [{ x: aisleW * 0.5, y, z: 0.35 }, { x: width - aisleW * 0.5, y, z: 0.35 }], false));
  }
  for (const [name, x] of [["West Cross Aisle", aisleW * 0.5], ["East Cross Aisle", width - aisleW * 0.5]] as const) {
    aisleCurves.push(planCurve(name, "BuildingCode::Parking", [6, 182, 212],
      [{ x, y: 0.35, z: 0.35 }, { x, y: depth - 0.35, z: 0.35 }], false));
  }
  aisleCurves.push(planCurve("Perimeter Circulation Ring", "BuildingCode::Parking", [234, 179, 8], [
    { x: 0.6, y: 0.6, z: 0.35 }, { x: width - 0.6, y: 0.6, z: 0.35 },
    { x: width - 0.6, y: depth - 0.6, z: 0.35 }, { x: 0.6, y: depth - 0.6, z: 0.35 },
  ], true));
  return {
    width, depth, stallW, stallD, aisleW, moduleDepthM, stallCount, adaStallCount,
    columnCount: columnXs.length * columnYs.length,
    areaPerStallM2: (width * depth) / Math.max(1, stallCount), mesh, aisleCurves,
  };
}

/* Plug-in manifest. */
export const BUILDING_CODE_PLUGIN_ID = "building-code-egress";
export const BUILDING_CODE_NODE_KINDS = [
  "math.egress_dijkstra", "math.daylight_depth_check", "solid.core_floorplan", "solid.parking_layout",
] as const;
/** TS manifest plus the Rust manifest's extra identity fields at runtime. */
export type BuildingCodeManifest = PluginManifest & {
  referenceUrl: string; nodeKinds: string[]; enabledByDefault: boolean;
};
export const BUILDING_CODE_MANIFEST: BuildingCodeManifest = {
  id: BUILDING_CODE_PLUGIN_ID,
  name: "Building Core & Fire Egress Code",
  version: "1.0.0",
  author: "TOMO3D Architecture Lab (IBC / EN 17037)",
  description: "Multi-source Dijkstra fire egress distance verification, EN 17037 perimeter daylight depth, high-rise core leasing floorplans, and 90-degree parking layouts.",
  kind: "official",
  commands: [...officialCommands.buildingCode],
  nodes: [...BUILDING_CODE_NODE_KINDS],
  nodeKinds: [...BUILDING_CODE_NODE_KINDS],
  referenceUrl: "https://codes.iccsafe.org/content/IBC2024",
  homepage: "https://codes.iccsafe.org/content/IBC2024",
  enabledByDefault: true,
  citations: [{ label: "International Building Code (IBC) 2024 — egress travel distance and access to exits.", url: "https://codes.iccsafe.org/content/IBC2024" }],
};
export const buildingCodeManifest = BUILDING_CODE_MANIFEST;
export const buildingCodePlugin: Tomo3DPlugin = { manifest: BUILDING_CODE_MANIFEST, commands };
export default buildingCodePlugin;
