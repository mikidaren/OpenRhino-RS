import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";
import type { Pt } from "./types";

export function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function uid(prefix: string): string {
  const rand =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `${prefix}_${rand}`;
}

export function fmt2(value: number): string {
  return Number.isFinite(value) ? value.toFixed(2) : "0.00";
}

export function fmtVec(v: Pt): string {
  return `${fmt2(v[0])}, ${fmt2(v[1])}, ${fmt2(v[2])}`;
}

export function rgbCss(color: [number, number, number]): string {
  const max = Math.max(color[0], color[1], color[2], 0.0001);
  const div = max > 1.001 ? 1 : 255;
  const r = Math.round(color[0] * div);
  const g = Math.round(color[1] * div);
  const b = Math.round(color[2] * div);
  return `rgb(${r}, ${g}, ${b})`;
}

export function findOptString(options: Record<string, string>, aliases: string[]): string | undefined {
  const keys = Object.keys(options);
  for (const alias of aliases) {
    const needle = alias.toLowerCase();
    const key = keys.find((k) => k.toLowerCase() === needle);
    if (key !== undefined) return options[key];
  }
  return undefined;
}

export function parseNumOpt(
  options: Record<string, string>,
  aliases: string[],
  fallback: number,
): number {
  const raw = findOptString(options, aliases);
  if (raw === undefined) return fallback;
  const value = Number.parseFloat(raw);
  return Number.isFinite(value) ? value : fallback;
}

export function parseVecOpt(options: Record<string, string>, aliases: string[], fallback: Pt): Pt {
  const raw = findOptString(options, aliases);
  if (raw === undefined) return fallback;
  const parts = raw.split(",").map((s) => Number.parseFloat(s.trim()));
  if (parts.length >= 3 && parts.every(Number.isFinite)) {
    return [parts[0] as number, parts[1] as number, parts[2] as number];
  }
  const single = Number.parseFloat(raw);
  if (Number.isFinite(single)) return [single, fallback[1], fallback[2]];
  return fallback;
}

export function collectArgPoints(options: Record<string, string>): string | undefined {
  const entries = Object.entries(options)
    .filter(([k]) => /^Arg\d+$/.test(k))
    .sort((a, b) => Number(a[0].slice(3)) - Number(b[0].slice(3)))
    .map(([, v]) => v)
    .filter((v) => /^-?(?:\d+\.?\d*|\.\d+)(?:,-?(?:\d+\.?\d*|\.\d+)){2}$/.test(v.trim()));
  return entries.length > 0 ? entries.join(";") : undefined;
}

export function blankMesh(name: string): TriMeshData {
  return {
    id: "",
    name,
    layer: "Default",
    color: [190, 195, 205],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };
}

export function pushTriangle(mesh: TriMeshData, a: Pt, b: Pt, c: Pt): void {
  const ux = b[0] - a[0];
  const uy = b[1] - a[1];
  const uz = b[2] - a[2];
  const vx = c[0] - a[0];
  const vy = c[1] - a[1];
  const vz = c[2] - a[2];
  let nx = uy * vz - uz * vy;
  let ny = uz * vx - ux * vz;
  let nz = ux * vy - uy * vx;
  const len = Math.hypot(nx, ny, nz);
  if (!Number.isFinite(len) || len < 1e-12) return;
  nx /= len;
  ny /= len;
  nz /= len;
  const base = mesh.positions.length;
  mesh.positions.push(a, b, c);
  mesh.normals.push([nx, ny, nz], [nx, ny, nz], [nx, ny, nz]);
  mesh.indices.push(base, base + 1, base + 2);
}

export function pushEdge(mesh: TriMeshData, a: Pt, b: Pt): void {
  mesh.edges.push(a, b);
}

export function buildMeshFromTriangles(tris: Pt[][], name: string): TriMeshData {
  const mesh = blankMesh(name);
  for (const tri of tris) {
    const a = tri[0];
    const b = tri[1];
    const c = tri[2];
    if (!a || !b || !c) continue;
    pushTriangle(mesh, a, b, c);
    pushEdge(mesh, a, b);
    pushEdge(mesh, b, c);
    pushEdge(mesh, c, a);
  }
  return mesh;
}

export function parseSimpleObj(text: string): TriMeshData | null {
  const verts: Pt[] = [];
  const tris: Pt[][] = [];
  const resolve = (token: string): number => {
    const idx = Number.parseInt(token.split("/")[0] ?? "", 10);
    if (!Number.isFinite(idx) || idx === 0) return -1;
    return idx > 0 ? idx - 1 : verts.length + idx;
  };
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith("v ")) {
      const parts = line.slice(2).trim().split(/\s+/).map(Number);
      if (parts.length >= 3 && parts.slice(0, 3).every(Number.isFinite)) {
        verts.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    } else if (line.startsWith("f ")) {
      const indices = line
        .slice(2)
        .trim()
        .split(/\s+/)
        .map(resolve)
        .filter((i) => i >= 0);
      for (let i = 1; i + 1 < indices.length; i += 1) {
        const a = verts[indices[0] as number];
        const b = verts[indices[i] as number];
        const c = verts[indices[i + 1] as number];
        if (a && b && c) tris.push([a, b, c]);
      }
    }
  }
  if (tris.length === 0) return null;
  return buildMeshFromTriangles(tris, "ImportedOBJ");
}

export function parseSimpleStl(text: string): TriMeshData | null {
  const points: Pt[] = [];
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith("vertex ")) {
      const parts = line.slice(7).trim().split(/\s+/).map(Number);
      if (parts.length >= 3 && parts.slice(0, 3).every(Number.isFinite)) {
        points.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    }
  }
  const tris: Pt[][] = [];
  for (let i = 0; i + 2 < points.length; i += 3) {
    const a = points[i];
    const b = points[i + 1];
    const c = points[i + 2];
    if (a && b && c) tris.push([a, b, c]);
  }
  if (tris.length === 0) return null;
  return buildMeshFromTriangles(tris, "ImportedSTL");
}

export function curvePointAt(curve: CurveData, index: number): Pt {
  const pts = curve.points;
  const i = curve.closed
    ? ((index % pts.length) + pts.length) % pts.length
    : Math.min(Math.max(index, 0), pts.length - 1);
  const p = pts[i] as Vec3;
  return [p.x, p.y, p.z];
}

export function revolveCurveMeshLocal(curve: CurveData, center: Pt, angleDeg: number): TriMeshData {
  const mesh = blankMesh("Revolve");
  if (curve.points.length < 2) return mesh;
  const profile: Pt[] = curve.points.map((p) => [p.x, p.y, p.z]);
  const segments = 48;
  const full = angleDeg >= 359.999;
  const ringCount = full ? segments : segments + 1;
  const rings: Pt[][] = [];
  for (let i = 0; i < ringCount; i += 1) {
    const ang = ((i / segments) * angleDeg * Math.PI) / 180;
    const cos = Math.cos(ang);
    const sin = Math.sin(ang);
    rings.push(
      profile.map(([x, y, z]) => {
        const dx = x - center[0];
        const dy = y - center[1];
        return [center[0] + dx * cos - dy * sin, center[1] + dx * sin + dy * cos, z] as Pt;
      }),
    );
  }
  for (let i = 0; i < ringCount; i += 1) {
    const next = full ? (i + 1) % segments : i + 1;
    if (!full && next >= ringCount) break;
    const ringA = rings[i] as Pt[];
    const ringB = rings[next] as Pt[];
    for (let j = 0; j + 1 < profile.length; j += 1) {
      const a = ringA[j] as Pt;
      const b = ringB[j] as Pt;
      const c = ringB[j + 1] as Pt;
      const d = ringA[j + 1] as Pt;
      pushTriangle(mesh, a, b, c);
      pushTriangle(mesh, a, c, d);
      pushEdge(mesh, a, d);
    }
    for (let j = 0; j < profile.length; j += 1) {
      pushEdge(mesh, ringA[j] as Pt, ringB[j] as Pt);
    }
  }
  return mesh;
}

const LOFT_EPSILON = 1e-9;
const MAX_LOFT_VERTICES = 262_144;

function loftDistance(a: Pt, b: Pt): number {
  return Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
}

function cleanLoftRing(curve: CurveData): Pt[] {
  const points: Pt[] = [];
  for (const { x, y, z } of curve.points) {
    const p: Pt = [x, y, z];
    if (!p.every(Number.isFinite)) return [];
    const last = points[points.length - 1];
    if (!last || loftDistance(last, p) > LOFT_EPSILON) points.push(p);
  }
  const first = points[0], last = points[points.length - 1];
  if (curve.closed && first && last && points.length > 1 && loftDistance(first, last) <= LOFT_EPSILON) {
    points.pop();
  }
  return points;
}

function loftArcLengths(ring: Pt[], closed: boolean): number[] {
  const distances = [0];
  const spans = closed ? ring.length : ring.length - 1;
  for (let i = 0; i < spans; i++) {
    distances.push(distances[i]! + loftDistance(ring[i]!, ring[(i + 1) % ring.length]!));
  }
  return distances;
}

function sampleLoftRing(ring: Pt[], distances: number[], knots: number[]): Pt[] {
  const total = distances[distances.length - 1]!;
  let span = 0;
  return knots.map((f) => {
    // Snap normalized knot fractions to source vertices despite round-off.
    const d = f * total;
    while (span + 2 < distances.length && distances[span + 1]! < d) span++;
    const start = distances[span]!, end = distances[span + 1]!;
    const a = ring[span]!, b = ring[(span + 1) % ring.length]!;
    const t = Math.min(1, Math.max(0, (d - start) / (end - start)));
    if (t < LOFT_EPSILON) return a;
    if (1 - t < LOFT_EPSILON) return b;
    return [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] + t * (b[2] - a[2])];
  });
}

/**
 * Mesh loft through all profiles in the supplied order. Equal vertex counts
 * keep authored point correspondence; differing counts unify normalized
 * arc-length knots. Open profiles with opposed end directions are reversed;
 * closed profiles retain their authored seam and winding.
 *
 * This is a piecewise-linear mesh, not a NURBS fit. It rejects incompatible
 * topology rather than silently using an arbitrary subset of the selection.
 */
export function loftCurvesLocal(profiles: readonly CurveData[]): TriMeshData;
export function loftCurvesLocal(a: CurveData, b: CurveData): TriMeshData;
export function loftCurvesLocal(a: CurveData | readonly CurveData[], b?: CurveData): TriMeshData {
  const mesh = blankMesh("Loft");
  const profiles: readonly CurveData[] = b ? [a as CurveData, b] : a as readonly CurveData[];
  const first = profiles[0];
  if (!first || profiles.length < 2 || profiles.some((p) => p.closed !== first.closed)) return mesh;
  const { closed } = first;
  let rings = profiles.map(cleanLoftRing);
  if (rings.some((ring) => ring.length < (closed ? 3 : 2))) return mesh;

  if (!closed) {
    for (let i = 1; i < rings.length; i++) {
      const prev = rings[i - 1]!, cur = rings[i]!;
      const pa = prev[0]!, pb = prev[prev.length - 1]!, ca = cur[0]!, cb = cur[cur.length - 1]!;
      const dot = (pb[0] - pa[0]) * (cb[0] - ca[0])
        + (pb[1] - pa[1]) * (cb[1] - ca[1])
        + (pb[2] - pa[2]) * (cb[2] - ca[2]);
      if (dot < 0) cur.reverse();
    }
  }
  if (!rings.every((ring) => ring.length === rings[0]!.length)) {
    const lengths = rings.map((ring) => loftArcLengths(ring, closed));
    if (lengths.some((ds) => !Number.isFinite(ds[ds.length - 1]))) return mesh;
    const all = lengths.flatMap((ds) => {
      const total = ds[ds.length - 1]!;
      return (closed ? ds.slice(0, -1) : ds).map((x) => x / total);
    }).sort((x, y) => x - y);
    const knots: number[] = [];
    for (const x of all) {
      const last = knots[knots.length - 1];
      if (last === undefined || x - last > LOFT_EPSILON) knots.push(x);
    }
    if (!closed) knots[knots.length - 1] = 1;
    if (rings.length * knots.length > MAX_LOFT_VERTICES) return mesh;
    rings = rings.map((ring, i) => sampleLoftRing(ring, lengths[i]!, knots));
  }
  const n = rings[0]!.length;
  if (rings.length * n > MAX_LOFT_VERTICES) return mesh;
  for (const ring of rings) {
    for (const point of ring) {
      mesh.positions.push(point);
      mesh.normals.push([0, 0, 0]);
    }
  }

  function indexedTriangle(i: number, j: number, k: number) {
    const p = mesh.positions[i]!, q = mesh.positions[j]!, r = mesh.positions[k]!;
    const ux = q[0] - p[0], uy = q[1] - p[1], uz = q[2] - p[2];
    const vx = r[0] - p[0], vy = r[1] - p[1], vz = r[2] - p[2];
    const x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx;
    const len = Math.hypot(x, y, z);
    if (!Number.isFinite(len) || len < 1e-12) return;
    mesh.indices.push(i, j, k);
    for (const index of [i, j, k]) {
      const v = mesh.normals[index]!;
      v[0] += x; v[1] += y; v[2] += z;
    }
  }
  const span = closed ? n : n - 1;
  for (let row = 0; row + 1 < rings.length; row++) {
    const start = row * n, nextStart = start + n;
    for (let col = 0; col < span; col++) {
      const next = (col + 1) % n;
      const i = start + col, j = start + next, k = nextStart + next, l = nextStart + col;
      indexedTriangle(i, j, k); indexedTriangle(i, k, l);
    }
    for (let col = 0; col < n; col++) {
      pushEdge(mesh, mesh.positions[start + col]!, mesh.positions[nextStart + col]!);
    }
  }
  if (mesh.indices.length === 0) return blankMesh("Loft");
  for (const ring of rings) {
    for (let col = 0; col < span; col++) pushEdge(mesh, ring[col]!, ring[(col + 1) % n]!);
  }
  mesh.normals = mesh.normals.map((v) => {
    const len = Math.hypot(...v);
    return len > 1e-12 && Number.isFinite(len) ? [v[0] / len, v[1] / len, v[2] / len] : [0, 0, 1];
  });
  return mesh;
}
