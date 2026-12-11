/*
 * MIT Urban Network Analysis (UNA) plug-in — pure TypeScript (Wave Q-24B).
 *
 * Faithful browser port of the Rust `una_urban_v9` engine (MIT City Form
 * Lab UNA toolbox definitions):
 *   - Reach        — population weight reachable within a radius.
 *   - Gravity      — `sum_j A_j / max(d_ij, 1)^beta` destination attraction
 *                    with power-law distance decay over Dijkstra distances.
 *   - Betweenness  — Brandes normalised shortest-path betweenness.
 *   - Closeness    — reachable count / total network distance to them.
 *   - Straightness — mean euclidean/network distance ratio (1 = straight).
 *   - Huff patronage — `P_ij = (A_j / max(d_ij,1)^beta) / sum_k(...)`.
 *   - Commercial cluster — gravity+betweenness place Anchor Hubs, Public
 *                    Plazas and Retail Street-Front Podiums on a street
 *                    grid, scaling whole floors until the achieved FAR
 *                    matches the target; plus a gravity heatmap mesh.
 */
import type { OpenRhinoPlugin, PluginManifest } from "./sdk";
import type { TriMeshData, Vec3 } from "../types/blueprint";
import { emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { addQuad, makeBox, mergeMeshes } from "../core/geometry/meshBuilders";
import type { Pt } from "../core/geometry/math";

/* ===================================================================== */
/* Network model                                                          */
/* ===================================================================== */

export interface UnaNodeData {
  id: number;
  position: Vec3;
  x: number;
  y: number;
  attraction: number;
  population: number;
  floorArea: number;
}

export interface UnaEdgeData {
  from: number;
  to: number;
  length: number;
}

export interface UnaAdjacencyEntry {
  to: number;
  length: number;
}

export interface UnaNetworkData {
  nodes: UnaNodeData[];
  edges: UnaEdgeData[];
  adjacency: UnaAdjacencyEntry[][];
}

export interface UnaNodeInput {
  x: number;
  y: number;
  z?: number;
  attraction?: number;
  population?: number;
  floorArea?: number;
  /** Alias for `population` when the caller thinks in generic weights. */
  weight?: number;
}

export type UnaEdgeInput =
  | readonly [number, number]
  | { from: number; to: number; length?: number; weight?: number };

function weightOr(value: number | undefined, fallback: number): number {
  return Math.max(0, finiteOr(value ?? fallback, fallback));
}

/** Array.isArray does not exclude readonly tuples in its false branch, so narrow via a guard. */
function isUnaTupleEdge(e: UnaEdgeInput): e is readonly [number, number] {
  return Array.isArray(e);
}

/** Build a weighted pedestrian network from node/edge inputs (edge length defaults to euclidean). */
export function createUnaNetwork(
  nodeInputs: readonly UnaNodeInput[],
  edgeInputs: readonly UnaEdgeInput[] = [],
): UnaNetworkData {
  const nodes: UnaNodeData[] = nodeInputs.map((n, i) => ({
    id: i,
    position: { x: finiteOr(n.x, 0), y: finiteOr(n.y, 0), z: finiteOr(n.z ?? 0, 0) },
    x: finiteOr(n.x, 0),
    y: finiteOr(n.y, 0),
    attraction: weightOr(n.attraction, 1),
    population: weightOr(n.population, weightOr(n.weight, 1)),
    floorArea: weightOr(n.floorArea, 1),
  }));
  const edges: UnaEdgeData[] = [];
  const seen = new Set<string>();
  const pushEdge = (from: number, to: number, length: number) => {
    if (!Number.isInteger(from) || !Number.isInteger(to)) return;
    if (from < 0 || to < 0 || from >= nodes.length || to >= nodes.length || from === to) return;
    const key = from < to ? `${from}:${to}` : `${to}:${from}`;
    if (seen.has(key)) return;
    seen.add(key);
    const a = nodes[from] as UnaNodeData;
    const b = nodes[to] as UnaNodeData;
    const euclid = Math.hypot(b.x - a.x, b.y - a.y);
    edges.push({ from, to, length: positiveOr(length, euclid > 0 ? euclid : 1) });
  };
  for (const e of edgeInputs) {
    pushEdge(
      isUnaTupleEdge(e) ? e[0] : e.from,
      isUnaTupleEdge(e) ? e[1] : e.to,
      isUnaTupleEdge(e) ? Number.NaN : e.length ?? e.weight ?? Number.NaN,
    );
  }
  const adjacency: UnaAdjacencyEntry[][] = nodes.map(() => []);
  for (const e of edges) {
    (adjacency[e.from] as UnaAdjacencyEntry[]).push({ to: e.to, length: e.length });
    (adjacency[e.to] as UnaAdjacencyEntry[]).push({ to: e.from, length: e.length });
  }
  return { nodes, edges, adjacency };
}

export interface UnaGridOptions {
  width?: number;
  depth?: number;
  spacingX?: number;
  spacingY?: number;
  originX?: number;
  originY?: number;
}

/** Regular street-intersection grid (4-neighbour edges), like `UnaNetwork::from_grid`. */
export function unaGridNetwork(
  nxRaw: number,
  nyRaw: number,
  options: UnaGridOptions = {},
): UnaNetworkData {
  const nx = Math.min(48, Math.max(2, Math.trunc(finiteOr(nxRaw, 2))));
  const ny = Math.min(48, Math.max(2, Math.trunc(finiteOr(nyRaw, 2))));
  const ox = finiteOr(options.originX ?? 0, 0);
  const oy = finiteOr(options.originY ?? 0, 0);
  const spacingX = positiveOr(options.spacingX ?? (nx > 1 && options.width ? options.width / (nx - 1) : 25), 25);
  const spacingY = positiveOr(options.spacingY ?? (ny > 1 && options.depth ? options.depth / (ny - 1) : 25), 25);
  const nodes: UnaNodeInput[] = [];
  for (let row = 0; row < ny; row++) {
    for (let col = 0; col < nx; col++) {
      nodes.push({ x: ox + col * spacingX, y: oy + row * spacingY });
    }
  }
  const edges: [number, number][] = [];
  const id = (col: number, row: number) => row * nx + col;
  for (let row = 0; row < ny; row++) {
    for (let col = 0; col < nx; col++) {
      if (col + 1 < nx) edges.push([id(col, row), id(col + 1, row)]);
      if (row + 1 < ny) edges.push([id(col, row), id(col, row + 1)]);
    }
  }
  return createUnaNetwork(nodes, edges);
}

/** Alias mirroring the Rust `from_grid(site_w, site_d, nx, ny, …)` constructor. */
export function unaNetworkFromGrid(width: number, depth: number, nx: number, ny: number): UnaNetworkData {
  return unaGridNetwork(nx, ny, { width, depth });
}

export const createGridNetwork = unaGridNetwork;

/* ===================================================================== */
/* Dijkstra                                                               */
/* ===================================================================== */

function decayBeta(beta: number): number {
  return Number.isFinite(beta) && beta > 0 ? beta : 1;
}

function radiusAllows(radius: number, dist: number): boolean {
  return Number.isFinite(dist) && Number.isFinite(radius) && dist <= radius;
}

/** Binary-heap Dijkstra from `src`; unreachable / out-of-radius nodes stay `Infinity`. */
export function dijkstra(
  network: UnaNetworkData,
  src: number,
  maxRadius = Number.POSITIVE_INFINITY,
): { distances: number[]; previous: number[] } {
  const n = network.nodes.length;
  const distances = new Array<number>(n).fill(Number.POSITIVE_INFINITY);
  const previous = new Array<number>(n).fill(-1);
  if (!Number.isInteger(src) || src < 0 || src >= n) return { distances, previous };
  const limit = Number.isFinite(maxRadius) && maxRadius >= 0 ? maxRadius : Number.POSITIVE_INFINITY;
  distances[src] = 0;
  // Simple binary heap of [dist, node] pairs.
  const heapDist: number[] = [0];
  const heapNode: number[] = [src];
  const swap = (i: number, j: number) => {
    const td = heapDist[i] as number; heapDist[i] = heapDist[j] as number; heapDist[j] = td;
    const tn = heapNode[i] as number; heapNode[i] = heapNode[j] as number; heapNode[j] = tn;
  };
  while (heapNode.length > 0) {
    const last = heapNode.length - 1;
    const dist = heapDist[0] as number;
    const node = heapNode[0] as number;
    swap(0, last);
    heapNode.pop(); heapDist.pop();
    let i = 0;
    for (;;) {
      const l = 2 * i + 1; const r = l + 1; let smallest = i;
      if (l < heapNode.length && (heapDist[l] as number) < (heapDist[smallest] as number)) smallest = l;
      if (r < heapNode.length && (heapDist[r] as number) < (heapDist[smallest] as number)) smallest = r;
      if (smallest === i) break;
      swap(i, smallest); i = smallest;
    }
    if (dist > (distances[node] as number) + 1e-12) continue;
    if (dist > limit) continue;
    for (const { to, length } of network.adjacency[node] ?? []) {
      const nd = dist + length;
      if (nd <= limit && nd < (distances[to] as number) - 1e-12) {
        distances[to] = nd;
        previous[to] = node;
        heapDist.push(nd); heapNode.push(to);
        let c = heapNode.length - 1;
        while (c > 0) {
          const parent = Math.floor((c - 1) / 2);
          if ((heapDist[c] as number) >= (heapDist[parent] as number)) break;
          swap(c, parent); c = parent;
        }
      }
    }
  }
  return { distances, previous };
}

export function dijkstraDistances(
  network: UnaNetworkData,
  src: number,
  maxRadius = Number.POSITIVE_INFINITY,
): number[] {
  return dijkstra(network, src, maxRadius).distances;
}

export const unaDijkstra = dijkstra;

/** Inclusive shortest path `src -> dst`, or `[]` when unreachable/invalid. */
export function shortestPath(network: UnaNetworkData, src: number, dst: number): number[] {
  const n = network.nodes.length;
  if (!Number.isInteger(src) || !Number.isInteger(dst) || src < 0 || dst < 0 || src >= n || dst >= n) return [];
  const { distances, previous } = dijkstra(network, src);
  if (!Number.isFinite(distances[dst])) return [];
  const path: number[] = [];
  let current = dst;
  while (current !== -1) {
    path.push(current);
    if (current === src) break;
    current = previous[current] as number;
  }
  if (path[path.length - 1] !== src) return [];
  return path.reverse();
}

/* ===================================================================== */
/* Reach / Gravity / Betweenness / Closeness / Straightness / Huff        */
/* ===================================================================== */

/** Reach: summed population weight of destinations within `radius` network distance. */
export function unaReach(network: UnaNetworkData, src: number, radius: number): number {
  if (!Number.isInteger(src) || src < 0 || src >= network.nodes.length) return 0;
  if (!Number.isFinite(radius) || radius < 0) return 0;
  const { distances } = dijkstra(network, src, radius);
  let sum = 0;
  for (let i = 0; i < network.nodes.length; i++) {
    if (i !== src && radiusAllows(radius, distances[i] as number)) sum += (network.nodes[i] as UnaNodeData).population;
  }
  return sum;
}

export function unaReachAll(network: UnaNetworkData, radius: number): number[] {
  return network.nodes.map((_, i) => unaReach(network, i, radius));
}

/** Gravity: `sum_j attraction_j / max(d_ij, 1)^beta` over destinations within `radius`. */
export function unaGravity(network: UnaNetworkData, src: number, radius: number, beta: number): number {
  if (!Number.isInteger(src) || src < 0 || src >= network.nodes.length) return 0;
  if (!Number.isFinite(radius) || radius < 0) return 0;
  const b = decayBeta(beta);
  const { distances } = dijkstra(network, src, radius);
  let sum = 0;
  for (let i = 0; i < network.nodes.length; i++) {
    if (i === src) continue;
    const node = network.nodes[i] as UnaNodeData;
    const d = distances[i] as number;
    if (node.attraction > 0 && radiusAllows(radius, d)) {
      sum += node.attraction / Math.pow(Math.max(d, 1), b);
    }
  }
  return sum;
}

export function unaGravityAll(network: UnaNetworkData, radius: number, beta: number): number[] {
  return network.nodes.map((_, i) => unaGravity(network, i, radius, beta));
}

/** Alias for {@link unaGravity} (the Rust `una_gravity_index` name). */
export const unaGravityIndex = unaGravity;

/** Brandes normalised betweenness centrality (`0..=1`; centre of a 3-node path scores 1). */
export function unaBetweenness(network: UnaNetworkData): number[] {
  return betweennessCore(network, Number.POSITIVE_INFINITY);
}

/** Betweenness restricted to shortest paths whose length stays within `radius`. */
export function unaBetweennessWithinRadius(network: UnaNetworkData, radius: number): number[] {
  if (!Number.isFinite(radius) || radius < 0) return network.nodes.map(() => 0);
  return betweennessCore(network, radius);
}

function betweennessCore(network: UnaNetworkData, radius: number): number[] {
  const n = network.nodes.length;
  const centrality = new Array<number>(n).fill(0);
  if (n <= 2) return centrality;
  const EPS = 1e-9;
  for (let s = 0; s < n; s++) {
    const dist = new Array<number>(n).fill(Number.POSITIVE_INFINITY);
    const sigma = new Array<number>(n).fill(0);
    const previous: number[][] = Array.from({ length: n }, () => []);
    dist[s] = 0;
    sigma[s] = 1;
    const order: number[] = [];
    // Priority by (dist, node) — a small array-based heap is plenty here.
    const heap: Array<[number, number]> = [[0, s]];
    const push = (d: number, v: number) => {
      heap.push([d, v]);
      let c = heap.length - 1;
      while (c > 0) {
        const p = Math.floor((c - 1) / 2);
        const a = heap[c] as [number, number]; const b = heap[p] as [number, number];
        if (a[0] > b[0] || (a[0] === b[0] && a[1] >= b[1])) break;
        heap[c] = b; heap[p] = a; c = p;
      }
    };
    const pop = (): [number, number] => {
      const top = heap[0] as [number, number];
      const last = heap.pop() as [number, number];
      if (heap.length > 0) {
        heap[0] = last;
        let i = 0;
        for (;;) {
          const l = 2 * i + 1; const r = l + 1; let smallest = i;
          const cur = heap[smallest] as [number, number];
          const left = l < heap.length ? (heap[l] as [number, number]) : null;
          const right = r < heap.length ? (heap[r] as [number, number]) : null;
          if (left && (left[0] < cur[0] || (left[0] === cur[0] && left[1] < cur[1]))) smallest = l;
          const cur2 = heap[smallest] as [number, number];
          if (right && (right[0] < cur2[0] || (right[0] === cur2[0] && right[1] < cur2[1]))) smallest = r;
          if (smallest === i) break;
          const tmp = heap[i] as [number, number];
          heap[i] = heap[smallest] as [number, number];
          heap[smallest] = tmp; i = smallest;
        }
      }
      return top;
    };
    while (heap.length > 0) {
      const [d, v] = pop();
      if (d > (dist[v] as number) + EPS) continue;
      if (d > radius) continue;
      order.push(v);
      for (const { to, length } of network.adjacency[v] ?? []) {
        const nd = d + length;
        if (nd > radius) continue;
        if (nd < (dist[to] as number) - EPS) {
          dist[to] = nd;
          push(nd, to);
          sigma[to] = sigma[v] as number;
          previous[to] = [v];
        } else if (Math.abs(nd - (dist[to] as number)) <= EPS) {
          sigma[to] = (sigma[to] as number) + (sigma[v] as number);
          (previous[to] as number[]).push(v);
        }
      }
    }
    const delta = new Array<number>(n).fill(0);
    for (let i = order.length - 1; i >= 0; i--) {
      const w = order[i] as number;
      for (const v of previous[w] ?? []) {
        const sw = sigma[w] as number;
        if (sw > 0) delta[v] = (delta[v] as number) + ((sigma[v] as number) / sw) * (1 + (delta[w] as number));
      }
      if (w !== s) centrality[w] = (centrality[w] as number) + (delta[w] as number);
    }
  }
  const denom = (n - 1) * (n - 2);
  return centrality.map((v) => Math.min(1, Math.max(0, denom > 0 ? v / denom : 0)));
}

/** Closeness + straightness pair for one origin (see Rust definitions). */
export function unaClosenessAndStraightness(
  network: UnaNetworkData,
  src: number,
  radius: number,
): { closeness: number; straightness: number } {
  if (!Number.isInteger(src) || src < 0 || src >= network.nodes.length) return { closeness: 0, straightness: 0 };
  if (!Number.isFinite(radius) || radius < 0) return { closeness: 0, straightness: 0 };
  const origin = network.nodes[src] as UnaNodeData;
  const { distances } = dijkstra(network, src, radius);
  let reachable = 0;
  let totalDist = 0;
  let straightSum = 0;
  for (let i = 0; i < network.nodes.length; i++) {
    if (i === src) continue;
    const d = distances[i] as number;
    if (!radiusAllows(radius, d) || d <= 0) continue;
    const node = network.nodes[i] as UnaNodeData;
    const euclid = Math.hypot(node.x - origin.x, node.y - origin.y);
    reachable += 1;
    totalDist += d;
    straightSum += Math.min(1, Math.max(0, euclid / d));
  }
  if (reachable === 0 || totalDist <= 0) return { closeness: 0, straightness: 0 };
  return { closeness: reachable / totalDist, straightness: straightSum / reachable };
}

export function unaCloseness(network: UnaNetworkData, src: number, radius: number): number {
  return unaClosenessAndStraightness(network, src, radius).closeness;
}

export function unaStraightness(network: UnaNetworkData, src: number, radius: number): number {
  return unaClosenessAndStraightness(network, src, radius).straightness;
}

/** Huff probabilities from raw attractions + distances: `A_j / max(d_j,1)^beta`, normalised. */
export function unaHuffProbabilities(attractions: readonly number[], distances: readonly number[], beta: number): number[] {
  const b = decayBeta(beta);
  const utility = attractions.map((a, i) => {
    const attract = finiteOr(a, 0);
    const d = distances[i] ?? Number.POSITIVE_INFINITY;
    if (!(attract > 0) || !Number.isFinite(d)) return 0;
    return attract / Math.pow(Math.max(d, 1), b);
  });
  const total = utility.reduce((s, v) => s + v, 0);
  if (!(total > 0)) return utility.map(() => 0);
  return utility.map((v) => v / total);
}

/** Huff patronage probabilities from `origin` to each facility node. */
export function unaHuffPatronage(
  network: UnaNetworkData,
  origin: number,
  facilityNodes: readonly number[],
  beta: number,
): number[] {
  if (!Number.isInteger(origin) || origin < 0 || origin >= network.nodes.length) {
    return facilityNodes.map(() => 0);
  }
  const { distances } = dijkstra(network, origin);
  const attractions = facilityNodes.map((f) =>
    Number.isInteger(f) && f >= 0 && f < network.nodes.length ? (network.nodes[f] as UnaNodeData).attraction : 0,
  );
  const dists = facilityNodes.map((f) =>
    Number.isInteger(f) && f >= 0 && f < network.nodes.length ? (distances[f] as number) : Number.POSITIVE_INFINITY,
  );
  return unaHuffProbabilities(attractions, dists, beta);
}

/** Expected Huff visits: patronage probabilities scaled by the origin population. */
export function unaHuffExpectedVisits(
  network: UnaNetworkData,
  origin: number,
  facilityNodes: readonly number[],
  beta: number,
): number[] {
  const probs = unaHuffPatronage(network, origin, facilityNodes, beta);
  const pop =
    Number.isInteger(origin) && origin >= 0 && origin < network.nodes.length
      ? (network.nodes[origin] as UnaNodeData).population
      : 0;
  return probs.map((p) => p * pop);
}

export interface UnaAnalysisSummary {
  reach: number[];
  gravity: number[];
  betweenness: number[];
  closeness: number[];
  straightness: number[];
  meanReach: number;
  meanGravity: number;
  meanBetweenness: number;
  maxGravityNode: number;
  maxBetweennessNode: number;
}

function meanOf(values: readonly number[]): number {
  return values.length === 0 ? 0 : values.reduce((s, v) => s + finiteOr(v, 0), 0) / values.length;
}

function argMax(values: readonly number[]): number {
  let best = -1;
  let bestValue = Number.NEGATIVE_INFINITY;
  values.forEach((v, i) => {
    if (v > bestValue) { bestValue = v; best = i; }
  });
  return Math.max(0, best);
}

/** Full UNA metric bundle for a network (reach/gravity/betweenness/closeness/straightness). */
export function analyzeUnaNetwork(
  network: UnaNetworkData,
  options: { radius?: number; beta?: number } = {},
): UnaAnalysisSummary {
  const diagonal = networkDiagonal(network);
  const radius = options.radius !== undefined && Number.isFinite(options.radius) && options.radius >= 0 ? options.radius : diagonal;
  const beta = decayBeta(options.beta ?? 1);
  const reach = unaReachAll(network, radius);
  const gravity = unaGravityAll(network, radius, beta);
  const betweenness = unaBetweenness(network);
  const closeness: number[] = [];
  const straightness: number[] = [];
  for (let i = 0; i < network.nodes.length; i++) {
    const pair = unaClosenessAndStraightness(network, i, radius);
    closeness.push(pair.closeness);
    straightness.push(pair.straightness);
  }
  return {
    reach,
    gravity,
    betweenness,
    closeness,
    straightness,
    meanReach: meanOf(reach),
    meanGravity: meanOf(gravity),
    meanBetweenness: meanOf(betweenness),
    maxGravityNode: argMax(gravity),
    maxBetweennessNode: argMax(betweenness),
  };
}

function networkDiagonal(network: UnaNetworkData): number {
  if (network.nodes.length === 0) return 0;
  let minX = Number.POSITIVE_INFINITY; let maxX = Number.NEGATIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY; let maxY = Number.NEGATIVE_INFINITY;
  for (const nd of network.nodes) {
    minX = Math.min(minX, nd.x); maxX = Math.max(maxX, nd.x);
    minY = Math.min(minY, nd.y); maxY = Math.max(maxY, nd.y);
  }
  return Math.hypot(maxX - minX, maxY - minY);
}

/* ===================================================================== */
/* Heatmap mesh                                                           */
/* ===================================================================== */

function normalized(values: readonly number[]): number[] {
  const finite = values.map((v) => finiteOr(v, 0));
  const max = Math.max(0, ...finite);
  if (!(max > 0)) return finite.map(() => 0);
  return finite.map((v) => Math.min(1, Math.max(0, v / max)));
}

/**
 * Raised grid surface over a gridded node's values (e.g. gravity):
 * heights scale with the normalised value. Node order must be row-major.
 */
export function unaHeatmapMesh(
  network: UnaNetworkData,
  values: readonly number[],
  options: { nx?: number; ny?: number; height?: number; name?: string; minZ?: number } = {},
): TriMeshData {
  const mesh = emptyMeshData(options.name ?? "UNA Heatmap");
  mesh.layer = "Analysis";
  mesh.color = [224, 122, 63];
  const n = network.nodes.length;
  if (n === 0) return mesh;
  const nx = Math.max(2, Math.trunc(options.nx ?? Math.round(Math.sqrt(n))));
  const ny = Math.max(2, Math.trunc(options.ny ?? Math.ceil(n / nx)));
  const norm = normalized(values);
  const heightScale = positiveOr(options.height ?? 6, 6);
  const minZ = finiteOr(options.minZ ?? 0.15, 0.15);
  const point = (col: number, row: number): Pt => {
    const node = network.nodes[Math.min(n - 1, row * nx + col)] as UnaNodeData;
    const v = norm[Math.min(n - 1, row * nx + col)] ?? 0;
    return [node.x, node.y, minZ + v * heightScale];
  };
  for (let row = 0; row + 1 < ny; row++) {
    for (let col = 0; col + 1 < nx; col++) {
      if ((row + 1) * nx + col + 1 > n) continue;
      addQuad(mesh, point(col, row), point(col + 1, row), point(col + 1, row + 1), point(col, row + 1));
    }
  }
  return mesh;
}

/* ===================================================================== */
/* Automatic commercial cluster 3D generator                              */
/* ===================================================================== */

const FLOOR_HEIGHT = 4.0;
const MAX_FLOORS = 80;

export interface CommercialClusterOptions {
  width?: number;
  depth?: number;
  siteWidth?: number;
  siteDepth?: number;
  nx?: number;
  ny?: number;
  anchorCount?: number;
  targetFar?: number;
  beta?: number;
  radius?: number;
  centerX?: number;
  centerY?: number;
}

export interface UnaBuilding {
  kind: "anchor" | "retail" | "plaza";
  blockIndex: number;
  col: number;
  row: number;
  center: { x: number; y: number };
  nodeId: number;
  width: number;
  depth: number;
  height: number;
  floors: number;
  floorArea: number;
  score: number;
}

export interface CommercialClusterResult {
  network: UnaNetworkData;
  mesh: TriMeshData;
  heatmapMesh: TriMeshData;
  buildings: UnaBuilding[];
  anchors: UnaBuilding[];
  retail: UnaBuilding[];
  plazas: UnaBuilding[];
  gravity: number[];
  betweenness: number[];
  reach: number[];
  scores: number[];
  anchorNodeIds: number[];
  plazaNodeIds: number[];
  width: number;
  depth: number;
  siteArea: number;
  targetFar: number;
  achievedFar: number;
  totalFloorArea: number;
  anchorCount: number;
  plazaCount: number;
}

/**
 * Generate a commercial cluster: anchor hubs and plazas on the highest
 * gravity+betweenness blocks, retail podiums elsewhere, whole floors
 * scaled so the achieved FAR matches `targetFar`. Mirrors the Rust
 * `generate_commercial_cluster` placement rules (spaced anchors first).
 */
export function generateCommercialCluster(options: CommercialClusterOptions = {}): CommercialClusterResult {
  const width = Math.max(10, positiveOr(options.width ?? options.siteWidth ?? 240, 240));
  const depth = Math.max(10, positiveOr(options.depth ?? options.siteDepth ?? 200, 200));
  const nx = Math.min(48, Math.max(2, Math.trunc(finiteOr(options.nx ?? 9, 9))));
  const ny = Math.min(48, Math.max(2, Math.trunc(finiteOr(options.ny ?? 8, 8))));
  const beta = decayBeta(options.beta ?? 1);
  const targetFar = Math.min(20, Math.max(0.05, positiveOr(options.targetFar ?? 2.5, 2.5)));
  const anchorWanted = Math.max(0, Math.trunc(finiteOr(options.anchorCount ?? 4, 4)));
  const cx = finiteOr(options.centerX ?? width / 2, width / 2);
  const cy = finiteOr(options.centerY ?? depth / 2, depth / 2);
  const originX = cx - width / 2;
  const originY = cy - depth / 2;
  const siteArea = width * depth;
  const radius = options.radius !== undefined && Number.isFinite(options.radius) && options.radius >= 0
    ? options.radius
    : Math.hypot(width, depth);

  const network = unaGridNetwork(nx, ny, { width, depth, originX, originY });
  const gravity = unaGravityAll(network, radius, beta);
  const betweenness = unaBetweenness(network);
  const reach = unaReachAll(network, radius);
  const gNorm = normalized(gravity);
  const bNorm = normalized(betweenness);
  const nodeScores = network.nodes.map((_, i) => 0.55 * (gNorm[i] ?? 0) + 0.45 * (bNorm[i] ?? 0));

  const blocksX = nx - 1;
  const blocksY = ny - 1;
  const blockCount = Math.max(1, blocksX * blocksY);
  const cellW = width / blocksX;
  const cellD = depth / blocksY;
  const nodeId = (col: number, row: number) => row * nx + col;

  interface Block { index: number; col: number; row: number; cx: number; cy: number; score: number; cornerNode: number }
  const blocks: Block[] = [];
  for (let row = 0; row < blocksY; row++) {
    for (let col = 0; col < blocksX; col++) {
      const corners = [nodeId(col, row), nodeId(col + 1, row), nodeId(col, row + 1), nodeId(col + 1, row + 1)];
      const score = corners.reduce((s, id) => s + (nodeScores[id] ?? 0), 0) / corners.length;
      const blockCx = originX + (col + 0.5) * cellW;
      const blockCy = originY + (row + 0.5) * cellD;
      let cornerNode = corners[0] as number;
      let bestDist = Number.POSITIVE_INFINITY;
      for (const id of corners) {
        const nd = network.nodes[id] as UnaNodeData;
        const d = Math.hypot(nd.x - blockCx, nd.y - blockCy);
        if (d < bestDist - 1e-12 || (Math.abs(d - bestDist) <= 1e-12 && id < cornerNode)) {
          bestDist = d; cornerNode = id;
        }
      }
      blocks.push({ index: row * blocksX + col, col, row, cx: blockCx, cy: blockCy, score, cornerNode });
    }
  }

  const ranked = [...blocks].sort((a, b) => b.score - a.score || a.index - b.index);
  const spacedVs = (candidate: Block, chosen: Block[]) =>
    chosen.every((other) => Math.abs(candidate.col - other.col) > 1 || Math.abs(candidate.row - other.row) > 1);

  const anchorLimit = Math.min(anchorWanted, blockCount);
  const anchorBlocks: Block[] = [];
  for (const cand of ranked) {
    if (anchorBlocks.length >= anchorLimit) break;
    if (spacedVs(cand, anchorBlocks)) anchorBlocks.push(cand);
  }
  for (const cand of ranked) {
    if (anchorBlocks.length >= anchorLimit) break;
    if (!anchorBlocks.includes(cand)) anchorBlocks.push(cand);
  }
  const anchorSet = new Set(anchorBlocks.map((b) => b.index));

  const plazaLimit =
    anchorLimit === 0
      ? Math.min(2, Math.max(0, blockCount - 1))
      : Math.min(anchorLimit, Math.max(0, blockCount - anchorLimit));
  const plazaBlocks: Block[] = [];
  for (const cand of ranked) {
    if (plazaBlocks.length >= plazaLimit) break;
    if (anchorSet.has(cand.index)) continue;
    if (spacedVs(cand, [...anchorBlocks, ...plazaBlocks])) plazaBlocks.push(cand);
  }
  for (const cand of ranked) {
    if (plazaBlocks.length >= plazaLimit) break;
    if (!anchorSet.has(cand.index) && !plazaBlocks.includes(cand)) plazaBlocks.push(cand);
  }
  const plazaSet = new Set(plazaBlocks.map((b) => b.index));

  // Footprints first so whole-floor scaling can hit the FAR target.
  const footprintOf = (kind: UnaBuilding["kind"]) =>
    kind === "anchor" ? { w: cellW * 0.88, d: cellD * 0.88 }
    : kind === "plaza" ? { w: cellW * 0.8, d: cellD * 0.8 }
    : { w: cellW * 0.7, d: cellD * 0.7 };

  const kinds: Array<{ block: Block; kind: UnaBuilding["kind"] }> = blocks.map((block) => ({
    block,
    kind: anchorSet.has(block.index) ? "anchor" : plazaSet.has(block.index) ? "plaza" : "retail",
  }));
  const builtFootprint = kinds
    .filter((k) => k.kind !== "plaza")
    .reduce((s, k) => { const f = footprintOf(k.kind); return s + f.w * f.d; }, 0);
  const floors = builtFootprint > 0
    ? Math.min(MAX_FLOORS, Math.max(1, Math.round((targetFar * siteArea) / builtFootprint)))
    : 1;

  const buildings: UnaBuilding[] = kinds.map(({ block, kind }) => {
    const f = footprintOf(kind);
    const buildingFloors = kind === "plaza" ? 0 : floors;
    const height = kind === "plaza" ? 0.35 : buildingFloors * FLOOR_HEIGHT;
    return {
      kind,
      blockIndex: block.index,
      col: block.col,
      row: block.row,
      center: { x: block.cx, y: block.cy },
      nodeId: block.cornerNode,
      width: f.w,
      depth: f.d,
      height,
      floors: buildingFloors,
      floorArea: kind === "plaza" ? 0 : f.w * f.d * buildingFloors,
      score: block.score,
    };
  });

  const totalFloorArea = buildings.reduce((s, b) => s + b.floorArea, 0);
  const achievedFar = siteArea > 0 ? totalFloorArea / siteArea : 0;

  const parts: TriMeshData[] = buildings.map((b) => {
    const box = makeBox(b.width, b.depth, b.height, { x: b.center.x, y: b.center.y, z: b.height / 2 });
    box.name = b.kind === "anchor" ? "Anchor Hub" : b.kind === "plaza" ? "Public Plaza" : "Retail Podium";
    box.layer = b.kind === "anchor" ? "Anchors" : b.kind === "plaza" ? "Plazas" : "Retail";
    box.color = b.kind === "anchor" ? [196, 116, 64] : b.kind === "plaza" ? [168, 176, 160] : [190, 178, 150];
    return box;
  });
  const mesh = parts.length > 0 ? mergeMeshes(parts, "Commercial Cluster") : emptyMeshData("Commercial Cluster");
  mesh.color = [196, 150, 96];

  const heatmapMesh = unaHeatmapMesh(network, nodeScores, {
    nx,
    ny,
    height: Math.max(2, Math.min(14, width * 0.03)),
    name: "Commercial Cluster Heatmap",
  });

  return {
    network,
    mesh,
    heatmapMesh,
    buildings,
    anchors: buildings.filter((b) => b.kind === "anchor"),
    retail: buildings.filter((b) => b.kind === "retail"),
    plazas: buildings.filter((b) => b.kind === "plaza"),
    gravity,
    betweenness,
    reach,
    scores: nodeScores,
    anchorNodeIds: buildings.filter((b) => b.kind === "anchor").map((b) => b.nodeId),
    plazaNodeIds: buildings.filter((b) => b.kind === "plaza").map((b) => b.nodeId),
    width,
    depth,
    siteArea,
    targetFar,
    achievedFar,
    totalFloorArea,
    anchorCount: buildings.filter((b) => b.kind === "anchor").length,
    plazaCount: buildings.filter((b) => b.kind === "plaza").length,
  };
}

/** Convenience alias returning only the cluster mesh. */
export function generateCommercialClusterMesh(options: CommercialClusterOptions = {}): TriMeshData {
  return generateCommercialCluster(options).mesh;
}

/** Heatmap mesh for a generated cluster (gravity+betweenness score surface). */
export function commercialClusterHeatmapMesh(result: CommercialClusterResult): TriMeshData {
  return result.heatmapMesh;
}

/* ===================================================================== */
/* Plug-in manifest                                                       */
/* ===================================================================== */

export const MIT_UNA_PLUGIN_ID = "mit-una";

export const mitUnaManifest: PluginManifest = {
  id: MIT_UNA_PLUGIN_ID,
  name: "MIT Urban Network Analysis",
  version: "1.0.0",
  author: "MIT City Form Lab (OpenRhino port)",
  description:
    "Urban Network Analysis toolbox: Dijkstra reach, gravity, betweenness, closeness/straightness and Huff patronage on pedestrian networks, plus the automatic gravity+betweenness commercial-cluster 3D generator with heatmap mesh.",
  kind: "official",
  commands: ["CommercialCluster", "UnaAnalyze"],
  nodes: [
    "math.una_reach_gravity",
    "math.una_betweenness",
    "math.una_closeness_straightness",
    "math.una_huff_patronage",
    "solid.commercial_cluster",
    "solid.heatmap_grid",
  ],
  citations: [
    {
      label: "Sevtsuk, A. & Mekonnen, M. (2012). Urban Network Analysis. A New Toolbox for Measuring How Urban Pedestrian and Cycling Networks Connect. NETCOM.",
      url: "https://una.cityform.mit.edu/",
    },
    {
      label: "MIT City Form Lab — Urban Network Analysis (UNA) Toolbox",
      url: "https://una.cityform.mit.edu/",
    },
  ],
  homepage: "https://una.cityform.mit.edu/",
};

export const mitUnaPlugin: OpenRhinoPlugin = { manifest: mitUnaManifest };

export default mitUnaPlugin;
