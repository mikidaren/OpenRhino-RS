/*
 * Wave R8-1B: Rhino 8 `ShrinkWrap`, `ClippingSections` / `ClippingDrawings`
 * and `AutoCPlane` — client-side geometry helpers for the browser preview.
 *
 * - `shrinkWrapMeshes` voxelizes the source meshes on a grid whose cell
 *   size is `edgeLen`, classifies each cell centre with a ray-cast parity
 *   test, and emits the exposed voxel faces as one watertight mesh.
 *   A positive `offset` expands the wrap (the parity test point is moved
 *   toward the source centroid by that amount for every source mesh).
 * - `extractClippingSectionDrawing` intersects every triangle with a
 *   plane, chains the segments into cut curves (the same geometry as
 *   `computeSectionCurves` in drafting.ts) and renders them as an SVG
 *   drawing in the section plane's local (u, v) coordinates.
 * - `computeAutoCPlane` builds the Plane of a picked triangle (or the
 *   largest triangle when no pick is supplied), mirroring Rhino's
 *   object-snap AutoCPlane behaviour.
 */
import type { CurveData, Plane, TriMeshData, Vec3 } from "../types/blueprint";
import type { CPlaneState } from "./cplane";
import { computeSectionCurves } from "./drafting";

type Pt = [number, number, number];

/* ------------------------------------------------------------ vec helpers */

const v3 = (x: number, y: number, z: number): Vec3 => ({ x, y, z });
const add = (a: Vec3, b: Vec3): Vec3 => v3(a.x + b.x, a.y + b.y, a.z + b.z);
const sub = (a: Vec3, b: Vec3): Vec3 => v3(a.x - b.x, a.y - b.y, a.z - b.z);
const mul = (a: Vec3, s: number): Vec3 => v3(a.x * s, a.y * s, a.z * s);
const dot = (a: Vec3, b: Vec3): number => a.x * b.x + a.y * b.y + a.z * b.z;
const cross = (a: Vec3, b: Vec3): Vec3 =>
  v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
const len = (a: Vec3): number => Math.hypot(a.x, a.y, a.z);
function norm(a: Vec3, fallback: Vec3 = v3(0, 0, 1)): Vec3 {
  const l = len(a);
  return Number.isFinite(l) && l > 1e-12 ? mul(a, 1 / l) : { ...fallback };
}
const toPt = (p: Vec3): Pt => [p.x, p.y, p.z];
const fromPt = (p: Pt): Vec3 => v3(p[0], p[1], p[2]);
const fmt = (n: number): string => (Number.isFinite(n) ? n.toFixed(3) : "0.000");

/** Stable orthonormal basis (x, y) for a unit normal, x kept as up-hint-perpendicular. */
function basisForNormal(n: Vec3): { xAxis: Vec3; yAxis: Vec3 } {
  const hint = Math.abs(n.z) < 0.9 ? v3(0, 0, 1) : v3(0, 1, 0);
  const xAxis = norm(cross(hint, n), v3(1, 0, 0));
  const yAxis = norm(cross(n, xAxis), v3(0, 1, 0));
  return { xAxis, yAxis };
}

/** Iterate triangles of a mesh as vertex-index triples. */
function meshTriangles(mesh: TriMeshData): [number, number, number][] {
  const tris: [number, number, number][] = [];
  const idx = mesh.indices ?? [];
  if (idx.length >= 3) {
    for (let i = 0; i + 2 < idx.length; i += 3) {
      const a = idx[i] as number;
      const b = idx[i + 1] as number;
      const c = idx[i + 2] as number;
      if (a !== undefined && b !== undefined && c !== undefined) tris.push([a, b, c]);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) tris.push([i, i + 1, i + 2]);
  }
  return tris;
}

function vertex(mesh: TriMeshData, i: number): Vec3 {
  const p = mesh.positions[i] ?? [0, 0, 0];
  return v3(p[0] ?? 0, p[1] ?? 0, p[2] ?? 0);
}

function meshBounds(meshes: TriMeshData[]): { min: Pt; max: Pt } | null {
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  let found = false;
  for (const mesh of meshes) {
    for (const p of mesh.positions) {
      for (let i = 0; i < 3; i += 1) {
        const value = p[i] as number;
        if (!Number.isFinite(value)) continue;
        found = true;
        if (value < (min[i] as number)) min[i] = value;
        if (value > (max[i] as number)) max[i] = value;
      }
    }
  }
  return found ? { min, max } : null;
}

/** Ray (+X) / triangle parity test: is `point` inside this (closed) mesh?
 *  Hits are clustered by distance first, so a ray passing exactly through a
 *  shared triangle edge (counted once per adjacent triangle) still yields a
 *  single crossing instead of flipping the parity. */
function pointInMesh(point: Pt, tris: [number, number, number][], positions: Pt[]): boolean {
  const px = point[0];
  const py = point[1];
  const pz = point[2];
  const hitDistances: number[] = [];
  for (const [ia, ib, ic] of tris) {
    const a = positions[ia];
    const b = positions[ib];
    const c = positions[ic];
    if (!a || !b || !c) continue;
    // Cheap y/z slab reject before the full Möller–Trumbore test.
    const minY = Math.min(a[1], b[1], c[1]);
    const maxY = Math.max(a[1], b[1], c[1]);
    if (py < minY || py > maxY) continue;
    const minZ = Math.min(a[2], b[2], c[2]);
    const maxZ = Math.max(a[2], b[2], c[2]);
    if (pz < minZ || pz > maxZ) continue;

    const e1x = b[0] - a[0];
    const e1y = b[1] - a[1];
    const e1z = b[2] - a[2];
    const e2x = c[0] - a[0];
    const e2y = c[1] - a[1];
    const e2z = c[2] - a[2];
    // Ray direction d = (1, 0, 0); pvec = d x e2 = (0, -e2z, e2y).
    const pvx = 0;
    const pvy = -e2z;
    const pvz = e2y;
    const det = e1x * pvx + e1y * pvy + e1z * pvz;
    if (Math.abs(det) < 1e-12) continue;
    const invDet = 1 / det;
    const tx = px - a[0];
    const ty = py - a[1];
    const tz = pz - a[2];
    const u = (tx * pvx + ty * pvy + tz * pvz) * invDet;
    if (u < -1e-9 || u > 1 + 1e-9) continue;
    // qvec = tvec x e1
    const qx = ty * e1z - tz * e1y;
    const qy = tz * e1x - tx * e1z;
    const qz = tx * e1y - ty * e1x;
    const v = (1 * qx + 0 * qy + 0 * qz) * invDet;
    if (v < -1e-9 || u + v > 1 + 1e-9) continue;
    const t = (e2x * qx + e2y * qy + e2z * qz) * invDet;
    if (t > 1e-7) hitDistances.push(t);
  }
  hitDistances.sort((a, b) => a - b);
  let crossings = 0;
  let lastT = -Infinity;
  for (const t of hitDistances) {
    if (t - lastT > 1e-5) crossings += 1;
    lastT = t;
  }
  return crossings % 2 === 1;
}

/* --------------------------------------------------------------- ShrinkWrap */

const SHRINK_WRAP_GRID_CAP = 48;

/** Axis-aligned box mesh (fallback wrap for open / degenerate sources). */
function boxMesh(min: Pt, max: Pt, name: string, layer: string, color: [number, number, number]): TriMeshData {
  const corners: Pt[] = [
    [min[0], min[1], min[2]],
    [max[0], min[1], min[2]],
    [max[0], max[1], min[2]],
    [min[0], max[1], min[2]],
    [min[0], min[1], max[2]],
    [max[0], min[1], max[2]],
    [max[0], max[1], max[2]],
    [min[0], max[1], max[2]],
  ];
  const quads: [number, number, number, number][] = [
    [0, 3, 2, 1], // -Z (winding fixed below by normals check is unnecessary: faces listed CCW-out)
    [4, 5, 6, 7], // +Z
    [0, 1, 5, 4], // -Y
    [2, 3, 7, 6], // +Y
    [1, 2, 6, 5], // +X
    [0, 4, 7, 3], // -X
  ];
  const indices: number[] = [];
  for (const [a, b, c, d] of quads) indices.push(a, b, c, a, c, d);
  const positions = corners;
  const normals: Pt[] = positions.map(() => [0, 0, 1]);
  // Accumulate face normals.
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = positions[indices[i] as number] as Pt;
    const b = positions[indices[i + 1] as number] as Pt;
    const c = positions[indices[i + 2] as number] as Pt;
    const n = cross(sub(fromPt(b), fromPt(a)), sub(fromPt(c), fromPt(a)));
    for (const vi of [indices[i] as number, indices[i + 1] as number, indices[i + 2] as number]) {
      const acc = normals[vi] as Pt;
      acc[0] += n.x;
      acc[1] += n.y;
      acc[2] += n.z;
    }
  }
  const fixedNormals = normals.map((n) => {
    const v = norm(fromPt(n), v3(0, 0, 1));
    return toPt(v);
  });
  const edgeSet = new Set<string>();
  const edges: Pt[] = [];
  const pushEdge = (ia: number, ib: number) => {
    const key = ia < ib ? `${ia}_${ib}` : `${ib}_${ia}`;
    if (edgeSet.has(key)) return;
    edgeSet.add(key);
    edges.push([...(positions[ia] as Pt)] as Pt, [...(positions[ib] as Pt)] as Pt);
  };
  for (let i = 0; i + 2 < indices.length; i += 3) {
    pushEdge(indices[i] as number, indices[i + 1] as number);
    pushEdge(indices[i + 1] as number, indices[i + 2] as number);
    pushEdge(indices[i + 2] as number, indices[i] as number);
  }
  return {
    id: "",
    name,
    layer,
    color: [...color] as [number, number, number],
    positions: positions.map((p) => [...p] as Pt),
    normals: fixedNormals,
    indices,
    edges,
  };
}

/**
 * Rhino 8 `ShrinkWrap` (browser approximation): build one tight, watertight
 * voxel-surface mesh around every source mesh.
 *
 * @param meshes  source meshes to wrap (all of them are enclosed together)
 * @param edgeLen target edge length of the wrap grid; larger = coarser/fewer
 *                triangles. Defaults to ~1/20 of the bounding-box diagonal.
 * @param offset  positive values grow the wrap, negative shrink it (default 0)
 */
export function shrinkWrapMeshes(meshes: TriMeshData[], edgeLen?: number, offset?: number): TriMeshData {
  const first = meshes[0];
  const layer = first?.layer || "Default";
  const color = (first?.color ? [...first.color] : [170, 175, 182]) as [number, number, number];
  const bounds = meshBounds(meshes.filter((m) => m.positions.length > 0));
  if (!bounds) {
    return { id: "", name: "ShrinkWrap", layer, color, positions: [], normals: [], indices: [], edges: [] };
  }
  const size: Pt = [
    bounds.max[0] - bounds.min[0],
    bounds.max[1] - bounds.min[1],
    bounds.max[2] - bounds.min[2],
  ];
  const diagonal = Math.hypot(size[0], size[1], size[2]);
  const off = Number.isFinite(offset) ? (offset as number) : 0;
  if (diagonal <= 1e-9) {
    const grow = Math.abs(off) + 1e-3;
    return boxMesh(
      [bounds.min[0] - grow, bounds.min[1] - grow, bounds.min[2] - grow],
      [bounds.max[0] + grow, bounds.max[1] + grow, bounds.max[2] + grow],
      "ShrinkWrap",
      layer,
      color,
    );
  }
  const requestedEdge =
    Number.isFinite(edgeLen) && (edgeLen as number) > 0 ? (edgeLen as number) : diagonal / 20;
  const pad = requestedEdge + Math.abs(off) + diagonal * 1e-6;
  const domainMin: Pt = [bounds.min[0] - pad, bounds.min[1] - pad, bounds.min[2] - pad];
  const domainSize: Pt = [size[0] + pad * 2, size[1] + pad * 2, size[2] + pad * 2];
  const cells: Pt = [
    Math.min(SHRINK_WRAP_GRID_CAP, Math.max(2, Math.ceil(domainSize[0] / requestedEdge))),
    Math.min(SHRINK_WRAP_GRID_CAP, Math.max(2, Math.ceil(domainSize[1] / requestedEdge))),
    Math.min(SHRINK_WRAP_GRID_CAP, Math.max(2, Math.ceil(domainSize[2] / requestedEdge))),
  ];
  const cell: Pt = [domainSize[0] / cells[0], domainSize[1] / cells[1], domainSize[2] / cells[2]];
  const half: Pt = [cell[0] / 2, cell[1] / 2, cell[2] / 2];

  interface Source {
    tris: [number, number, number][];
    positions: Pt[];
    center: Pt;
    min: Pt;
    max: Pt;
  }
  const sources: Source[] = [];
  for (const mesh of meshes) {
    if (mesh.positions.length === 0) continue;
    const b = meshBounds([mesh]);
    if (!b) continue;
    sources.push({
      tris: meshTriangles(mesh),
      positions: mesh.positions.map((p) => [p[0] ?? 0, p[1] ?? 0, p[2] ?? 0] as Pt),
      center: [(b.min[0] + b.max[0]) / 2, (b.min[1] + b.max[1]) / 2, (b.min[2] + b.max[2]) / 2],
      min: b.min,
      max: b.max,
    });
  }
  if (sources.length === 0) {
    return { id: "", name: "ShrinkWrap", layer, color, positions: [], normals: [], indices: [], edges: [] };
  }

  const [nx, ny, nz] = cells;
  const inside = new Uint8Array(nx * ny * nz);
  const idxOf = (i: number, j: number, k: number): number => (k * ny + j) * nx + i;
  for (let k = 0; k < nz; k += 1) {
    const cz = domainMin[2] + (k + 0.5) * cell[2];
    for (let j = 0; j < ny; j += 1) {
      const cy = domainMin[1] + (j + 0.5) * cell[1];
      for (let i = 0; i < nx; i += 1) {
        const cx = domainMin[0] + (i + 0.5) * cell[0];
        let hit = false;
        for (const src of sources) {
          // Offset test point toward this source's centre (positive offset
          // therefore classifies a shell of outside points as "inside").
          let tx = cx;
          let ty = cy;
          let tz = cz;
          if (off !== 0) {
            const dx = cx - src.center[0];
            const dy = cy - src.center[1];
            const dz = cz - src.center[2];
            const dl = Math.hypot(dx, dy, dz);
            if (dl > 1e-12) {
              tx = cx - (dx / dl) * off;
              ty = cy - (dy / dl) * off;
              tz = cz - (dz / dl) * off;
            }
          }
          if (
            tx < src.min[0] - Math.abs(off) - 1e-9 ||
            tx > src.max[0] + Math.abs(off) + 1e-9 ||
            ty < src.min[1] - Math.abs(off) - 1e-9 ||
            ty > src.max[1] + Math.abs(off) + 1e-9 ||
            tz < src.min[2] - Math.abs(off) - 1e-9 ||
            tz > src.max[2] + Math.abs(off) + 1e-9
          ) {
            continue;
          }
          if (pointInMesh([tx, ty, tz], src.tris, src.positions)) {
            hit = true;
            break;
          }
        }
        inside[idxOf(i, j, k)] = hit ? 1 : 0;
      }
    }
  }

  // No interior voxels (e.g. a single open sheet): fall back to the bbox box
  // grown by the offset so the caller still gets a usable wrap solid.
  if (!inside.includes(1)) {
    return boxMesh(
      [bounds.min[0] - off, bounds.min[1] - off, bounds.min[2] - off],
      [bounds.max[0] + off, bounds.max[1] + off, bounds.max[2] + off],
      "ShrinkWrap",
      layer,
      color,
    );
  }

  const positions: Pt[] = [];
  const vertMap = new Map<string, number>();
  const vertIndex = (x: number, y: number, z: number): number => {
    const key = `${x.toFixed(4)},${y.toFixed(4)},${z.toFixed(4)}`;
    const existing = vertMap.get(key);
    if (existing !== undefined) return existing;
    const next = positions.length;
    vertMap.set(key, next);
    positions.push([x, y, z]);
    return next;
  };
  const indices: number[] = [];
  const isInside = (i: number, j: number, k: number): boolean =>
    i >= 0 && i < nx && j >= 0 && j < ny && k >= 0 && k < nz && inside[idxOf(i, j, k)] === 1;

  // Corner offsets per exposed direction, ordered CCW seen from outside.
  type DirSpec = { di: number; dj: number; dk: number; corners: [number, number, number][] };
  const dirs: DirSpec[] = [
    { di: 1, dj: 0, dk: 0, corners: [[1, -1, -1], [1, 1, -1], [1, 1, 1], [1, -1, 1]] },
    { di: -1, dj: 0, dk: 0, corners: [[-1, 1, -1], [-1, -1, -1], [-1, -1, 1], [-1, 1, 1]] },
    { di: 0, dj: 1, dk: 0, corners: [[1, 1, -1], [-1, 1, -1], [-1, 1, 1], [1, 1, 1]] },
    { di: 0, dj: -1, dk: 0, corners: [[-1, -1, -1], [1, -1, -1], [1, -1, 1], [-1, -1, 1]] },
    { di: 0, dj: 0, dk: 1, corners: [[-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]] },
    { di: 0, dj: 0, dk: -1, corners: [[1, -1, -1], [-1, -1, -1], [-1, 1, -1], [1, 1, -1]] },
  ];
  for (let k = 0; k < nz; k += 1) {
    const cz = domainMin[2] + (k + 0.5) * cell[2];
    for (let j = 0; j < ny; j += 1) {
      const cy = domainMin[1] + (j + 0.5) * cell[1];
      for (let i = 0; i < nx; i += 1) {
        if (inside[idxOf(i, j, k)] !== 1) continue;
        const cx = domainMin[0] + (i + 0.5) * cell[0];
        for (const dir of dirs) {
          if (isInside(i + dir.di, j + dir.dj, k + dir.dk)) continue;
          const quad = dir.corners.map(([sx, sy, sz]) =>
            vertIndex(cx + sx * half[0], cy + sy * half[1], cz + sz * half[2]),
          );
          indices.push(quad[0] as number, quad[1] as number, quad[2] as number);
          indices.push(quad[0] as number, quad[2] as number, quad[3] as number);
        }
      }
    }
  }

  const normalsAcc: Vec3[] = positions.map(() => v3(0, 0, 0));
  for (let t = 0; t + 2 < indices.length; t += 3) {
    const ia = indices[t] as number;
    const ib = indices[t + 1] as number;
    const ic = indices[t + 2] as number;
    const pa = fromPt(positions[ia] as Pt);
    const pb = fromPt(positions[ib] as Pt);
    const pc = fromPt(positions[ic] as Pt);
    const n = cross(sub(pb, pa), sub(pc, pa));
    for (const vi of [ia, ib, ic]) {
      const acc = normalsAcc[vi] as Vec3;
      acc.x += n.x;
      acc.y += n.y;
      acc.z += n.z;
    }
  }
  const normals: Pt[] = normalsAcc.map((n) => toPt(norm(n)));

  const edgeSet = new Set<string>();
  const edges: Pt[] = [];
  const pushEdge = (ia: number, ib: number) => {
    const key = ia < ib ? `${ia}_${ib}` : `${ib}_${ia}`;
    if (edgeSet.has(key)) return;
    edgeSet.add(key);
    edges.push([...(positions[ia] as Pt)] as Pt, [...(positions[ib] as Pt)] as Pt);
  };
  for (let t = 0; t + 2 < indices.length; t += 3) {
    pushEdge(indices[t] as number, indices[t + 1] as number);
    pushEdge(indices[t + 1] as number, indices[t + 2] as number);
    pushEdge(indices[t + 2] as number, indices[t] as number);
  }

  return { id: "", name: "ShrinkWrap", layer, color, positions, normals, indices, edges };
}

/* --------------------------------------------------- ClippingSection state */

export interface ClippingSectionState {
  id: string;
  name: string;
  /** Point on the section plane. */
  origin: Vec3;
  /** Unit plane normal (the side the section "looks" toward). */
  normal: Vec3;
  xAxis: Vec3;
  yAxis: Vec3;
  /** Whether the plane currently cuts the model. */
  enabled: boolean;
  /** Whether the plane frame is shown in the viewport. */
  visible: boolean;
  /** Whether the linked drawing (cut curves) is shown live. */
  showDrawing: boolean;
  flip: boolean;
  selected?: boolean;
  cutCurves: CurveData[];
  svg: string;
  /** Scene-curve ids created by ExtractClippingSections for this section. */
  extractedCurveIds: string[];
  meshIds: string[];
  createdAt: number;
}

export interface ClippingSectionDrawing {
  cutCurves: CurveData[];
  svg: string;
}

let sectionSeq = 0;

/** Create an empty clipping-section state for `origin`/`normal`. */
export function createClippingSection(
  origin: Vec3,
  normal: Vec3,
  name?: string,
  id?: string,
): ClippingSectionState {
  const n = norm(normal, v3(0, 0, 1));
  const { xAxis, yAxis } = basisForNormal(n);
  sectionSeq += 1;
  return {
    id: id ?? `clipping-section-${sectionSeq}-${Math.floor(Math.random() * 1e6)}`,
    name: name?.trim() ? name.trim() : `Section ${sectionSeq}`,
    origin: { ...origin },
    normal: n,
    xAxis,
    yAxis,
    enabled: true,
    visible: true,
    showDrawing: false,
    flip: false,
    cutCurves: [],
    svg: "",
    extractedCurveIds: [],
    meshIds: [],
    createdAt: Date.now(),
  };
}

/** Section state from an axis/position/flip description (legacy ClippingPlane shape). */
export function createClippingSectionFromAxis(
  axis: "x" | "y" | "z",
  position: number,
  flip = false,
  name?: string,
): ClippingSectionState {
  const unit: Record<typeof axis, Vec3> = { x: v3(1, 0, 0), y: v3(0, 1, 0), z: v3(0, 0, 1) };
  const axisVec = unit[axis];
  const pos = Number.isFinite(position) ? position : 0;
  const state = createClippingSection(mul(axisVec, pos), mul(axisVec, flip ? 1 : -1), name);
  state.flip = flip;
  return state;
}

/** The section plane as a Rhino `Plane`. */
export function clippingSectionPlane(state: ClippingSectionState): Plane {
  return {
    origin: { ...state.origin },
    x_axis: { ...state.xAxis },
    y_axis: { ...state.yAxis },
    normal: { ...state.normal },
  };
}

/** Four frame corners (CCW) of a `size` x `size` square centred on the section. */
export function clippingSectionFrameCorners(state: ClippingSectionState, size: number): Vec3[] {
  const half = (Number.isFinite(size) && size > 0 ? size : 60) / 2;
  const corners: [number, number][] = [
    [-half, -half],
    [half, -half],
    [half, half],
    [-half, half],
  ];
  return corners.map(([u, v]) =>
    add(state.origin, add(mul(state.xAxis, u), mul(state.yAxis, v))),
  );
}

function svgFromCutCurves(curves: CurveData[], origin: Vec3, xAxis: Vec3, yAxis: Vec3): string {
  const polylines: [number, number][][] = [];
  let minU = Infinity;
  let maxU = -Infinity;
  let minV = Infinity;
  let maxV = -Infinity;
  for (const curve of curves) {
    const pts: [number, number][] = [];
    for (const p of curve.points) {
      const rel = sub(p, origin);
      const u = dot(rel, xAxis);
      const v = dot(rel, yAxis);
      pts.push([u, v]);
      if (u < minU) minU = u;
      if (u > maxU) maxU = u;
      if (v < minV) minV = v;
      if (v > maxV) maxV = v;
    }
    if (pts.length >= 2) polylines.push(pts);
  }
  if (!Number.isFinite(minU) || polylines.length === 0) {
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1" width="100%" height="100%" preserveAspectRatio="xMidYMid meet">\n</svg>`;
  }
  if (maxU - minU < 1e-9) {
    minU -= 0.5;
    maxU += 0.5;
  }
  if (maxV - minV < 1e-9) {
    minV -= 0.5;
    maxV += 0.5;
  }
  const padU = (maxU - minU) * 0.05 + 1e-6;
  const padV = (maxV - minV) * 0.05 + 1e-6;
  const minX = minU - padU;
  // SVG y grows downward: flip v so the drawing reads y-up in the plane basis.
  const minY = -(maxV + padV);
  const width = maxU - minU + padU * 2;
  const height = maxV - minV + padV * 2;
  const paths = polylines
    .map((pts) => {
      const d = pts.map(([u, v], i) => `${i === 0 ? "M" : "L"}${fmt(u)} ${fmt(-v)}`).join(" ");
      return `<path d="${d}" fill="none" stroke="#111" stroke-width="${fmt(width * 0.004)}"/>`;
    })
    .join("\n");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${fmt(minX)} ${fmt(minY)} ${fmt(width)} ${fmt(height)}" width="100%" height="100%" preserveAspectRatio="xMidYMid meet">\n${paths}\n</svg>`;
}

/**
 * Intersect `meshes` with the plane through `origin` along `normal` and
 * return the chained cut curves plus an SVG drawing of the section.
 */
export function extractClippingSectionDrawing(
  meshes: TriMeshData[],
  origin: Vec3,
  normal: Vec3,
): ClippingSectionDrawing {
  const n = norm(normal, v3(0, 0, 1));
  const { xAxis, yAxis } = basisForNormal(n);
  const cutCurves = computeSectionCurves(meshes, { ...origin }, n).map((curve) => ({
    ...curve,
    name: "ClippingSection",
    points: curve.points.map((p) => ({ ...p })),
  }));
  return { cutCurves, svg: svgFromCutCurves(cutCurves, origin, xAxis, yAxis) };
}

/** Flat slice meshes (centroid fans) for every closed cut loop of a section. */
export function extractClippingSliceMeshes(
  meshes: TriMeshData[],
  origin: Vec3,
  normal: Vec3,
  name = "ClippingSlice",
): TriMeshData[] {
  const { cutCurves } = extractClippingSectionDrawing(meshes, origin, normal);
  const slices: TriMeshData[] = [];
  for (const curve of cutCurves) {
    if (!curve.closed || curve.points.length < 3) continue;
    const pts = curve.points;
    // Drop a duplicated closing point for the fan.
    const ring =
      Math.hypot(pts[0].x - pts[pts.length - 1].x, pts[0].y - pts[pts.length - 1].y, pts[0].z - pts[pts.length - 1].z) < 1e-6
        ? pts.slice(0, -1)
        : pts;
    if (ring.length < 3) continue;
    /* Orient the ring CCW around the section normal (Newell polygon normal)
       so the fan faces the section's viewing side. */
    const sectionN = norm(normal, v3(0, 0, 1));
    let newell = v3(0, 0, 0);
    for (let i = 0; i < ring.length; i += 1) {
      newell = add(newell, cross(ring[i] as Vec3, ring[(i + 1) % ring.length] as Vec3));
    }
    const orientedRing = dot(newell, sectionN) < 0 ? [...ring].reverse() : ring;
    ring.length = 0;
    ring.push(...orientedRing);
    const centroid = ring.reduce((acc, p) => add(acc, p), v3(0, 0, 0));
    const centre = mul(centroid, 1 / ring.length);
    const positions: Pt[] = [toPt(centre), ...ring.map(toPt)];
    const n = norm(normal, v3(0, 0, 1));
    const normals: Pt[] = positions.map(() => toPt(n));
    const indices: number[] = [];
    for (let i = 0; i < ring.length; i += 1) {
      indices.push(0, 1 + i, 1 + ((i + 1) % ring.length));
    }
    const edges: Pt[] = [];
    for (let i = 0; i < ring.length; i += 1) {
      edges.push(toPt(ring[i] as Vec3), toPt(ring[(i + 1) % ring.length] as Vec3));
    }
    slices.push({
      id: "",
      name: `${name} ${slices.length + 1}`,
      layer: curve.layer ?? "Default",
      color: [255, 176, 32],
      positions,
      normals,
      indices,
      edges,
    });
  }
  return slices;
}

/** Recompute a section's linked drawing from `meshes` (new state object). */
export function updateClippingSectionDrawing(
  state: ClippingSectionState,
  meshes: TriMeshData[],
): ClippingSectionState {
  const drawing = extractClippingSectionDrawing(meshes, state.origin, state.normal);
  return {
    ...state,
    origin: { ...state.origin },
    normal: { ...state.normal },
    xAxis: { ...state.xAxis },
    yAxis: { ...state.yAxis },
    cutCurves: drawing.cutCurves,
    svg: drawing.svg,
    showDrawing: true,
    meshIds: meshes.map((m) => m.id),
  };
}

/* -------------------------------------------------------------- AutoCPlane */

/**
 * Rhino `AutoCPlane`: the construction plane of a picked face.
 * With a valid `triIndex` the plane is that triangle's plane (origin at its
 * centroid, +X along its first edge); otherwise the largest-area triangle
 * is used. Degenerate meshes fall back to the world XY plane through the
 * bounding-box centre.
 */
export function computeAutoCPlane(mesh: TriMeshData, triIndex?: number): Plane {
  const fallback = (): Plane => {
    const b = meshBounds([mesh]);
    const centre = b
      ? v3((b.min[0] + b.max[0]) / 2, (b.min[1] + b.max[1]) / 2, (b.min[2] + b.max[2]) / 2)
      : v3(0, 0, 0);
    return { origin: centre, x_axis: v3(1, 0, 0), y_axis: v3(0, 1, 0), normal: v3(0, 0, 1) };
  };
  if (!mesh || mesh.positions.length === 0) return fallback();
  const tris = meshTriangles(mesh);
  if (tris.length === 0) return fallback();

  const planeOfTri = (tri: [number, number, number]): Plane | null => {
    const a = vertex(mesh, tri[0]);
    const b = vertex(mesh, tri[1]);
    const c = vertex(mesh, tri[2]);
    const e1 = sub(b, a);
    const e2 = sub(c, a);
    const nRaw = cross(e1, e2);
    if (len(nRaw) < 1e-12) return null;
    const normal = norm(nRaw);
    const xAxis = norm(e1, basisForNormal(normal).xAxis);
    const yAxis = norm(cross(normal, xAxis), v3(0, 1, 0));
    const centroid = mul(add(add(a, b), c), 1 / 3);
    return { origin: centroid, x_axis: xAxis, y_axis: yAxis, normal };
  };

  if (triIndex !== undefined && Number.isFinite(triIndex)) {
    const tri = tris[Math.trunc(triIndex)];
    if (tri) {
      const plane = planeOfTri(tri);
      if (plane) return plane;
    }
  }
  let best: Plane | null = null;
  let bestArea2 = -1;
  for (const tri of tris) {
    const plane = planeOfTri(tri);
    if (!plane) continue;
    const a = vertex(mesh, tri[0]);
    const b = vertex(mesh, tri[1]);
    const c = vertex(mesh, tri[2]);
    const area2 = len(cross(sub(b, a), sub(c, a)));
    if (area2 > bestArea2) {
      bestArea2 = area2;
      best = plane;
    }
  }
  return best ?? fallback();
}

/** Convert a Rhino `Plane` into the viewport `CPlaneState` shape. */
export function planeToCPlaneState(plane: Plane, name = "AutoCPlane"): CPlaneState {
  const xAxis = norm(plane.x_axis, v3(1, 0, 0));
  const yAxisRaw = norm(plane.y_axis, v3(0, 1, 0));
  const normal = norm(plane.normal, cross(xAxis, yAxisRaw));
  const yAxis = norm(cross(normal, xAxis), yAxisRaw);
  return {
    name,
    origin: toPt(plane.origin),
    xAxis: toPt(xAxis),
    yAxis: toPt(yAxis),
  };
}
