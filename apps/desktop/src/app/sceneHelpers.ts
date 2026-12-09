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

export function loftCurvesLocal(a: CurveData, b: CurveData): TriMeshData {
  const mesh = blankMesh("Loft");
  if (a.points.length === 0 || b.points.length === 0) return mesh;
  const n = Math.max(a.points.length, b.points.length);
  const ringA: Pt[] = [];
  const ringB: Pt[] = [];
  for (let i = 0; i < n; i += 1) {
    ringA.push(curvePointAt(a, i));
    ringB.push(curvePointAt(b, i));
  }
  const closed = a.closed || b.closed;
  const span = closed ? n : n - 1;
  for (let i = 0; i < span; i += 1) {
    const next = closed ? (i + 1) % n : i + 1;
    const p0 = ringA[i] as Pt;
    const p1 = ringA[next] as Pt;
    const p2 = ringB[next] as Pt;
    const p3 = ringB[i] as Pt;
    pushTriangle(mesh, p0, p1, p2);
    pushTriangle(mesh, p0, p2, p3);
    pushEdge(mesh, p0, p1);
    pushEdge(mesh, p3, p2);
    pushEdge(mesh, p0, p3);
  }
  return mesh;
}
