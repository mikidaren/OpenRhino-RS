import { officialCommands } from "./commandNames";
import { commands } from "./commands/uclSpaceSyntax";
/*
 * UCL Space Syntax plug-in — pure TypeScript (Wave Q-24B).
 *
 * Browser port of the Rust `space_syntax_v9` engine (UCL Bartlett /
 * depthmapX definitions):
 *   - Visibility Graph Analysis (VGA): every free cell is a graph node,
 *     two cells are linked when the straight sight line between their
 *     centres is not blocked by a wall segment. Per cell: visual
 *     connectivity, visual mean depth (BFS steps), Hillier–Hanson
 *     relative asymmetry / integration, clustering coefficient and
 *     through vision. Spatial intelligibility is the R^2 of the Pearson
 *     correlation between connectivity and integration.
 *   - Axial analysis: axial lines linked on intersection, same
 *     depth/asymmetry/integration machinery.
 *   - Vision-driven pedestrian agents walking the visibility graph.
 *   - Automatic commercial mall floorplan: perimeter shops around a
 *     central atrium and retail loop, certified with its own VGA run,
 *     plus an integration heatmap mesh.
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";
import { emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { addQuad, makeBox, mergeMeshes } from "../core/geometry/meshBuilders";

/* ===================================================================== */
/* Small shared helpers                                                   */
/* ===================================================================== */

export const VGA_INTEGRATION_CAP = 100.0;
const EPS = 1e-9;

function clamp(value: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, value));
}

function diamondAsymmetry(k: number): number {
  if (k <= 2) return 1;
  return (2 * (k * Math.log2((k + 2) / 3) - (k - 1) * Math.log2((k + 1) / 3))) / ((k - 1) * (k - 2));
}

function integrationFromMeanDepth(meanDepth: number, freeCount: number): { relativeAsymmetry: number; integration: number } {
  if (freeCount <= 2 || !Number.isFinite(meanDepth)) return { relativeAsymmetry: 0, integration: 0 };
  // Hillier–Hanson: RA = 2(MD - 1)/(k - 2); RRA = RA / Dk; integration = 1/RRA (capped).
  const ra = (2 * (meanDepth - 1)) / (freeCount - 2);
  const dk = diamondAsymmetry(freeCount);
  const rra = dk > EPS ? ra / dk : ra;
  if (!(rra > 1e-12)) return { relativeAsymmetry: ra, integration: VGA_INTEGRATION_CAP };
  return { relativeAsymmetry: ra, integration: Math.min(VGA_INTEGRATION_CAP, 1 / rra) };
}

function pearson(xs: readonly number[], ys: readonly number[]): number {
  const n = Math.min(xs.length, ys.length);
  if (n < 2) return 0;
  let mx = 0; let my = 0;
  for (let i = 0; i < n; i++) { mx += xs[i] as number; my += ys[i] as number; }
  mx /= n; my /= n;
  let sxy = 0; let sxx = 0; let syy = 0;
  for (let i = 0; i < n; i++) {
    const dx = (xs[i] as number) - mx;
    const dy = (ys[i] as number) - my;
    sxy += dx * dy; sxx += dx * dx; syy += dy * dy;
  }
  if (sxx <= EPS || syy <= EPS) return 0;
  return sxy / Math.sqrt(sxx * syy);
}

function segmentsIntersectInterior(
  ax: number, ay: number, bx: number, by: number,
  cx: number, cy: number, dx: number, dy: number,
): boolean {
  // Sight-line blocking: intersection strictly inside AB (t in (eps, 1-eps))
  // and within CD; collinear overlap with positive length also blocks.
  const rx = bx - ax; const ry = by - ay;
  const sx = dx - cx; const sy = dy - cy;
  const denom = rx * sy - ry * sx;
  const qpx = cx - ax; const qpy = cy - ay;
  if (Math.abs(denom) < 1e-15) {
    if (Math.abs(qpx * ry - qpy * rx) > 1e-12) return false;
    // Collinear: project C,D onto AB parameter t.
    const rr = rx * rx + ry * ry;
    if (rr < EPS) return false;
    const tc = (qpx * rx + qpy * ry) / rr;
    const td = ((dx - ax) * rx + (dy - ay) * ry) / rr;
    const lo = Math.max(0, Math.min(tc, td));
    const hi = Math.min(1, Math.max(tc, td));
    return hi - lo > 1e-9 && hi > 1e-9 && lo < 1 - 1e-9;
  }
  const t = (qpx * sy - qpy * sx) / denom;
  const u = (qpx * ry - qpy * rx) / denom;
  return t > 1e-9 && t < 1 - 1e-9 && u >= -1e-9 && u <= 1 + 1e-9;
}

function segmentsIntersectAny(
  ax: number, ay: number, bx: number, by: number,
  cx: number, cy: number, dx: number, dy: number,
): boolean {
  const rx = bx - ax; const ry = by - ay;
  const sx = dx - cx; const sy = dy - cy;
  const denom = rx * sy - ry * sx;
  const qpx = cx - ax; const qpy = cy - ay;
  if (Math.abs(denom) < 1e-15) {
    if (Math.abs(qpx * ry - qpy * rx) > 1e-12) return false;
    const rr = rx * rx + ry * ry;
    if (rr < EPS) return false;
    const tc = (qpx * rx + qpy * ry) / rr;
    const td = ((dx - ax) * rx + (dy - ay) * ry) / rr;
    return Math.max(tc, td) >= -1e-9 && Math.min(tc, td) <= 1 + 1e-9;
  }
  const t = (qpx * sy - qpy * sx) / denom;
  const u = (qpx * ry - qpy * rx) / denom;
  return t >= -1e-9 && t <= 1 + 1e-9 && u >= -1e-9 && u <= 1 + 1e-9;
}

function segmentIntersectsRect(
  ax: number, ay: number, bx: number, by: number,
  minX: number, minY: number, maxX: number, maxY: number,
): boolean {
  const inside = (x: number, y: number) => x >= minX && x <= maxX && y >= minY && y <= maxY;
  if (inside(ax, ay) || inside(bx, by)) return true;
  return (
    segmentsIntersectAny(ax, ay, bx, by, minX, minY, maxX, minY) ||
    segmentsIntersectAny(ax, ay, bx, by, maxX, minY, maxX, maxY) ||
    segmentsIntersectAny(ax, ay, bx, by, maxX, maxY, minX, maxY) ||
    segmentsIntersectAny(ax, ay, bx, by, minX, maxY, minX, minY)
  );
}

/* ===================================================================== */
/* Visibility Graph Analysis                                              */
/* ===================================================================== */

export interface VgaSegment {
  ax: number; ay: number; bx: number; by: number;
}

export type VgaSegmentInput =
  | VgaSegment
  | { x1: number; y1: number; x2: number; y2: number }
  | { start: { x: number; y: number }; end: { x: number; y: number } }
  | { from: { x: number; y: number }; to: { x: number; y: number } }
  | readonly [number, number, number, number];

export function normalizeSegment(input: VgaSegmentInput): VgaSegment | null {
  if (Array.isArray(input)) {
    const [x1, y1, x2, y2] = input as unknown as [number, number, number, number];
    return seg(x1, y1, x2, y2);
  }
  const o = input as Record<string, unknown>;
  if (typeof o.ax === "number") return seg(o.ax as number, o.ay as number, o.bx as number, o.by as number);
  if (typeof o.x1 === "number") return seg(o.x1 as number, o.y1 as number, o.x2 as number, o.y2 as number);
  const a = (o.start ?? o.from) as { x: number; y: number } | undefined;
  const b = (o.end ?? o.to) as { x: number; y: number } | undefined;
  if (a && b) return seg(a.x, a.y, b.x, b.y);
  return null;
}

function seg(ax: number, ay: number, bx: number, by: number): VgaSegment | null {
  if (![ax, ay, bx, by].every(Number.isFinite)) return null;
  if (Math.hypot(bx - ax, by - ay) <= EPS) return null;
  return { ax, ay, bx, by };
}

export interface VgaCellData {
  id: number;
  col: number;
  row: number;
  position: Vec3;
  x: number;
  y: number;
  connectivity: number;
  visualConnectivity: number;
  meanDepth: number;
  visualMeanDepth: number;
  relativeAsymmetry: number;
  integration: number;
  visualIntegration: number;
  clusteringCoefficient: number;
  throughVision: number;
  visibleNeighbors: number[];
  isObstacle: boolean;
  obstacle: boolean;
}

export interface VgaReport {
  cells: VgaCellData[];
  adjacency: number[][];
  cols: number;
  rows: number;
  cellCount: number;
  freeCellCount: number;
  visibleCellCount: number;
  obstacleCount: number;
  wallCount: number;
  boundsMin: Vec3;
  boundsMax: Vec3;
  meanConnectivity: number;
  maxConnectivity: number;
  meanDepth: number;
  meanRelativeAsymmetry: number;
  meanIntegration: number;
  minIntegration: number;
  maxIntegration: number;
  meanClusteringCoefficient: number;
  meanThroughVision: number;
  intelligibilityR2: number;
  intelligibilityR: number;
}

export interface VgaOptions {
  minX?: number;
  minY?: number;
  maxX?: number;
  maxY?: number;
  width?: number;
  depth?: number;
  cols?: number;
  rows?: number;
  /** Target cell size; used when cols/rows are not given. */
  cellSize?: number;
  resolution?: number;
  walls?: readonly VgaSegmentInput[];
  obstacleCells?: readonly { col: number; row: number }[];
}

function curvesToSegments(curves: readonly CurveData[]): VgaSegment[] {
  const out: VgaSegment[] = [];
  for (const curve of curves) {
    const pts = curve.points;
    const count = curve.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < count; i++) {
      const a = pts[i] as Vec3;
      const b = pts[(i + 1) % pts.length] as Vec3;
      const s = seg(a.x, a.y, b.x, b.y);
      if (s) out.push(s);
    }
  }
  return out;
}

/** Run a VGA over a regular grid inside `bounds`, blocked by explicit wall segments. */
export function computeVgaAnalysis(options: VgaOptions = {}): VgaReport {
  const minX0 = finiteOr(options.minX ?? 0, 0);
  const minY0 = finiteOr(options.minY ?? 0, 0);
  let maxX = finiteOr(options.maxX ?? (options.width !== undefined ? minX0 + positiveOr(options.width, 40) : minX0 + 40), minX0 + 40);
  let maxY = finiteOr(options.maxY ?? (options.depth !== undefined ? minY0 + positiveOr(options.depth, 30) : minY0 + 30), minY0 + 30);
  let minX = minX0; let minY = minY0;
  if (maxX < minX) { const t = minX; minX = maxX; maxX = t; }
  if (maxY < minY) { const t = minY; minY = maxY; maxY = t; }
  if (maxX - minX <= EPS) maxX = minX + 1;
  if (maxY - minY <= EPS) maxY = minY + 1;
  const width = maxX - minX;
  const height = maxY - minY;

  const cellSize = positiveOr(options.cellSize ?? 0, 0);
  let cols = Math.trunc(finiteOr(options.cols ?? (cellSize > 0 ? Math.round(width / cellSize) : options.resolution ?? 24), 24));
  let rows = Math.trunc(finiteOr(options.rows ?? (cellSize > 0 ? Math.round(height / cellSize) : options.resolution ?? 18), 18));
  cols = clamp(cols, 1, 256);
  rows = clamp(rows, 1, 256);
  while (cols * rows > 16384) {
    if (cols >= rows && cols > 1) cols--;
    else if (rows > 1) rows--;
    else break;
  }
  const cellW = width / cols;
  const cellH = height / rows;

  const segments: VgaSegment[] = [];
  for (const w of options.walls ?? []) {
    const s = normalizeSegment(w);
    if (s) segments.push(s);
  }

  const obstacleGrid = new Set<number>();
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) {
      const cx0 = minX + col * cellW;
      const cy0 = minY + row * cellH;
      const shrink = 1e-9;
      for (const s of segments) {
        if (segmentIntersectsRect(s.ax, s.ay, s.bx, s.by, cx0 + shrink, cy0 + shrink, cx0 + cellW - shrink, cy0 + cellH - shrink)) {
          obstacleGrid.add(row * cols + col);
          break;
        }
      }
    }
  }
  for (const oc of options.obstacleCells ?? []) {
    if (oc.col >= 0 && oc.col < cols && oc.row >= 0 && oc.row < rows) obstacleGrid.add(oc.row * cols + oc.col);
  }

  const cellCount = cols * rows;
  const centers: Array<{ x: number; y: number }> = [];
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) {
      centers.push({ x: minX + (col + 0.5) * cellW, y: minY + (row + 0.5) * cellH });
    }
  }
  const freeIds: number[] = [];
  for (let i = 0; i < cellCount; i++) if (!obstacleGrid.has(i)) freeIds.push(i);
  const freeCount = freeIds.length;

  const adjacency: number[][] = Array.from({ length: cellCount }, () => []);
  const visibleFrom = (aId: number, bId: number): boolean => {
    const a = centers[aId] as { x: number; y: number };
    const b = centers[bId] as { x: number; y: number };
    for (const s of segments) {
      if (segmentsIntersectInterior(a.x, a.y, b.x, b.y, s.ax, s.ay, s.bx, s.by)) return false;
    }
    return true;
  };
  for (let i = 0; i < freeIds.length; i++) {
    const aId = freeIds[i] as number;
    for (let j = i + 1; j < freeIds.length; j++) {
      const bId = freeIds[j] as number;
      if (visibleFrom(aId, bId)) {
        (adjacency[aId] as number[]).push(bId);
        (adjacency[bId] as number[]).push(aId);
      }
    }
  }

  const cells: VgaCellData[] = [];
  const connectivityValues: number[] = [];
  const integrationValues: number[] = [];
  let sumConn = 0; let sumDepth = 0; let sumRA = 0; let sumInt = 0; let sumClust = 0; let sumThrough = 0;
  let maxConn = 0; let minInt = Number.POSITIVE_INFINITY; let maxInt = 0; let depthCount = 0;

  const visibleSetCache = adjacency.map((list) => new Set(list));

  for (let id = 0; id < cellCount; id++) {
    const col = id % cols;
    const row = Math.floor(id / cols);
    const center = centers[id] as { x: number; y: number };
    const base: VgaCellData = {
      id, col, row,
      position: { x: center.x, y: center.y, z: 0 },
      x: center.x, y: center.y,
      connectivity: 0, visualConnectivity: 0,
      meanDepth: 0, visualMeanDepth: 0,
      relativeAsymmetry: 0, integration: 0, visualIntegration: 0,
      clusteringCoefficient: 0, throughVision: 0,
      visibleNeighbors: [], isObstacle: true, obstacle: true,
    };
    if (obstacleGrid.has(id)) {
      cells.push(base);
      continue;
    }
    const neighbors = adjacency[id] as number[];
    // BFS mean depth on the visibility graph.
    const dist = new Array<number>(cellCount).fill(-1);
    const queue: number[] = [id];
    dist[id] = 0;
    let reachable = 0; let totalDist = 0;
    for (let qi = 0; qi < queue.length; qi++) {
      const cur = queue[qi] as number;
      for (const nb of adjacency[cur] ?? []) {
        if ((dist[nb] as number) < 0) {
          dist[nb] = (dist[cur] as number) + 1;
          reachable += 1;
          totalDist += dist[nb] as number;
          queue.push(nb);
        }
      }
    }
    const meanDepth = reachable > 0 ? totalDist / reachable : 0;
    const { relativeAsymmetry, integration } = integrationFromMeanDepth(meanDepth, freeCount);
    // Clustering + through vision over visible-neighbour pairs.
    let linkedPairs = 0;
    let unlinkedPairs = 0;
    const mySet = visibleSetCache[id] as Set<number>;
    for (let i = 0; i < neighbors.length; i++) {
      for (let j = i + 1; j < neighbors.length; j++) {
        const a = neighbors[i] as number; const b = neighbors[j] as number;
        if ((visibleSetCache[a] as Set<number>).has(b)) linkedPairs += 1;
        else unlinkedPairs += 1;
      }
    }
    const possible = (neighbors.length * (neighbors.length - 1)) / 2;
    const clustering = possible > 0 ? linkedPairs / possible : 0;
    void mySet;
    base.isObstacle = false;
    base.obstacle = false;
    base.connectivity = neighbors.length;
    base.visualConnectivity = neighbors.length;
    base.meanDepth = meanDepth;
    base.visualMeanDepth = meanDepth;
    base.relativeAsymmetry = relativeAsymmetry;
    base.integration = integration;
    base.visualIntegration = integration;
    base.clusteringCoefficient = clustering;
    base.throughVision = unlinkedPairs;
    base.visibleNeighbors = [...neighbors];
    cells.push(base);
    connectivityValues.push(neighbors.length);
    integrationValues.push(integration);
    sumConn += neighbors.length;
    sumDepth += meanDepth; depthCount += 1;
    sumRA += relativeAsymmetry;
    sumInt += integration;
    sumClust += clustering;
    sumThrough += unlinkedPairs;
    maxConn = Math.max(maxConn, neighbors.length);
    minInt = Math.min(minInt, integration);
    maxInt = Math.max(maxInt, integration);
  }

  const r = pearson(connectivityValues, integrationValues);
  return {
    cells,
    adjacency,
    cols,
    rows,
    cellCount,
    freeCellCount: freeCount,
    visibleCellCount: freeCount,
    obstacleCount: obstacleGrid.size,
    wallCount: segments.length,
    boundsMin: { x: minX, y: minY, z: 0 },
    boundsMax: { x: maxX, y: maxY, z: 0 },
    meanConnectivity: freeCount > 0 ? sumConn / freeCount : 0,
    maxConnectivity: maxConn,
    meanDepth: depthCount > 0 ? sumDepth / depthCount : 0,
    meanRelativeAsymmetry: freeCount > 0 ? sumRA / freeCount : 0,
    meanIntegration: freeCount > 0 ? sumInt / freeCount : 0,
    minIntegration: freeCount > 0 && Number.isFinite(minInt) ? minInt : 0,
    maxIntegration: maxInt,
    meanClusteringCoefficient: freeCount > 0 ? sumClust / freeCount : 0,
    meanThroughVision: freeCount > 0 ? sumThrough / freeCount : 0,
    intelligibilityR2: r * r,
    intelligibilityR: r,
  };
}

/** VGA from wall curves (each curve polyline contributes its segments). */
export function computeVgaAnalysisFromCurves(
  curves: readonly CurveData[],
  options: Omit<VgaOptions, "walls"> = {},
): VgaReport {
  return computeVgaAnalysis({ ...options, walls: curvesToSegments(curves) });
}

/* Scientific colormaps (Wave Q-25B): 5-stop ramps sampled per-vertex.
   All functions clamp input to [0,1], map NaN to 0, and return integer
   RGB channels in [0,255]. Mirrors the MIT/UNA plugin copies. */
type RgbStop = readonly [number, number, number];

function sampleColormapRamp(t: number, stops: readonly RgbStop[]): [number, number, number] {
  const x = Number.isFinite(t) ? Math.min(1, Math.max(0, t)) : 0;
  const scaled = x * (stops.length - 1);
  const idx = Math.min(stops.length - 2, Math.floor(scaled));
  const frac = scaled - idx;
  const a = stops[idx] as RgbStop;
  const b = stops[idx + 1] as RgbStop;
  const chan = (i: number): number =>
    Math.round(Math.min(255, Math.max(0, a[i] + (b[i] - a[i]) * frac)));
  return [chan(0), chan(1), chan(2)];
}

const DEPTHMAPX_STOPS: readonly RgbStop[] = [
  [29, 78, 216],
  [6, 182, 212],
  [34, 197, 94],
  [234, 179, 8],
  [220, 38, 38],
];
const TURBO_STOPS: readonly RgbStop[] = [
  [48, 18, 59],
  [40, 188, 235],
  [164, 252, 60],
  [251, 126, 33],
  [122, 4, 3],
];
const VIRIDIS_STOPS: readonly RgbStop[] = [
  [68, 1, 84],
  [59, 82, 139],
  [33, 145, 140],
  [94, 201, 98],
  [253, 231, 37],
];

/** depthmapX blue → cyan → green → yellow → red ramp. */
export function colormapSpaceSyntax(t: number): [number, number, number] {
  return sampleColormapRamp(t, DEPTHMAPX_STOPS);
}

/** Turbo ramp (dark violet → blue → green-yellow → orange → dark red). */
export function colormapTurbo(t: number): [number, number, number] {
  return sampleColormapRamp(t, TURBO_STOPS);
}

/** Viridis ramp (dark purple → blue → teal → green → yellow). */
export function colormapViridis(t: number): [number, number, number] {
  return sampleColormapRamp(t, VIRIDIS_STOPS);
}

/** Integration heatmap over a VGA report (raised grid surface). */
export function vgaHeatmapMesh(
  report: VgaReport,
  options: { height?: number; name?: string; minZ?: number } = {},
): TriMeshData {
  const mesh = emptyMeshData(options.name ?? "VGA Integration Heatmap");
  mesh.layer = "Analysis";
  mesh.color = [63, 174, 214];
  const { cols, rows, cells } = report;
  if (cols < 2 || rows < 2 || cells.length === 0) return mesh;
  const heightScale = positiveOr(options.height ?? 6, 6);
  const minZ = finiteOr(options.minZ ?? 0.15, 0.15);
  const maxInt = Math.max(1e-9, report.maxIntegration);
  const point = (col: number, row: number): [number, number, number] => {
    const cell = cells[row * cols + col] as VgaCellData;
    const v = cell.isObstacle ? 0 : clamp(cell.integration / maxInt, 0, 1);
    return [cell.x, cell.y, minZ + v * heightScale];
  };
  for (let row = 0; row + 1 < rows; row++) {
    for (let col = 0; col + 1 < cols; col++) {
      addQuad(mesh, point(col, row), point(col + 1, row), point(col + 1, row + 1), point(col, row + 1));
    }
  }
  /* Per-vertex scientific colors: each grid vertex height encodes its
     normalised integration (`z = minZ + v * heightScale`), so recovering
     `v` from `z` colours every duplicated quad vertex consistently. */
  if (mesh.positions.length > 0) {
    mesh.vertexColors = mesh.positions.map((p) =>
      colormapSpaceSyntax(heightScale > 0 ? (p[2] - minZ) / heightScale : 0),
    );
  }
  mesh.heatmapMeta = {
    title: "VGA Integration [HH]",
    unit: "HH",
    minValue: Number.isFinite(report.minIntegration) ? report.minIntegration : 0,
    maxValue: Number.isFinite(report.maxIntegration) ? report.maxIntegration : 0,
    palette: "depthmapx",
  };
  return mesh;
}

export const spaceSyntaxHeatmapMesh = vgaHeatmapMesh;

/* ===================================================================== */
/* Axial analysis                                                         */
/* ===================================================================== */

export interface AxialLineData {
  id: number;
  start: { x: number; y: number };
  end: { x: number; y: number };
  length: number;
}

export type AxialLineInput =
  | { start: { x: number; y: number }; end: { x: number; y: number }; id?: number }
  | { x1: number; y1: number; x2: number; y2: number }
  | { points: readonly { x: number; y: number }[]; id?: number }
  | readonly [number, number, number, number]
  | CurveData;

export function normalizeAxialLine(input: AxialLineInput, fallbackId: number): AxialLineData | null {
  const o = input as unknown as Record<string, unknown>;
  let ax = Number.NaN; let ay = Number.NaN; let bx = Number.NaN; let by = Number.NaN;
  let id = fallbackId;
  if (Array.isArray(input)) {
    [ax, ay, bx, by] = input as unknown as [number, number, number, number];
  } else if (Array.isArray(o.points)) {
    const pts = o.points as Array<{ x: number; y: number }>;
    if (pts.length < 2) return null;
    ax = (pts[0] as { x: number }).x; ay = (pts[0] as { y: number }).y;
    bx = (pts[pts.length - 1] as { x: number }).x; by = (pts[pts.length - 1] as { y: number }).y;
    if (typeof o.id === "number") id = o.id;
  } else if (typeof o.x1 === "number") {
    ax = o.x1 as number; ay = o.y1 as number; bx = o.x2 as number; by = o.y2 as number;
  } else {
    const a = (o.start ?? o.from) as { x: number; y: number } | undefined;
    const b = (o.end ?? o.to) as { x: number; y: number } | undefined;
    if (a && b) { ax = a.x; ay = a.y; bx = b.x; by = b.y; }
    if (typeof o.id === "number") id = o.id;
  }
  if (![ax, ay, bx, by].every(Number.isFinite)) return null;
  const length = Math.hypot(bx - ax, by - ay);
  if (length <= EPS) return null;
  return { id, start: { x: ax, y: ay }, end: { x: bx, y: by }, length };
}

export interface AxialLineMetrics {
  id: number;
  length: number;
  connectivity: number;
  meanDepth: number;
  relativeAsymmetry: number;
  integration: number;
  neighbors: number[];
}

export interface AxialAnalysisReport {
  lines: AxialLineMetrics[];
  lineCount: number;
  meanConnectivity: number;
  meanIntegration: number;
  minIntegration: number;
  maxIntegration: number;
  intelligibilityR2: number;
  intelligibilityR: number;
}

/** Axial analysis: lines linked when they intersect; connectivity/depth/integration per line. */
export function computeAxialAnalysis(lineInputs: readonly AxialLineInput[]): AxialAnalysisReport {
  const linesData: AxialLineData[] = [];
  lineInputs.forEach((input, i) => {
    const line = normalizeAxialLine(input, i);
    if (line) linesData.push(line);
  });
  const n = linesData.length;
  const adjacency: number[][] = Array.from({ length: n }, () => []);
  for (let i = 0; i < n; i++) {
    for (let j = i + 1; j < n; j++) {
      const a = linesData[i] as AxialLineData;
      const b = linesData[j] as AxialLineData;
      if (segmentsIntersectAny(a.start.x, a.start.y, a.end.x, a.end.y, b.start.x, b.start.y, b.end.x, b.end.y)) {
        (adjacency[i] as number[]).push(j);
        (adjacency[j] as number[]).push(i);
      }
    }
  }
  const metrics: AxialLineMetrics[] = [];
  const connValues: number[] = [];
  const intValues: number[] = [];
  let sumInt = 0; let minInt = Number.POSITIVE_INFINITY; let maxInt = 0;
  for (let i = 0; i < n; i++) {
    const dist = new Array<number>(n).fill(-1);
    dist[i] = 0;
    const queue: number[] = [i];
    let reachable = 0; let total = 0;
    for (let qi = 0; qi < queue.length; qi++) {
      const cur = queue[qi] as number;
      for (const nb of adjacency[cur] ?? []) {
        if ((dist[nb] as number) < 0) {
          dist[nb] = (dist[cur] as number) + 1;
          reachable += 1; total += dist[nb] as number;
          queue.push(nb);
        }
      }
    }
    const meanDepth = reachable > 0 ? total / reachable : 0;
    const { relativeAsymmetry, integration } = integrationFromMeanDepth(meanDepth, n);
    const line = linesData[i] as AxialLineData;
    metrics.push({
      id: line.id,
      length: line.length,
      connectivity: (adjacency[i] as number[]).length,
      meanDepth,
      relativeAsymmetry,
      integration,
      neighbors: [...(adjacency[i] as number[])],
    });
    connValues.push((adjacency[i] as number[]).length);
    intValues.push(integration);
    sumInt += integration;
    minInt = Math.min(minInt, integration);
    maxInt = Math.max(maxInt, integration);
  }
  const r = pearson(connValues, intValues);
  return {
    lines: metrics,
    lineCount: n,
    meanConnectivity: n > 0 ? connValues.reduce((s, v) => s + v, 0) / n : 0,
    meanIntegration: n > 0 ? sumInt / n : 0,
    minIntegration: n > 0 && Number.isFinite(minInt) ? minInt : 0,
    maxIntegration: maxInt,
    intelligibilityR2: r * r,
    intelligibilityR: r,
  };
}

/* ===================================================================== */
/* Vision-driven pedestrian agents                                        */
/* ===================================================================== */

function mulberry32(seed: number): () => number {
  let a = (Math.trunc(finiteOr(seed, 1)) >>> 0) || 1;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export interface PedestrianAgentWalk {
  agentId: number;
  path: number[];
  positions: Array<{ x: number; y: number }>;
  stepsTaken: number;
}

export interface SpaceSyntaxAgentsResult {
  walks: PedestrianAgentWalk[];
  visitCounts: number[];
  totalSteps: number;
}

/**
 * Simulate vision-driven agents walking cell-to-cell over the VGA
 * visibility graph (random visible neighbour each step, seeded RNG so
 * runs are reproducible).
 */
export function simulateSpaceSyntaxAgents(
  report: VgaReport,
  agentCountRaw: number,
  stepsRaw: number,
  seedRaw = 42,
): SpaceSyntaxAgentsResult {
  const agentCount = clamp(Math.trunc(finiteOr(agentCountRaw, 0)), 0, 10000);
  const steps = clamp(Math.trunc(finiteOr(stepsRaw, 0)), 0, 100000);
  const rng = mulberry32(seedRaw);
  const freeIds = report.cells.filter((c) => !c.isObstacle).map((c) => c.id);
  const visitCounts = new Array<number>(report.cellCount).fill(0);
  const walks: PedestrianAgentWalk[] = [];
  if (freeIds.length === 0 || agentCount === 0) return { walks, visitCounts, totalSteps: 0 };
  let totalSteps = 0;
  for (let agent = 0; agent < agentCount; agent++) {
    const startId = freeIds[Math.floor(rng() * freeIds.length)] as number;
    const path: number[] = [startId];
    const positions: Array<{ x: number; y: number }> = [];
    const startCell = report.cells[startId] as VgaCellData;
    positions.push({ x: startCell.x, y: startCell.y });
    visitCounts[startId] = (visitCounts[startId] as number) + 1;
    let current = startId;
    for (let s = 0; s < steps; s++) {
      const neighbors = report.adjacency[current] ?? [];
      if (neighbors.length === 0) break;
      current = neighbors[Math.floor(rng() * neighbors.length)] as number;
      path.push(current);
      const cell = report.cells[current] as VgaCellData;
      positions.push({ x: cell.x, y: cell.y });
      visitCounts[current] = (visitCounts[current] as number) + 1;
      totalSteps += 1;
    }
    walks.push({ agentId: agent, path, positions, stepsTaken: Math.max(0, path.length - 1) });
  }
  return { walks, visitCounts, totalSteps };
}

/** Alias: vision-driven pedestrian agents over a VGA report. */
export const simulatePedestrianAgents = simulateSpaceSyntaxAgents;

/* ===================================================================== */
/* Automatic commercial mall floorplan generator                          */
/* ===================================================================== */

const FLOORPLAN_WALL_HEIGHT = 4.0;

export interface CommercialFloorplanOptions {
  width?: number;
  depth?: number;
  anchorCount?: number;
  atriumRatio?: number;
  shopCount?: number;
  targetShopCount?: number;
  shopDepth?: number;
}

export interface CommercialShopData {
  id: number;
  side: number;
  seq: number;
  isAnchor: boolean;
  kind: "anchor" | "inline";
  center: Vec3;
  frontCenter: Vec3;
  width: number;
  depth: number;
  area: number;
}

export interface CommercialFloorplanResult {
  width: number;
  depth: number;
  grossArea: number;
  siteArea: number;
  shopCount: number;
  targetShopCount: number;
  anchorCount: number;
  actualAnchorCount: number;
  shops: CommercialShopData[];
  inlineShops: CommercialShopData[];
  anchors: CommercialShopData[];
  totalShopArea: number;
  atrium: { center: Vec3; width: number; depth: number; boundsMin: Vec3; boundsMax: Vec3; area: number; ratio: number };
  atriumArea: number;
  targetAtriumRatio: number;
  actualAtriumRatio: number;
  atriumRatio: number;
  corridorWidth: number;
  shopDepth: number;
  wallCurves: CurveData[];
  corridorCurves: CurveData[];
  mesh: TriMeshData;
  floorMesh: TriMeshData;
  vgaReport: VgaReport;
  vgaMeanIntegration: number;
  meanIntegration: number;
  vgaIntelligibilityR2: number;
  intelligibilityR2: number;
  spatialIntelligibilityR2: number;
}

function rectCurve(name: string, x0: number, y0: number, x1: number, y1: number, z = 0): CurveData {
  const curve = emptyCurveData();
  curve.name = name;
  curve.layer = "FloorplanWalls";
  curve.closed = true;
  curve.kind = "Polyline";
  curve.points = [
    { x: x0, y: y0, z },
    { x: x1, y: y0, z },
    { x: x1, y: y1, z },
    { x: x0, y: y1, z },
  ];
  return curve;
}

function distributeCounts(total: number, lengths: readonly number[]): number[] {
  const counts = [0, 0, 0, 0];
  const sumLen = lengths.reduce((s, v) => s + Math.max(0, v), 0);
  if (total <= 0 || sumLen <= 0) return counts;
  const desired = lengths.map((len) => (total * Math.max(0, len)) / sumLen);
  let assigned = 0;
  for (let side = 0; side < 4; side++) {
    const base = Math.floor(desired[side] as number);
    counts[side] = (lengths[side] as number) > 0 ? base : 0;
    assigned += counts[side] as number;
  }
  while (assigned < total) {
    let bestSide = -1;
    let bestDeficit = Number.NEGATIVE_INFINITY;
    for (let side = 0; side < 4; side++) {
      if ((lengths[side] as number) <= 0) continue;
      const deficit = (desired[side] as number) - (counts[side] as number);
      if (deficit > bestDeficit + 1e-12) { bestDeficit = deficit; bestSide = side; }
    }
    if (bestSide < 0) break;
    counts[bestSide] = (counts[bestSide] as number) + 1;
    assigned += 1;
  }
  return counts;
}

/**
 * Generate a perimeter-shop mall around a central atrium/retail loop:
 * anchor shops are widened at the expense of inline bays, shopfronts
 * face the corridor ring, and the layout is certified with a VGA run
 * over its own wall curves. Mirrors the Rust `generate_commercial_floorplan`.
 */
export function generateCommercialFloorplan(options: CommercialFloorplanOptions = {}): CommercialFloorplanResult {
  const width = Math.max(12, positiveOr(options.width ?? 120, 120));
  const depth = Math.max(12, positiveOr(options.depth ?? 80, 80));
  const grossArea = width * depth;
  const targetAtriumRatio = Number.isFinite(options.atriumRatio ?? Number.NaN)
    ? clamp(options.atriumRatio as number, 0, 0.6)
    : 0.18;
  const anchorsWanted = clamp(Math.trunc(finiteOr(options.anchorCount ?? 4, 4)), 0, 32);
  const targetShops = Math.max(
    clamp(Math.trunc(finiteOr(options.targetShopCount ?? options.shopCount ?? 24, 24)), 4, 128),
    anchorsWanted,
    4,
  );
  const anchorTotal = Math.min(anchorsWanted, targetShops);
  const shopDepth = positiveOr(
    options.shopDepth ?? clamp(0.18 * Math.min(width, depth), 4, 14),
    clamp(0.18 * Math.min(width, depth), 4, 14),
  );
  const safeShopDepth = Math.min(shopDepth, Math.min(width, depth) / 2 - 4);

  const sx0 = safeShopDepth;
  const sy0 = safeShopDepth;
  const sx1 = width - safeShopDepth;
  const sy1 = depth - safeShopDepth;

  // Atrium sized to the target ratio, clamped inside the shopfront rectangle.
  const aspect = width / depth;
  const areaTarget = targetAtriumRatio * grossArea;
  const maxAw = Math.max(0, sx1 - sx0 - 5);
  const maxAd = Math.max(0, sy1 - sy0 - 5);
  let atriumW = clamp(Math.sqrt(Math.max(0, areaTarget * aspect)), 0, maxAw);
  let atriumD = clamp(Math.sqrt(areaTarget > 0 ? areaTarget / Math.max(EPS, aspect) : 0), 0, maxAd);
  if (targetAtriumRatio > 0) {
    atriumW = Math.max(atriumW, Math.min(maxAw, 4));
    atriumD = Math.max(atriumD, Math.min(maxAd, 4));
  }
  const atriumMinX = (width - atriumW) / 2;
  const atriumMinY = (depth - atriumD) / 2;
  const atriumMaxX = atriumMinX + atriumW;
  const atriumMaxY = atriumMinY + atriumD;
  const atriumArea = atriumW * atriumD;
  const actualAtriumRatio = grossArea > 0 ? atriumArea / grossArea : 0;
  const corridorWidth = Math.max(0, Math.min(width / 2 - atriumW / 2, depth / 2 - atriumD / 2) - safeShopDepth);

  const sideLengths = [width, Math.max(0, depth - 2 * safeShopDepth), width, Math.max(0, depth - 2 * safeShopDepth)];
  const counts = distributeCounts(targetShops, sideLengths);
  // Round-robin anchor assignment across sides (south, east, north, west).
  const anchorPerSide = [0, 0, 0, 0];
  for (let i = 0; i < anchorTotal; i++) {
    const side = i % 4;
    anchorPerSide[side] = (anchorPerSide[side] as number) + 1;
  }
  // Anchors cluster at each side's start; widen them, inline bays share the rest.
  const shops: CommercialShopData[] = [];
  let shopSeq = 0;
  const bayGeometry = (side: number, alongMid: number) => {
    switch (side) {
      case 0: return { center: { x: alongMid, y: safeShopDepth / 2, z: 0 } as Vec3, front: { x: alongMid, y: safeShopDepth, z: 0 } as Vec3 };
      case 1: return { center: { x: width - safeShopDepth / 2, y: safeShopDepth + alongMid, z: 0 } as Vec3, front: { x: width - safeShopDepth, y: safeShopDepth + alongMid, z: 0 } as Vec3 };
      case 2: return { center: { x: width - alongMid, y: depth - safeShopDepth / 2, z: 0 } as Vec3, front: { x: width - alongMid, y: depth - safeShopDepth, z: 0 } as Vec3 };
      default: return { center: { x: safeShopDepth / 2, y: depth - safeShopDepth - alongMid, z: 0 } as Vec3, front: { x: safeShopDepth, y: depth - safeShopDepth - alongMid, z: 0 } as Vec3 };
    }
  };

  for (let side = 0; side < 4; side++) {
    const count = counts[side] as number;
    const sideLen = sideLengths[side] as number;
    if (count <= 0 || sideLen <= 0) continue;
    const anchorsHere = Math.min(anchorPerSide[side] as number, count);
    const anchorWeight = 1.7;
    const totalWeight = anchorsHere * anchorWeight + (count - anchorsHere) * 1.0;
    let cursor = 0;
    for (let seq = 0; seq < count; seq++) {
      const isAnchor = seq < anchorsHere;
      const bayW = seq === count - 1 ? sideLen - cursor : (sideLen * (isAnchor ? anchorWeight : 1.0)) / totalWeight;
      const alongMid = cursor + bayW / 2;
      const { center, front } = bayGeometry(side, alongMid);
      const alongDepth = side === 0 || side === 2 ? safeShopDepth : sideLen === width ? safeShopDepth : safeShopDepth;
      const shopWidth = side === 0 || side === 2 ? bayW : safeShopDepth;
      const shopAlong = bayW;
      void shopAlong;
      shops.push({
        id: shopSeq++,
        side,
        seq,
        isAnchor,
        kind: isAnchor ? "anchor" : "inline",
        center,
        frontCenter: front,
        width: shopWidth,
        depth: side === 0 || side === 2 ? alongDepth : bayW,
        area: bayW * safeShopDepth,
      });
      cursor += bayW;
    }
  }

  // Geometry: shop slabs (height 4), atrium floor plate, mall floor plate.
  const parts: TriMeshData[] = [];
  const floor = makeBox(width, depth, 0.3, { x: width / 2, y: depth / 2, z: 0.15 });
  floor.name = "Mall Floor";
  floor.layer = "Floorplan";
  parts.push(floor);
  if (atriumW > 0 && atriumD > 0) {
    const atriumFloor = makeBox(atriumW, atriumD, 0.42, { x: (atriumMinX + atriumMaxX) / 2, y: (atriumMinY + atriumMaxY) / 2, z: 0.21 });
    atriumFloor.name = "Atrium";
    atriumFloor.layer = "Atrium";
    parts.push(atriumFloor);
  }
  for (const shop of shops) {
    const box = makeBox(shop.width, shop.depth, FLOORPLAN_WALL_HEIGHT, { x: shop.center.x, y: shop.center.y, z: FLOORPLAN_WALL_HEIGHT / 2 });
    box.name = shop.isAnchor ? "Anchor Shop" : "Shop";
    box.layer = shop.isAnchor ? "Anchors" : "Shops";
    parts.push(box);
  }
  const shopMesh = mergeMeshes(parts.slice(2), "Commercial Floorplan Shops");
  const mesh = mergeMeshes(parts, "Commercial Floorplan");
  mesh.color = [196, 170, 132];

  const wallCurves: CurveData[] = [
    rectCurve("Outer Walls", 0, 0, width, depth),
    rectCurve("Shopfronts", sx0, sy0, sx1, sy1),
  ];
  if (atriumW > 0 && atriumD > 0) {
    wallCurves.push(rectCurve("Atrium Walls", atriumMinX, atriumMinY, atriumMaxX, atriumMaxY));
  }
  // Bay dividers on each shopfront side.
  for (const shop of shops) {
    const divider = emptyCurveData();
    divider.name = shop.isAnchor ? "Anchor Divider" : "Shop Divider";
    divider.layer = "FloorplanWalls";
    divider.kind = "Polyline";
    divider.points = [
      { x: shop.frontCenter.x, y: shop.frontCenter.y, z: 0 },
      { x: shop.center.x, y: shop.center.y, z: 0 },
    ];
    wallCurves.push(divider);
  }
  const corridorCurves: CurveData[] = [rectCurve("Shopfront Loop", sx0, sy0, sx1, sy1)];
  if (atriumW > 0 && atriumD > 0) corridorCurves.push(rectCurve("Atrium Loop", atriumMinX, atriumMinY, atriumMaxX, atriumMaxY));

  const vgaReport = computeVgaAnalysisFromCurves(wallCurves, {
    minX: 0,
    minY: 0,
    maxX: width,
    maxY: depth,
    cols: clamp(Math.round(width / 4), 10, 40),
    rows: clamp(Math.round(depth / 4), 10, 40),
  });

  void shopMesh;
  return {
    width,
    depth,
    grossArea,
    siteArea: grossArea,
    shopCount: shops.length,
    targetShopCount: targetShops,
    anchorCount: anchorTotal,
    actualAnchorCount: shops.filter((s) => s.isAnchor).length,
    shops,
    inlineShops: shops.filter((s) => !s.isAnchor),
    anchors: shops.filter((s) => s.isAnchor),
    totalShopArea: shops.reduce((s, sh) => s + sh.area, 0),
    atrium: {
      center: { x: (atriumMinX + atriumMaxX) / 2, y: (atriumMinY + atriumMaxY) / 2, z: 0 },
      width: atriumW,
      depth: atriumD,
      boundsMin: { x: atriumMinX, y: atriumMinY, z: 0 },
      boundsMax: { x: atriumMaxX, y: atriumMaxY, z: 0 },
      area: atriumArea,
      ratio: actualAtriumRatio,
    },
    atriumArea,
    targetAtriumRatio,
    actualAtriumRatio,
    atriumRatio: actualAtriumRatio,
    corridorWidth,
    shopDepth: safeShopDepth,
    wallCurves,
    corridorCurves,
    mesh,
    floorMesh: floor,
    vgaReport,
    vgaMeanIntegration: vgaReport.meanIntegration,
    meanIntegration: vgaReport.meanIntegration,
    vgaIntelligibilityR2: vgaReport.intelligibilityR2,
    intelligibilityR2: vgaReport.intelligibilityR2,
    spatialIntelligibilityR2: vgaReport.intelligibilityR2,
  };
}

/** Convenience alias returning only the floorplan mesh. */
export function generateCommercialFloorplanMesh(options: CommercialFloorplanOptions = {}): TriMeshData {
  return generateCommercialFloorplan(options).mesh;
}

/** Integration heatmap mesh for a certified floorplan. */
export function commercialFloorplanHeatmapMesh(result: CommercialFloorplanResult): TriMeshData {
  return vgaHeatmapMesh(result.vgaReport, { name: "Commercial Floorplan VGA Heatmap" });
}

/* ===================================================================== */
/* Plug-in manifest                                                       */
/* ===================================================================== */

export const UCL_SPACE_SYNTAX_PLUGIN_ID = "ucl-space-syntax";

export const uclSpaceSyntaxManifest: PluginManifest = {
  id: UCL_SPACE_SYNTAX_PLUGIN_ID,
  name: "UCL Space Syntax",
  version: "1.0.0",
  author: "UCL Bartlett Space Syntax (TOMO3D port)",
  description:
    "Space Syntax analysis in the browser: Visibility Graph Analysis (connectivity, mean depth, Hillier–Hanson integration, intelligibility), axial analysis, vision-driven pedestrian agents, and the automatic commercial mall floorplan generator (atrium + loop + shops) with VGA certification and heatmap mesh.",
  kind: "official",
  commands: [...officialCommands.uclSpaceSyntax],
  nodes: [
    "math.vga_analysis",
    "math.axial_analysis",
    "curve.syntax_agents",
    "solid.commercial_floorplan",
    "solid.heatmap_grid",
  ],
  citations: [
    {
      label: "Hillier, B. & Hanson, J. (1984). The Social Logic of Space. Cambridge University Press.",
      url: "https://www.ucl.ac.uk/bartlett/architecture/research/space-syntax",
    },
    {
      label: "Turner, A. (2001). Depthmap: A Program to Perform Visibility Graph Analysis. UCL.",
      url: "https://github.com/SpaceGroupUCL/depthmapX",
    },
    {
      label: "UCL Bartlett School of Architecture — Space Syntax research",
      url: "https://www.ucl.ac.uk/bartlett/architecture/research/space-syntax",
    },
  ],
  homepage: "https://www.ucl.ac.uk/bartlett/architecture/research/space-syntax",
};

export const uclSpaceSyntaxPlugin: Tomo3DPlugin = { manifest: uclSpaceSyntaxManifest, commands };

export default uclSpaceSyntaxPlugin;
