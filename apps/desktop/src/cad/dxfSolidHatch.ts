import { ShapeUtils, Vector2 } from "three";
import { ocsBasis } from "./dxfCircularSamples";
import type { Pt } from "../core/geometry/math";
import { addEdge, addTri } from "../core/geometry/meshBuilders";
import type { TriMeshData } from "../types/blueprint";

type Token = { code: number; value: string };

export interface HatchMeshData {
  positions: Pt[];
  edges: Pt[];
  /** Present when triangulation fails on a messy loop; renders closed boundaries instead of dropping the hatch. */
  fallbackLoops?: Pt[][];
}

const MAX_HATCH_VERTICES = 65_536;
const TAU = Math.PI * 2;

function dot3(a: Pt, b: Pt): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function normalizeNormal(n?: Pt): Pt | null {
  if (!n) return [0, 0, 1];
  if (!Array.isArray(n) || n.length < 3 || !n.every(Number.isFinite)) return null;
  const len = Math.hypot(n[0], n[1], n[2]);
  if (!Number.isFinite(len) || len < 1e-12) return null;
  return [n[0] / len, n[1] / len, n[2] / len];
}

function signedArea2D(ring: Array<[number, number]>): number {
  let area = 0;
  for (let i = 0; i < ring.length; i++) {
    const a = ring[i];
    const b = ring[(i + 1) % ring.length];
    area += a[0] * b[1] - b[0] * a[1];
  }
  return area * 0.5;
}

function pointInRing2D(pt: [number, number], ring: Array<[number, number]>): boolean {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const xi = ring[i][0], yi = ring[i][1];
    const xj = ring[j][0], yj = ring[j][1];
    const intersect = (yi > pt[1]) !== (yj > pt[1]) &&
      pt[0] < ((xj - xi) * (pt[1] - yi)) / (yj - yi + 1e-30) + xi;
    if (intersect) inside = !inside;
  }
  return inside;
}

function dedupeRing(raw: Pt[]): Pt[] {
  const out: Pt[] = [];
  if (!Array.isArray(raw)) return out;
  for (const p of raw) {
    if (!Array.isArray(p) || p.length < 3 || !p.every(Number.isFinite)) continue;
    const prev = out[out.length - 1];
    if (!prev || Math.hypot(p[0] - prev[0], p[1] - prev[1], p[2] - prev[2]) > 1e-9) {
      out.push(p);
    }
  }
  while (out.length > 2) {
    const a = out[0], b = out[out.length - 1];
    if (Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]) <= 1e-9) out.pop();
    else break;
  }
  return out;
}

function sampleBulge(p1: [number, number], p2: [number, number], bulge: number, z: number, segs = 12): Pt[] {
  if (!Number.isFinite(bulge) || !Number.isFinite(z)) return [];
  if (!Array.isArray(p1) || !Array.isArray(p2) || p1.length < 2 || p2.length < 2) return [];
  if (![p1[0], p1[1], p2[0], p2[1]].every(Number.isFinite)) return [];
  const dx = p2[0] - p1[0], dy = p2[1] - p1[1];
  const chord = Math.hypot(dx, dy);
  if (chord < 1e-12 || Math.abs(bulge) < 1e-9) return [];
  const sweep = 4 * Math.atan(bulge);
  const h = (1 / bulge - bulge) * 0.25;
  if (!Number.isFinite(h) || !Number.isFinite(sweep)) return [];
  const cx = (p1[0] + p2[0]) * 0.5 - dy * h;
  const cy = (p1[1] + p2[1]) * 0.5 + dx * h;
  const radius = Math.hypot(chord * 0.5, chord * h);
  if (!Number.isFinite(radius) || radius <= 0 || !Number.isFinite(cx) || !Number.isFinite(cy)) return [];
  const a0 = Math.atan2(p1[1] - cy, p1[0] - cx);
  const out: Pt[] = [];
  const steps = Math.max(1, Math.min(segs, 1000));
  for (let k = 1; k < steps; k++) {
    const a = a0 + (sweep * k) / steps;
    const x = cx + radius * Math.cos(a);
    const y = cy + radius * Math.sin(a);
    if (Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z)) out.push([x, y, z]);
  }
  return out;
}

/**
 * Triangulate arbitrary planar hatch loops (any number of loops/holes/islands,
 * any OCS normal). Falls back to `fallbackLoops` if earcut rejects a messy loop
 * so the hatch boundary remains visible and selectable.
 */
export function triangulateHatchLoops(loops: Pt[][], normal?: Pt): HatchMeshData | null {
  if (!Array.isArray(loops)) return null;
  const cleaned = loops.map(dedupeRing).filter((r) => r.length >= 3);
  if (!cleaned.length) return null;
  const totalVerts = cleaned.reduce((acc, r) => acc + r.length, 0);
  if (totalVerts > MAX_HATCH_VERTICES) {
    return { positions: [], edges: [], fallbackLoops: cleaned };
  }

  const unitN = normalizeNormal(normal);
  if (!unitN) return null;
  const [u, v] = ocsBasis(unitN);
  const origin = cleaned[0][0];
  const rel = (p: Pt): Pt => [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];

  const proj2D = cleaned.map((ring) =>
    ring.map((p): [number, number] => {
      const r = rel(p);
      return [dot3(r, u), dot3(r, v)];
    }),
  );

  // Classify loops by even-odd containment depth:
  // even depth => outer contour (island); odd depth => hole inside nearest enclosing outer.
  const depths = proj2D.map((ring, i) => {
    let d = 0;
    const probe = ring[0];
    for (let j = 0; j < proj2D.length; j++) {
      if (i === j) continue;
      if (Math.abs(signedArea2D(proj2D[j])) > Math.abs(signedArea2D(ring)) && pointInRing2D(probe, proj2D[j])) {
        d++;
      }
    }
    return d;
  });

  const mesh: TriMeshData = {
    id: "",
    name: "",
    layer: "",
    color: [0, 0, 0],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };

  const outers = proj2D.map((_, i) => i).filter((i) => depths[i] % 2 === 0);
  const holesByOuter = new Map<number, number[]>();
  for (const oi of outers) holesByOuter.set(oi, []);

  for (let i = 0; i < proj2D.length; i++) {
    if (depths[i] % 2 === 1) {
      let bestOuter = -1;
      let bestArea = Infinity;
      for (const oi of outers) {
        if (depths[oi] !== depths[i] - 1) continue;
        const area = Math.abs(signedArea2D(proj2D[oi]));
        if (area < bestArea && pointInRing2D(proj2D[i][0], proj2D[oi])) {
          bestArea = area;
          bestOuter = oi;
        }
      }
      if (bestOuter >= 0) holesByOuter.get(bestOuter)!.push(i);
    }
  }

  for (const oi of outers) {
    const outer3 = cleaned[oi].slice();
    const outer2 = proj2D[oi].slice();
    if (signedArea2D(outer2) < 0) {
      outer3.reverse();
      outer2.reverse();
    }
    const holeIndices = holesByOuter.get(oi) ?? [];
    const holes3: Pt[][] = [];
    const holes2: Array<Array<[number, number]>> = [];
    for (const hi of holeIndices) {
      const h3 = cleaned[hi].slice();
      const h2 = proj2D[hi].slice();
      if (signedArea2D(h2) > 0) {
        h3.reverse();
        h2.reverse();
      }
      holes3.push(h3);
      holes2.push(h2);
    }

    // Rotate 2D input by 90 deg if two holes share the same minY so earcut's
    // horizontal bridge never merges aligned hole edges.
    const holeMinYs = holes2.map((h) => Math.min(...h.map((p) => p[1])));
    const hasAlignedHoles = new Set(holeMinYs).size < holeMinYs.length;
    const toV2 = (r: Array<[number, number]>) =>
      r.map(([x, y]) => (hasAlignedHoles ? new Vector2(-y, x) : new Vector2(x, y)));
    let tris: number[][];
    try {
      tris = ShapeUtils.triangulateShape(toV2(outer2), holes2.map(toV2));
    } catch {
      return { positions: [], edges: [], fallbackLoops: cleaned };
    }
    const flat = [outer3, ...holes3].flat();
    for (const [a, b, c] of tris) {
      if (flat[a] && flat[b] && flat[c]) addTri(mesh, flat[a], flat[b], flat[c]);
    }
    for (const ring of [outer3, ...holes3]) {
      for (let i = 0; i < ring.length; i++) {
        addEdge(mesh, ring[i], ring[(i + 1) % ring.length]);
      }
    }
  }

  if (!mesh.positions.length) {
    return { positions: [], edges: [], fallbackLoops: cleaned };
  }
  return { positions: mesh.positions, edges: mesh.edges };
}

/**
 * Parse a DXF HATCH entity (both SOLID and pattern hatches, associative or not,
 * any number of loops/holes, polyline bulges, line/arc/ellipse/spline edges,
 * and arbitrary OCS normal). Returns `null` only for genuinely empty/corrupt hatches.
 */
export function readSolidHatch(tokens: Token[]): HatchMeshData | null {
  if (!Array.isArray(tokens)) return null;
  const marker = tokens.findIndex((t) => t && t.code === 100 && t.value === "AcDbHatch");
  const start = marker >= 0 ? marker + 1 : 0;
  let i = start;

  const findNext = (code: number, from = i): number => {
    for (let k = from; k < tokens.length; k++) {
      if (tokens[k] && tokens[k].code === code) return k;
    }
    return -1;
  };
  const num = (t?: Token, fallback = 0): number => {
    const v = Number(t?.value);
    return Number.isFinite(v) ? v : fallback;
  };

  // Elevation (30) and extrusion normal (210/220/230) before pattern/loops.
  let z = 0;
  const normal: Pt = [0, 0, 1];
  let hasNormal = false;
  let numLoops = 0;
  let loopStart = -1;

  for (let k = start; k < tokens.length; k++) {
    const t = tokens[k];
    if (t.code === 30) z = num(t, 0);
    else if (t.code === 210) {
      normal[0] = num(t, 0);
      hasNormal = true;
    } else if (t.code === 220) {
      normal[1] = num(t, 0);
      hasNormal = true;
    } else if (t.code === 230) {
      normal[2] = num(t, 1);
      hasNormal = true;
    } else if (t.code === 91) {
      numLoops = Math.floor(num(t, 0));
      loopStart = k + 1;
      break;
    }
  }

  if (hasNormal && Math.hypot(normal[0], normal[1], normal[2]) < 1e-12) return null;
  if (numLoops <= 0 || loopStart < 0) return null;

  const unitN = normalizeNormal(normal);
  if (!unitN) return null;
  const [ax, ay] = ocsBasis(unitN);
  const toWorld = (p: Pt): Pt => [
    p[0] * ax[0] + p[1] * ay[0] + p[2] * unitN[0],
    p[0] * ax[1] + p[1] * ay[1] + p[2] * unitN[1],
    p[0] * ax[2] + p[1] * ay[2] + p[2] * unitN[2],
  ];

  i = loopStart;
  const loops: Pt[][] = [];
  let remaining = MAX_HATCH_VERTICES;

  for (let r = 0; r < numLoops && i < tokens.length; r++) {
    const flagIdx = findNext(92, i);
    if (flagIdx < 0) break;
    i = flagIdx;
    const flags = Math.floor(num(tokens[i++], 0));
    const isPoly = (flags & 2) !== 0;
    const ring: Pt[] = [];

    if (isPoly) {
      let hasBulge = false;
      let count = 0;
      while (i < tokens.length) {
        const t = tokens[i];
        if (t.code === 72) {
          hasBulge = num(t, 0) !== 0;
          i++;
        } else if (t.code === 73) {
          i++;
        } else if (t.code === 93) {
          count = Math.min(Math.floor(num(t, 0)), remaining);
          i++;
          break;
        } else if (t.code === 92 || t.code === 75) {
          break;
        } else {
          i++;
        }
      }
      const verts: Array<{ p: [number, number]; bulge: number }> = [];
      const safeCount = Math.max(0, Math.min(count, remaining));
      for (let j = 0; j < safeCount && i < tokens.length; j++) {
        if (tokens[i].code !== 10) break;
        const x = num(tokens[i++], 0);
        const y = tokens[i]?.code === 20 ? num(tokens[i++], 0) : 0;
        let bulge = 0;
        if (hasBulge && tokens[i]?.code === 42) bulge = num(tokens[i++], 0);
        verts.push({ p: [x, y], bulge });
      }
      remaining -= verts.length;
      for (let j = 0; j < verts.length; j++) {
        if (ring.length >= MAX_HATCH_VERTICES) break;
        const a = verts[j];
        const b = verts[(j + 1) % verts.length];
        if (ring.length < MAX_HATCH_VERTICES) ring.push([a.p[0], a.p[1], z]);
        if (a.bulge && ring.length < MAX_HATCH_VERTICES) {
          const samples = sampleBulge(a.p, b.p, a.bulge, z);
          for (const s of samples) {
            if (ring.length >= MAX_HATCH_VERTICES) break;
            ring.push(s);
          }
        }
      }
    } else {
      const countIdx = findNext(93, i);
      if (countIdx < 0) break;
      i = countIdx;
      const edgeCount = Math.min(Math.floor(num(tokens[i++], 0)), remaining);
      for (let j = 0; j < edgeCount && i < tokens.length; j++) {
        if (tokens[i].code !== 72) {
          if (tokens[i].code === 97 || tokens[i].code === 92 || tokens[i].code === 75) break;
          i++;
          continue;
        }
        const edgeType = Math.floor(num(tokens[i++], 0));
        if (edgeType === 1) {
          const sx = tokens[i]?.code === 10 ? num(tokens[i++], 0) : 0;
          const sy = tokens[i]?.code === 20 ? num(tokens[i++], 0) : 0;
          const ex = tokens[i]?.code === 11 ? num(tokens[i++], 0) : sx;
          const ey = tokens[i]?.code === 21 ? num(tokens[i++], 0) : sy;
          if (!ring.length) ring.push([sx, sy, z]);
          ring.push([ex, ey, z]);
          remaining--;
        } else if (edgeType === 2) {
          const cx = tokens[i]?.code === 10 ? num(tokens[i++], 0) : 0;
          const cy = tokens[i]?.code === 20 ? num(tokens[i++], 0) : 0;
          const rad = tokens[i]?.code === 40 ? num(tokens[i++], 0) : 0;
          const a0 = tokens[i]?.code === 50 ? (num(tokens[i++], 0) * Math.PI) / 180 : 0;
          const a1 = tokens[i]?.code === 51 ? (num(tokens[i++], 0) * Math.PI) / 180 : TAU;
          const ccw = tokens[i]?.code === 73 ? num(tokens[i++], 1) !== 0 : true;
          const rawSweep = ccw ? a1 - a0 : a0 - a1;
          if (!Number.isFinite(rawSweep)) continue;
          let sweep = ((rawSweep % TAU) + TAU) % TAU;
          if (sweep < 1e-9) sweep = TAU;
          const segs = 12;
          for (let k = ring.length ? 1 : 0; k <= segs; k++) {
            if (ring.length >= MAX_HATCH_VERTICES) break;
            const a = a0 + (ccw ? 1 : -1) * ((sweep * k) / segs);
            const x = cx + rad * Math.cos(a);
            const y = cy + rad * Math.sin(a);
            if (Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z)) ring.push([x, y, z]);
          }
          remaining -= segs;
        } else if (edgeType === 3) {
          const cx = tokens[i]?.code === 10 ? num(tokens[i++], 0) : 0;
          const cy = tokens[i]?.code === 20 ? num(tokens[i++], 0) : 0;
          const mx = tokens[i]?.code === 11 ? num(tokens[i++], 0) : 1;
          const my = tokens[i]?.code === 21 ? num(tokens[i++], 0) : 0;
          const ratio = tokens[i]?.code === 40 ? num(tokens[i++], 1) : 1;
          const a0 = tokens[i]?.code === 50 ? (num(tokens[i++], 0) * Math.PI) / 180 : 0;
          const a1 = tokens[i]?.code === 51 ? (num(tokens[i++], 0) * Math.PI) / 180 : TAU;
          const ccw = tokens[i]?.code === 73 ? num(tokens[i++], 1) !== 0 : true;
          const rawSweep = ccw ? a1 - a0 : a0 - a1;
          if (!Number.isFinite(rawSweep)) continue;
          let sweep = ((rawSweep % TAU) + TAU) % TAU;
          if (sweep < 1e-9) sweep = TAU;
          const segs = 12;
          for (let k = ring.length ? 1 : 0; k <= segs; k++) {
            if (ring.length >= MAX_HATCH_VERTICES) break;
            const t = a0 + (ccw ? 1 : -1) * ((sweep * k) / segs);
            const x = cx + mx * Math.cos(t) - my * ratio * Math.sin(t);
            const y = cy + my * Math.cos(t) + mx * ratio * Math.sin(t);
            if (Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z)) ring.push([x, y, z]);
          }
          remaining -= segs;
        } else if (edgeType === 4) {
          while (i < tokens.length && tokens[i].code !== 72 && tokens[i].code !== 97 && tokens[i].code !== 92 && tokens[i].code !== 75) {
            if (tokens[i].code === 10) {
              const x = num(tokens[i++], 0);
              const y = tokens[i]?.code === 20 ? num(tokens[i++], 0) : 0;
              ring.push([x, y, z]);
              remaining--;
            } else {
              i++;
            }
          }
        } else {
          break;
        }
      }
    }

    // Advance past boundary object references (97 / 330).
    if (tokens[i]?.code === 97) {
      const refCount = Math.floor(num(tokens[i++], 0));
      for (let k = 0; k < refCount && tokens[i]?.code === 330; k++) i++;
    }

    if (ring.length >= 3) {
      loops.push(hasNormal ? ring.map(toWorld) : ring);
    }
  }

  if (!loops.length) return null;
  return triangulateHatchLoops(loops, unitN);
}

export { readSolidHatch as readHatch };
