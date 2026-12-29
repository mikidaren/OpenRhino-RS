/*
 * Browser-native multi-format CAD importers (Q-6B).
 *
 * Pure, zero-dependency TypeScript parsers that turn uploaded file bytes
 * into the shared `{ meshes, curves }` scene types, complementing the
 * exporters in `cadIo.ts` / `cadIoR6.ts`. Supported inputs:
 *
 *   .obj  (Wavefront OBJ, indexed faces, fan-triangulated polygons)
 *   .stl  (ASCII *and* binary — auto-detected)
 *   .ply  (ASCII via `parsePly`; binary-little/big-endian too)
 *   .gltf (JSON, embedded `data:` base64 buffers)
 *   .glb  (binary glTF 2.0 container)
 *   .svg  (line / polyline / polygon / rect / circle / ellipse /
 *          path M·L·H·V·Z, plus sampled C·Q curves)
 *   .off  (OFF triangle/polygon soup with counts line)
 *   .3dm  (TOMO3D's own chunked format written by
 *          `meshesAndCurvesTo3dmBytes`: META / MESH / CURV / END)
 *
 * `importCadFileBytes(filename, bytes)` is the unified router used by
 * the App file-upload handler; unknown extensions fall back to content
 * sniffing (GLB magic, JSON, STL size check, "3D Geometry" header …).
 * A DXF must use the separate ImportCAD flow where the drawing units
 * can be checked or explicitly selected before creating any geometry.
 */
import type { CurveData, TriMeshData } from "../../types/blueprint";
import { parsePly } from "./cadIoR6";
import { copyPt, emptyMeshData, normalizePt } from "./math";
import type { Pt } from "./math";

export interface CadImportResult {
  meshes: TriMeshData[];
  curves: CurveData[];
}

export const SUPPORTED_CAD_IMPORT_EXTENSIONS = [
  ".obj",
  ".stl",
  ".ply",
  ".gltf",
  ".glb",
  ".svg",
  ".off",
  ".3dm",
] as const;

const DEFAULT_COLOR: [number, number, number] = [170, 175, 182];
const CURVE_COLOR: [number, number, number] = [61, 211, 245];

/* ------------------------------------------------------------------ */
/* Shared helpers                                                      */
/* ------------------------------------------------------------------ */

function baseName(filename: string | undefined, fallback: string): string {
  if (!filename) return fallback;
  const clean = filename.trim().split(/[\\/]/).filter((s) => s.length > 0).pop();
  if (!clean) return fallback;
  const stem = clean.replace(/\.[^.]*$/, "");
  return stem.trim() || fallback;
}

function finitePt(x: number, y: number, z: number): Pt | null {
  return Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z) ? [x, y, z] : null;
}

function computeNormals(positions: Pt[], indices: number[]): Pt[] {
  const acc: Pt[] = positions.map(() => [0, 0, 0] as Pt);
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = indices[i] as number;
    const b = indices[i + 1] as number;
    const c = indices[i + 2] as number;
    const pa = positions[a];
    const pb = positions[b];
    const pc = positions[c];
    if (!pa || !pb || !pc) continue;
    // Keep the area-weighted cross product scalar; each accumulator is private.
    const ux = pb[0] - pa[0], uy = pb[1] - pa[1], uz = pb[2] - pa[2];
    const vx = pc[0] - pa[0], vy = pc[1] - pa[1], vz = pc[2] - pa[2];
    const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    for (let j = i; j < i + 3; j++) {
      const sum = acc[indices[j] as number];
      sum[0] += nx;
      sum[1] += ny;
      sum[2] += nz;
    }
  }
  return acc.map((n) => normalizePt(n, [0, 0, 1]));
}

/** Build a finished mesh: valid indices only, smooth normals, deduped edges. */
export function makeMesh(
  name: string,
  layer: string,
  positions: Pt[],
  indices: number[],
  opts?: { color?: [number, number, number]; normals?: Pt[] | null },
): TriMeshData {
  const cleanIndices: number[] = [];
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = indices[i] as number;
    const b = indices[i + 1] as number;
    const c = indices[i + 2] as number;
    if (
      Number.isInteger(a) && Number.isInteger(b) && Number.isInteger(c) &&
      a >= 0 && b >= 0 && c >= 0 &&
      a < positions.length && b < positions.length && c < positions.length
    ) {
      cleanIndices.push(a, b, c);
    }
  }
  return takeValidatedMesh(name, layer, positions.map(copyPt), cleanIndices, opts);
}

/** Consumes fresh, exclusively owned xyz tuples and validated triangle indices.
 * Use makeMesh for shared arrays or unvalidated input. */
export function takeValidatedMesh(
  name: string, layer: string, positions: Pt[], cleanIndices: number[],
  opts?: { color?: [number, number, number]; normals?: Pt[] | null },
): TriMeshData {
  const mesh = emptyMeshData(name || "imported");
  mesh.id = name || "imported";
  mesh.layer = layer || "Default";
  mesh.color = opts?.color ? [...opts.color] as [number, number, number] : [...DEFAULT_COLOR];
  mesh.positions = positions;
  mesh.indices = cleanIndices;
  if (opts?.normals && opts.normals.length === positions.length && positions.length > 0) {
    mesh.normals = opts.normals.map((n) => normalizePt(copyPt(n), [0, 0, 1]));
  } else {
    mesh.normals = computeNormals(mesh.positions, cleanIndices);
  }
  // Pack undirected index pairs without 32-bit truncation; retain a fallback for huge meshes.
  const stride = positions.length;
  const pack = Number.isSafeInteger(stride * stride);
  const seen = new Set<number | string>();
  for (let i = 0; i + 2 < cleanIndices.length; i += 3) {
    const tri = [cleanIndices[i] as number, cleanIndices[i + 1] as number, cleanIndices[i + 2] as number];
    for (let e = 0; e < 3; e += 1) {
      const x = tri[e] as number;
      const y = tri[(e + 1) % 3] as number;
      const lo = Math.min(x, y), hi = Math.max(x, y);
      const key = pack ? lo * stride + hi : `${lo}_${hi}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const px = mesh.positions[x];
      const py = mesh.positions[y];
      if (px && py) mesh.edges.push(copyPt(px), copyPt(py));
    }
  }
  return mesh;
}

/** Triangle soup → indexed mesh (3 duplicated vertices per triangle). */
function meshFromTriangleSoup(name: string, layer: string, tris: [Pt, Pt, Pt][]): TriMeshData {
  const positions: Pt[] = [];
  const indices: number[] = [];
  for (const [a, b, c] of tris) {
    const base = positions.length;
    positions.push(copyPt(a), copyPt(b), copyPt(c));
    indices.push(base, base + 1, base + 2);
  }
  return makeMesh(name, layer, positions, indices);
}

function makeCurve(
  name: string,
  pts: Pt[],
  opts?: { closed?: boolean; kind?: CurveData["kind"]; layer?: string; color?: [number, number, number] },
): CurveData {
  const closed = opts?.closed ?? false;
  return {
    name: name || "curve",
    layer: opts?.layer || "Default",
    color: opts?.color ? [...opts.color] : [...CURVE_COLOR],
    points: pts.map((p) => ({ x: p[0], y: p[1], z: p[2] })),
    closed,
    kind: opts?.kind ?? (closed ? "Polygon" : "Polyline"),
  };
}

const utf8Decoder = new TextDecoder("utf-8");

function decodeText(bytes: Uint8Array): string {
  return utf8Decoder.decode(bytes);
}

/** Byte-preserving decode (charCode === byte) for binary PLY payloads. */
function decodeLatin1(bytes: Uint8Array): string {
  let out = "";
  const CHUNK = 0x8000;
  for (let i = 0; i < bytes.length; i += CHUNK) {
    out += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  }
  return out;
}

/* ------------------------------------------------------------------ */
/* OBJ                                                                 */
/* ------------------------------------------------------------------ */

export function parseObj(text: string, name?: string): CadImportResult {
  const fallback = baseName(name, "imported");
  const positions: (Pt | null)[] = [];
  const normals: (Pt | null)[] = [];
  const batches: { object: string; group: string; indices: number[] }[] = [];
  let batch = { object: "", group: "", indices: [] as number[] };

  const start = (object: string, group: string) => {
    if (batch.indices.length) batches.push(batch);
    batch = { object, group, indices: [] };
  };
  const invalidFace = () => new Error("Invalid OBJ face index or missing vertex. Fix the source OBJ and try again.");

  const resolve = (token: string): number => {
    const head = token.split("/", 1)[0] ?? "";
    const idx = Number(head);
    if (!/^[+-]?\d+$/.test(head) || !Number.isSafeInteger(idx) || idx === 0) throw invalidFace();
    const index = idx > 0 ? idx - 1 : positions.length + idx;
    if (index < 0) throw invalidFace();
    return index;
  };

  for (const rawLine of text.split(/\r?\n/)) {
    const comment = rawLine.indexOf("#");
    const line = (comment < 0 ? rawLine : rawLine.slice(0, comment)).trim();
    const split = line.search(/\s/);
    const tag = split < 0 ? line : line.slice(0, split);
    const value = split < 0 ? "" : line.slice(split).trim();
    if (tag === "o") {
      start(value, "");
    } else if (tag === "g") {
      // Multiple group names on one line are labels for the same faces.
      // Keep the combined label, not one duplicated mesh per membership.
      const label = value.replace(/\s+/g, " ");
      if (label !== batch.group) start(batch.object, label);
    } else if (tag === "v" || tag === "vn") {
      const parts = value.split(/\s+/, 3).map(Number);
      const pt = parts.length === 3 ? finitePt(parts[0], parts[1], parts[2]) : null;
      // OBJ indices are file-global, including before an invalid vertex.
      (tag === "v" ? positions : normals).push(pt);
    } else if (tag === "f") {
      const face = value.split(/\s+/).map(resolve);
      if (face.length < 3) throw invalidFace();
      for (let i = 1; i + 1 < face.length; i++) batch.indices.push(face[0], face[i], face[i + 1]);
    }
  }
  if (batch.indices.length) batches.push(batch);

  const sharedNormals = normals.length === positions.length && normals.every(n => n !== null);
  const meshes = batches.map(({ object, group, indices }) => {
    const vertexMap = new Map<number, number>();
    const local: Pt[] = [];
    const localNormals: Pt[] = [];
    for (let i = 0; i < indices.length; i++) {
      const source = indices[i];
      let vertex = vertexMap.get(source);
      if (vertex === undefined) {
        const point = positions[source];
        if (!point) throw invalidFace();
        vertex = local.length;
        local.push(point);
        vertexMap.set(source, vertex);
        if (sharedNormals) localNormals.push(normals[source]!);
      }
      indices[i] = vertex;
    }
    const label = object && group && group !== "Default" ? `${object} / ${group}` : object || group || fallback;
    // Section labels are object names, not destination document layer names.
    return makeMesh(label, "Default", local, indices, { normals: sharedNormals ? localNormals : null });
  });
  return { meshes, curves: [] };
}

/* ------------------------------------------------------------------ */
/* STL (ASCII + binary auto-detection)                                 */
/* ------------------------------------------------------------------ */

function stlBinaryTriangleCount(bytes: Uint8Array): number | null {
  if (bytes.byteLength < 84) return null;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const count = view.getUint32(80, true);
  if (!Number.isFinite(count) || count > 50_000_000) return null;
  return 84 + count * 50 === bytes.byteLength ? count : null;
}

export function parseStlBytes(bytes: Uint8Array, name?: string): CadImportResult {
  const meshName = baseName(name, "imported");
  const tris: [Pt, Pt, Pt][] = [];

  const binaryCount = stlBinaryTriangleCount(bytes);
  const looksAscii = (() => {
    const head = decodeText(bytes.subarray(0, Math.min(bytes.byteLength, 512)));
    return /^\s*solid\b/i.test(head) && /\bfacet\b/i.test(head);
  })();

  if (binaryCount !== null && !looksAsciiBinaryAmbiguous(bytes, looksAscii)) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    for (let t = 0; t < binaryCount; t += 1) {
      const off = 84 + t * 50;
      const verts: Pt[] = [];
      for (let v = 0; v < 3; v += 1) {
        const p = off + 12 + v * 12;
        const pt = finitePt(
          view.getFloat32(p, true),
          view.getFloat32(p + 4, true),
          view.getFloat32(p + 8, true),
        );
        if (!pt) break;
        verts.push(pt);
      }
      if (verts.length === 3) tris.push([verts[0] as Pt, verts[1] as Pt, verts[2] as Pt]);
    }
  } else {
    // ASCII STL (also the fallback for truncated/padded binary files).
    const text = decodeText(bytes);
    const pending: Pt[] = [];
    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line.startsWith("vertex ")) continue;
      const parts = line.slice("vertex ".length).trim().split(/\s+/).map(Number);
      const p = parts.length >= 3 ? finitePt(parts[0] as number, parts[1] as number, parts[2] as number) : null;
      if (p) pending.push(p);
      if (pending.length === 3) {
        tris.push([pending[0] as Pt, pending[1] as Pt, pending[2] as Pt]);
        pending.length = 0;
      }
    }
    // Binary fallback when the text contained no ASCII vertices at all.
    if (tris.length === 0 && bytes.byteLength >= 84) {
      const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
      const count = Math.floor((bytes.byteLength - 84) / 50);
      if (count > 0 && count <= 50_000_000) {
        for (let t = 0; t < count; t += 1) {
          const off = 84 + t * 50;
          const verts: Pt[] = [];
          for (let v = 0; v < 3; v += 1) {
            const p = off + 12 + v * 12;
            const pt = finitePt(view.getFloat32(p, true), view.getFloat32(p + 4, true), view.getFloat32(p + 8, true));
            if (!pt) break;
            verts.push(pt);
          }
          if (verts.length === 3) tris.push([verts[0] as Pt, verts[1] as Pt, verts[2] as Pt]);
        }
      }
    }
  }

  if (tris.length === 0) return { meshes: [], curves: [] };
  return { meshes: [meshFromTriangleSoup(meshName, "Default", tris)], curves: [] };
}

function looksAsciiBinaryAmbiguous(bytes: Uint8Array, looksAscii: boolean): boolean {
  if (!looksAscii) return false;
  // An ASCII file whose length coincidentally matches the binary size
  // formula is vanishingly rare; prefer ASCII when facet text is present.
  return decodeText(bytes.subarray(0, Math.min(bytes.byteLength, 4096))).includes("endsolid");
}

/* ------------------------------------------------------------------ */
/* PLY (bytes wrapper around cadIoR6's text parser)                    */
/* ------------------------------------------------------------------ */

export function parsePlyBytes(bytes: Uint8Array, name?: string): CadImportResult {
  const meshName = baseName(name, "imported");
  const head = decodeText(bytes.subarray(0, Math.min(bytes.byteLength, 4096)));
  const isBinary = /format\s+binary_(little|big)_endian/i.test(head);
  const text = isBinary ? decodeLatin1(bytes) : decodeText(bytes);
  const meshes = parsePly(text);
  if (meshes.length === 0) return { meshes: [], curves: [] };
  if (name) {
    for (const m of meshes) {
      m.name = meshName;
      m.id = meshName;
    }
  }
  return { meshes, curves: [] };
}

/* ------------------------------------------------------------------ */
/* OFF                                                                 */
/* ------------------------------------------------------------------ */

export function parseOff(text: string, name?: string): CadImportResult {
  const meshName = baseName(name, "imported");
  const lines = text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l !== "" && !l.startsWith("#"));

  let cursor = 0;
  let header = "";
  if (lines.length > 0 && (lines[0] as string).startsWith("OFF")) {
    header = (lines[0] as string).slice(3).trim();
    cursor = 1;
  }
  let countsLine = header;
  if (!countsLine) {
    countsLine = lines[cursor] ?? "";
    cursor += 1;
  }
  const counts = countsLine.split(/\s+/).map((s) => Number.parseInt(s, 10));
  const vertexCount = counts[0] ?? 0;
  const faceCount = counts[1] ?? 0;
  if (!Number.isFinite(vertexCount) || vertexCount < 0) return { meshes: [], curves: [] };

  const positions: Pt[] = [];
  for (let i = 0; i < vertexCount && cursor < lines.length; i += 1) {
    const parts = (lines[cursor] as string).split(/\s+/).map(Number);
    cursor += 1;
    const p = parts.length >= 3 ? finitePt(parts[0] as number, parts[1] as number, parts[2] as number) : null;
    if (p) positions.push(p);
  }

  const indices: number[] = [];
  const facesToRead = Number.isFinite(faceCount) && faceCount > 0 ? faceCount : lines.length - cursor;
  for (let i = 0; i < facesToRead && cursor < lines.length; i += 1) {
    const parts = (lines[cursor] as string).split(/\s+/).map(Number);
    cursor += 1;
    if (parts.length === 0) continue;
    const n = parts[0] as number;
    const verts = parts.slice(1, 1 + n).filter((v) => Number.isInteger(v) && v >= 0);
    for (let k = 1; k + 1 < verts.length; k += 1) {
      indices.push(verts[0] as number, verts[k] as number, verts[k + 1] as number);
    }
  }

  if (positions.length === 0 || indices.length === 0) return { meshes: [], curves: [] };
  return { meshes: [makeMesh(meshName, "Default", positions, indices)], curves: [] };
}

/* ------------------------------------------------------------------ */
/* SVG curves                                                          */
/* ------------------------------------------------------------------ */

function svgAttrs(attrText: string): Record<string, string> {
  const attrs: Record<string, string> = {};
  const re = /([a-zA-Z_][\w:.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'`>]+))/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(attrText)) !== null) {
    attrs[m[1] as string] = m[2] ?? m[3] ?? m[4] ?? "";
  }
  return attrs;
}

function svgNum(attrs: Record<string, string>, key: string, fallback = 0): number {
  const v = Number.parseFloat(attrs[key] ?? "");
  return Number.isFinite(v) ? v : fallback;
}

function parsePointsList(raw: string): Pt[] {
  const nums = (raw.match(/-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? []).map(Number);
  const pts: Pt[] = [];
  for (let i = 0; i + 1 < nums.length; i += 2) {
    const p = finitePt(nums[i] as number, nums[i + 1] as number, 0);
    if (p) pts.push(p);
  }
  return pts;
}

function ellipsePoints(cx: number, cy: number, rx: number, ry: number): Pt[] {
  const pts: Pt[] = [];
  const segments = 32;
  for (let i = 0; i < segments; i += 1) {
    const a = (i / segments) * Math.PI * 2;
    pts.push([cx + rx * Math.cos(a), cy + ry * Math.sin(a), 0]);
  }
  return pts;
}

function parseSvgPath(d: string): { points: Pt[]; closed: boolean }[] {
  const tokens = d.match(/[MmLlHhVvCcSsQqTtAaZz]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  const subpaths: { points: Pt[]; closed: boolean }[] = [];
  let points: Pt[] = [];
  let closed = false;
  let cur: Pt = [0, 0, 0];
  let start: Pt = [0, 0, 0];
  let cmd = "";
  let i = 0;
  let prevCtrl: Pt | null = null;
  let prevCmd = "";

  const nums = (): number[] => {
    const out: number[] = [];
    while (i < tokens.length && !/^[A-Za-z]$/.test(tokens[i] as string)) {
      out.push(Number(tokens[i]));
      i += 1;
    }
    return out;
  };
  const flush = (): void => {
    if (points.length >= 2) subpaths.push({ points, closed });
    points = [];
    closed = false;
  };
  const pushPoint = (p: Pt): void => {
    points.push(p);
    cur = p;
  };
  const sampleCubic = (p0: Pt, p1: Pt, p2: Pt, p3: Pt): void => {
    const steps = 8;
    for (let s = 1; s <= steps; s += 1) {
      const t = s / steps;
      const u = 1 - t;
      pushPoint([
        u * u * u * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
        u * u * u * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1],
        0,
      ]);
    }
  };
  const sampleQuad = (p0: Pt, p1: Pt, p2: Pt): void => {
    const steps = 8;
    for (let s = 1; s <= steps; s += 1) {
      const t = s / steps;
      const u = 1 - t;
      pushPoint([
        u * u * p0[0] + 2 * u * t * p1[0] + t * t * p2[0],
        u * u * p0[1] + 2 * u * t * p1[1] + t * t * p2[1],
        0,
      ]);
    }
  };

  while (i < tokens.length) {
    const tok = tokens[i] as string;
    if (/^[A-Za-z]$/.test(tok)) {
      cmd = tok;
      i += 1;
      if (cmd === "Z" || cmd === "z") {
        closed = true;
        cur = start;
        flush();
        prevCmd = cmd;
        continue;
      }
      if (cmd === "M" || cmd === "m") {
        // A fresh moveto starts a new subpath.
        if (points.length >= 2) flush();
        const rel = cmd === "m";
        const v = nums();
        for (let k = 0; k + 1 < v.length; k += 2) {
          const p: Pt = rel && points.length > 0
            ? [(cur[0] + (v[k] as number)), (cur[1] + (v[k + 1] as number)), 0]
            : [(v[k] as number), (v[k + 1] as number), 0];
          if (k === 0) {
            start = p;
            points = [];
          }
          points.push(p);
          cur = p;
        }
        cmd = rel ? "l" : "L"; // implicit subsequent pairs are linetos
        prevCmd = "M";
        continue;
      }
      prevCmd = cmd;
      continue;
    }
    if (!cmd) {
      i += 1;
      continue;
    }
    const rel = cmd === cmd.toLowerCase();
    const upper = cmd.toUpperCase();
    const v = nums();
    if (upper === "L") {
      for (let k = 0; k + 1 < v.length; k += 2) {
        pushPoint(rel ? [cur[0] + (v[k] as number), cur[1] + (v[k + 1] as number), 0] : [(v[k] as number), (v[k + 1] as number), 0]);
      }
      prevCtrl = null;
    } else if (upper === "H") {
      for (const x of v) pushPoint([rel ? cur[0] + x : x, cur[1], 0]);
      prevCtrl = null;
    } else if (upper === "V") {
      for (const y of v) pushPoint([cur[0], rel ? cur[1] + y : y, 0]);
      prevCtrl = null;
    } else if (upper === "C") {
      for (let k = 0; k + 5 < v.length; k += 6) {
        const p1: Pt = rel ? [cur[0] + (v[k] as number), cur[1] + (v[k + 1] as number), 0] : [(v[k] as number), (v[k + 1] as number), 0];
        const p2: Pt = rel ? [cur[0] + (v[k + 2] as number), cur[1] + (v[k + 3] as number), 0] : [(v[k + 2] as number), (v[k + 3] as number), 0];
        const p3: Pt = rel ? [cur[0] + (v[k + 4] as number), cur[1] + (v[k + 5] as number), 0] : [(v[k + 4] as number), (v[k + 5] as number), 0];
        sampleCubic(cur, p1, p2, p3);
        prevCtrl = p2;
      }
    } else if (upper === "S") {
      for (let k = 0; k + 3 < v.length; k += 4) {
        const p1: Pt = prevCtrl && (prevCmd === "C" || prevCmd === "S" || prevCmd === "c" || prevCmd === "s")
          ? [2 * cur[0] - prevCtrl[0], 2 * cur[1] - prevCtrl[1], 0]
          : cur;
        const p2: Pt = rel ? [cur[0] + (v[k] as number), cur[1] + (v[k + 1] as number), 0] : [(v[k] as number), (v[k + 1] as number), 0];
        const p3: Pt = rel ? [cur[0] + (v[k + 2] as number), cur[1] + (v[k + 3] as number), 0] : [(v[k + 2] as number), (v[k + 3] as number), 0];
        sampleCubic(cur, p1, p2, p3);
        prevCtrl = p2;
      }
    } else if (upper === "Q") {
      for (let k = 0; k + 3 < v.length; k += 4) {
        const p1: Pt = rel ? [cur[0] + (v[k] as number), cur[1] + (v[k + 1] as number), 0] : [(v[k] as number), (v[k + 1] as number), 0];
        const p2: Pt = rel ? [cur[0] + (v[k + 2] as number), cur[1] + (v[k + 3] as number), 0] : [(v[k + 2] as number), (v[k + 3] as number), 0];
        sampleQuad(cur, p1, p2);
        prevCtrl = p1;
      }
    } else if (upper === "T") {
      for (let k = 0; k + 1 < v.length; k += 2) {
        const p1: Pt = prevCtrl && (prevCmd === "Q" || prevCmd === "T" || prevCmd === "q" || prevCmd === "t")
          ? [2 * cur[0] - prevCtrl[0], 2 * cur[1] - prevCtrl[1], 0]
          : cur;
        const p2: Pt = rel ? [cur[0] + (v[k] as number), cur[1] + (v[k + 1] as number), 0] : [(v[k] as number), (v[k + 1] as number), 0];
        sampleQuad(cur, p1, p2);
        prevCtrl = p1;
      }
    } else if (upper === "A") {
      // Arc: approximate with its endpoint (keeps the curve finite/ordered).
      for (let k = 0; k + 6 < v.length; k += 7) {
        const p: Pt = rel ? [cur[0] + (v[k + 5] as number), cur[1] + (v[k + 6] as number), 0] : [(v[k + 5] as number), (v[k + 6] as number), 0];
        pushPoint(p);
      }
      prevCtrl = null;
    } else {
      prevCtrl = null;
    }
    prevCmd = cmd;
  }
  flush();
  return subpaths.filter((s) => s.points.every((p) => p.every(Number.isFinite)));
}

export function parseSvgCurves(text: string): CadImportResult {
  const curves: CurveData[] = [];
  const tagRe = /<(line|polyline|polygon|rect|circle|ellipse|path)\b([^>]*)>/gi;
  let match: RegExpExecArray | null;
  let seq = 0;
  while ((match = tagRe.exec(text)) !== null) {
    const tag = (match[1] as string).toLowerCase();
    const attrs = svgAttrs(match[2] ?? "");
    const label = attrs["id"] || attrs["name"] || `${tag}_${seq}`;
    seq += 1;
    if (tag === "line") {
      const pts = [
        [svgNum(attrs, "x1"), svgNum(attrs, "y1"), 0] as Pt,
        [svgNum(attrs, "x2"), svgNum(attrs, "y2"), 0] as Pt,
      ];
      curves.push(makeCurve(label, pts, { kind: "Line" }));
    } else if (tag === "polyline" || tag === "polygon") {
      const pts = parsePointsList(attrs["points"] ?? "");
      if (pts.length >= 2) {
        curves.push(makeCurve(label, pts, {
          closed: tag === "polygon",
          kind: tag === "polygon" ? "Polygon" : "Polyline",
        }));
      }
    } else if (tag === "rect") {
      const x = svgNum(attrs, "x");
      const y = svgNum(attrs, "y");
      const w = svgNum(attrs, "width");
      const h = svgNum(attrs, "height");
      if (w > 0 && h > 0) {
        curves.push(makeCurve(label, [[x, y, 0], [x + w, y, 0], [x + w, y + h, 0], [x, y + h, 0]], {
          closed: true,
          kind: "Rectangle",
        }));
      }
    } else if (tag === "circle") {
      const r = svgNum(attrs, "r");
      if (r > 0) {
        curves.push(makeCurve(label, ellipsePoints(svgNum(attrs, "cx"), svgNum(attrs, "cy"), r, r), {
          closed: true,
          kind: "Circle",
        }));
      }
    } else if (tag === "ellipse") {
      const rx = svgNum(attrs, "rx");
      const ry = svgNum(attrs, "ry");
      if (rx > 0 && ry > 0) {
        curves.push(makeCurve(label, ellipsePoints(svgNum(attrs, "cx"), svgNum(attrs, "cy"), rx, ry), {
          closed: true,
          kind: "Circle",
        }));
      }
    } else if (tag === "path") {
      const d = attrs["d"] ?? "";
      if (d.trim()) {
        const subs = parseSvgPath(d);
        subs.forEach((sub, idx) => {
          curves.push(makeCurve(subs.length > 1 ? `${label}_${idx}` : label, sub.points, {
            closed: sub.closed,
            kind: sub.closed ? "Polygon" : "Polyline",
          }));
        });
      }
    }
  }
  return { meshes: [], curves };
}

/* ------------------------------------------------------------------ */
/* glTF / GLB                                                          */
/* ------------------------------------------------------------------ */

const BASE64_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

function decodeBase64ToBytes(b64: string): Uint8Array {
  const clean = b64.replace(/[^A-Za-z0-9+/=]/g, "");
  const out: number[] = [];
  let acc = 0;
  let bits = 0;
  for (const ch of clean) {
    if (ch === "=") break;
    const val = BASE64_ALPHABET.indexOf(ch);
    if (val < 0) continue;
    acc = (acc << 6) | val;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out.push((acc >> bits) & 0xff);
    }
  }
  return new Uint8Array(out);
}

type Mat4 = number[]; // column-major, length 16

const MAT4_IDENTITY = (): Mat4 => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

function mat4Multiply(a: Mat4, b: Mat4): Mat4 {
  const out = new Array<number>(16).fill(0);
  for (let col = 0; col < 4; col += 1) {
    for (let row = 0; row < 4; row += 1) {
      let sum = 0;
      for (let k = 0; k < 4; k += 1) sum += (a[k * 4 + row] as number) * (b[col * 4 + k] as number);
      out[col * 4 + row] = sum;
    }
  }
  return out;
}

function mat4FromTrs(
  translation: number[] | undefined,
  rotation: number[] | undefined,
  scale: number[] | undefined,
): Mat4 {
  const [x, y, z, w] = rotation ?? [0, 0, 0, 1];
  const [xx, yy, zz] = [x as number, y as number, z as number];
  const ww = w as number;
  const rot: Mat4 = [
    1 - 2 * (yy * yy + zz * zz), 2 * (xx * yy + ww * zz), 2 * (xx * zz - ww * yy), 0,
    2 * (xx * yy - ww * zz), 1 - 2 * (xx * xx + zz * zz), 2 * (yy * zz + ww * xx), 0,
    2 * (xx * zz + ww * yy), 2 * (yy * zz - ww * xx), 1 - 2 * (xx * xx + yy * yy), 0,
    0, 0, 0, 1,
  ];
  const scl: Mat4 = [
    scale?.[0] ?? 1, 0, 0, 0,
    0, scale?.[1] ?? 1, 0, 0,
    0, 0, scale?.[2] ?? 1, 0,
    0, 0, 0, 1,
  ];
  const m = mat4Multiply(rot, scl);
  m[12] = translation?.[0] ?? 0;
  m[13] = translation?.[1] ?? 0;
  m[14] = translation?.[2] ?? 0;
  return m;
}

function applyMat4Point(m: Mat4, p: Pt): Pt {
  const [x, y, z] = p;
  const w = (m[3] as number) * x + (m[7] as number) * y + (m[11] as number) * z + (m[15] as number);
  const invW = w !== 0 && Number.isFinite(w) ? 1 / w : 1;
  return [
    ((m[0] as number) * x + (m[4] as number) * y + (m[8] as number) * z + (m[12] as number)) * invW,
    ((m[1] as number) * x + (m[5] as number) * y + (m[9] as number) * z + (m[13] as number)) * invW,
    ((m[2] as number) * x + (m[6] as number) * y + (m[10] as number) * z + (m[14] as number)) * invW,
  ];
}

function applyMat4Direction(m: Mat4, p: Pt): Pt {
  const [x, y, z] = p;
  return normalizePt([
    (m[0] as number) * x + (m[4] as number) * y + (m[8] as number) * z,
    (m[1] as number) * x + (m[5] as number) * y + (m[9] as number) * z,
    (m[2] as number) * x + (m[6] as number) * y + (m[10] as number) * z,
  ], [0, 0, 1]);
}

interface GltfAccessor {
  bufferView?: number;
  byteOffset?: number;
  componentType?: number;
  count?: number;
  type?: string;
  normalized?: boolean;
}

interface GltfBufferView {
  buffer?: number;
  byteOffset?: number;
  byteLength?: number;
  byteStride?: number;
}

interface GltfDocument {
  meshes?: Array<{
    name?: string;
    primitives?: Array<{
      attributes?: Record<string, number>;
      indices?: number;
      mode?: number;
      material?: number;
    }>;
  }>;
  nodes?: Array<{
    name?: string;
    mesh?: number;
    children?: number[];
    matrix?: number[];
    translation?: number[];
    rotation?: number[];
    scale?: number[];
  }>;
  scenes?: Array<{ nodes?: number[] }>;
  scene?: number;
  accessors?: GltfAccessor[];
  bufferViews?: GltfBufferView[];
  buffers?: Array<{ uri?: string; byteLength?: number }>;
  materials?: Array<{ name?: string; pbrMetallicRoughness?: { baseColorFactor?: number[] } }>;
}

const COMPONENT_TYPE_SIZE: Record<number, number> = {
  5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4,
};
const TYPE_COMPONENTS: Record<string, number> = {
  SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT2: 4, MAT3: 9, MAT4: 16,
};

function readComponent(view: DataView, offset: number, componentType: number, normalized: boolean): number {
  switch (componentType) {
    case 5120: {
      const v = view.getInt8(offset);
      return normalized ? Math.max(v / 127, -1) : v;
    }
    case 5121: {
      const v = view.getUint8(offset);
      return normalized ? v / 255 : v;
    }
    case 5122: {
      const v = view.getInt16(offset, true);
      return normalized ? Math.max(v / 32767, -1) : v;
    }
    case 5123: {
      const v = view.getUint16(offset, true);
      return normalized ? v / 65535 : v;
    }
    case 5125:
      return view.getUint32(offset, true);
    case 5126:
    default:
      return view.getFloat32(offset, true);
  }
}

function readAccessor(
  accessorIndex: number | undefined,
  doc: GltfDocument,
  buffers: Uint8Array[],
): number[][] | null {
  if (accessorIndex === undefined) return null;
  const accessor = doc.accessors?.[accessorIndex];
  if (!accessor || accessor.bufferView === undefined) return null;
  const bufferView = doc.bufferViews?.[accessor.bufferView];
  if (!bufferView) return null;
  const buffer = buffers[bufferView.buffer ?? 0];
  if (!buffer) return null;
  const componentType = accessor.componentType ?? 5126;
  const compSize = COMPONENT_TYPE_SIZE[componentType] ?? 4;
  const comps = TYPE_COMPONENTS[(accessor.type ?? "SCALAR").toUpperCase()] ?? 1;
  const count = accessor.count ?? 0;
  if (count <= 0) return [];
  const elemSize = compSize * comps;
  const stride = bufferView.byteStride && bufferView.byteStride > 0 ? bufferView.byteStride : elemSize;
  const base = (bufferView.byteOffset ?? 0) + (accessor.byteOffset ?? 0);
  if (base < 0 || base > buffer.byteLength) return [];
  const view = new DataView(buffer.buffer, buffer.byteOffset + base, buffer.byteLength - base);
  const lastEnd = (count - 1) * stride + (comps - 1) * compSize + compSize;
  if (lastEnd > view.byteLength) return [];
  const out: number[][] = [];
  for (let i = 0; i < count; i += 1) {
    const row: number[] = [];
    for (let c = 0; c < comps; c += 1) {
      row.push(readComponent(view, i * stride + c * compSize, componentType, accessor.normalized ?? false));
    }
    out.push(row);
  }
  return out;
}

function gltfMaterialColor(doc: GltfDocument, materialIndex: number | undefined): [number, number, number] {
  const factor = materialIndex !== undefined
    ? doc.materials?.[materialIndex]?.pbrMetallicRoughness?.baseColorFactor
    : undefined;
  if (!factor || factor.length < 3) return [...DEFAULT_COLOR];
  const channel = (v: number): number => Math.round(Math.min(1, Math.max(0, v)) * 255);
  return [channel(factor[0] as number), channel(factor[1] as number), channel(factor[2] as number)];
}

export function parseGltfOrGlbBytes(bytes: Uint8Array, name?: string): CadImportResult {
  const fallback = baseName(name, "imported");
  let doc: GltfDocument;
  let binChunk: Uint8Array | null = null;

  const isGlb = bytes.byteLength >= 12 &&
    bytes[0] === 0x67 && bytes[1] === 0x6c && bytes[2] === 0x54 && bytes[3] === 0x46; // "glTF"

  if (isGlb) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const totalLength = view.getUint32(8, true);
    void totalLength;
    let offset = 12;
    let jsonText = "";
    while (offset + 8 <= bytes.byteLength) {
      const chunkLength = view.getUint32(offset, true);
      const chunkType = view.getUint32(offset + 4, true);
      const dataStart = offset + 8;
      const dataEnd = Math.min(bytes.byteLength, dataStart + chunkLength);
      if (chunkType === 0x4e4f534a) { // JSON
        jsonText = decodeText(bytes.subarray(dataStart, dataEnd));
      } else if (chunkType === 0x004e4942) { // BIN\0
        binChunk = bytes.slice(dataStart, dataEnd);
      }
      offset = dataStart + chunkLength;
    }
    if (!jsonText) throw new Error("GLB container has no JSON chunk.");
    doc = JSON.parse(jsonText) as GltfDocument;
  } else {
    doc = JSON.parse(decodeText(bytes)) as GltfDocument;
  }

  const buffers: Uint8Array[] = (doc.buffers ?? []).map((buf, idx) => {
    if (buf.uri && buf.uri.startsWith("data:")) {
      const comma = buf.uri.indexOf(",");
      const payload = comma >= 0 ? buf.uri.slice(comma + 1) : "";
      if (/;base64/i.test(buf.uri.slice(0, Math.max(comma, 0)))) return decodeBase64ToBytes(payload);
      return new TextEncoder().encode(decodeURIComponent(payload));
    }
    if (idx === 0 && binChunk) return binChunk;
    // External URIs cannot be fetched synchronously by design; treat as empty.
    return new Uint8Array(0);
  });
  if (buffers.length === 0 && binChunk) buffers.push(binChunk);

  const meshesOut: TriMeshData[] = [];
  const gltfMeshes = doc.meshes ?? [];

  const buildMesh = (
    meshIndex: number,
    matrix: Mat4,
    nodeName: string | undefined,
  ): TriMeshData[] => {
    const src = gltfMeshes[meshIndex];
    if (!src) return [];
    const out: TriMeshData[] = [];
    const prims = src.primitives ?? [];
    prims.forEach((prim, primIndex) => {
      const mode = prim.mode ?? 4;
      if (mode !== 4) return; // triangles only (mode 4 / undefined)
      const posAcc = readAccessor(prim.attributes?.["POSITION"], doc, buffers);
      if (!posAcc || posAcc.length === 0) return;
      const positions: Pt[] = posAcc.map((row) =>
        applyMat4Point(matrix, [row[0] ?? 0, row[1] ?? 0, row[2] ?? 0]),
      );
      const normAcc = readAccessor(prim.attributes?.["NORMAL"], doc, buffers);
      const normals = normAcc && normAcc.length === positions.length
        ? normAcc.map((row) => applyMat4Direction(matrix, [row[0] ?? 0, row[1] ?? 0, row[2] ?? 0]))
        : null;
      const idxAcc = readAccessor(prim.indices, doc, buffers);
      let indices: number[];
      if (idxAcc && idxAcc.length > 0) {
        indices = idxAcc.map((row) => Math.trunc(row[0] ?? 0));
      } else {
        indices = positions.map((_, i) => i);
      }
      const label = nodeName || src.name || fallback;
      const primName = prims.length > 1 ? `${label}_${primIndex}` : label;
      out.push(makeMesh(primName, "Default", positions, indices, {
        color: gltfMaterialColor(doc, prim.material),
        normals,
      }));
    });
    return out;
  };

  const nodes = doc.nodes ?? [];
  const visitedMeshInstances = new Set<number>();
  const walk = (nodeIndex: number, parent: Mat4, depth: number): void => {
    if (depth > 64) return;
    const node = nodes[nodeIndex];
    if (!node) return;
    const local: Mat4 = node.matrix && node.matrix.length === 16
      ? [...node.matrix]
      : mat4FromTrs(node.translation, node.rotation, node.scale);
    const world = mat4Multiply(parent, local);
    if (node.mesh !== undefined) {
      visitedMeshInstances.add(node.mesh);
      meshesOut.push(...buildMesh(node.mesh, world, node.name));
    }
    for (const child of node.children ?? []) walk(child, world, depth + 1);
  };

  if (doc.scenes) {
    // A declared scene owns its roots, including a deliberately empty scene.
    // Other nodes and uninstantiated mesh definitions are not its geometry.
    const active = doc.scenes[doc.scene ?? 0];
    if (!active) throw new Error("Invalid glTF default scene index.");
    for (const node of active.nodes ?? []) walk(node, MAT4_IDENTITY(), 0);
  } else {
    // Preserve the standalone geometry-library fallback only for scene-less assets.
    const referenced = new Set<number>(nodes.flatMap((n) => n.children ?? []));
    nodes.forEach((_, i) => { if (!referenced.has(i)) walk(i, MAT4_IDENTITY(), 0); });
    gltfMeshes.forEach((_, i) => {
      if (!visitedMeshInstances.has(i)) meshesOut.push(...buildMesh(i, MAT4_IDENTITY(), undefined));
    });
  }

  meshesOut.forEach((m, i) => {
    m.id = meshesOut.length === 1 ? m.name || fallback : `${m.name || fallback}_${i}`;
  });
  return { meshes: meshesOut, curves: [] };
}

/* ------------------------------------------------------------------ */
/* TOMO3D `.3dm` chunks (see meshesAndCurvesTo3dmBytes)             */
/* ------------------------------------------------------------------ */

export function parse3dmBytes(bytes: Uint8Array, name?: string): CadImportResult {
  const fallback = baseName(name, "imported");
  const meshes: TriMeshData[] = [];
  const curves: CurveData[] = [];
  if (bytes.byteLength < 12) return { meshes, curves };

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const readU16 = (off: number): number => view.getUint16(off, true);
  const readU32 = (off: number): number => view.getUint32(off, true);
  const readString = (off: number, len: number): string =>
    decodeText(bytes.subarray(off, off + len));

  // Header: 32-byte banner + u32 version (60) + u32 minor (6) = 40 bytes,
  // then chunks. Files without that banner are scanned for chunk types.
  const hasBanner = decodeText(bytes.subarray(0, Math.min(32, bytes.byteLength))).startsWith("3D Geometry");
  // openNURBS starts with TCODE_COMMENTBLOCK, unlike either TOMO version prefix.
  if (hasBanner && bytes.length >= 40 && readU32(32) === 1) {
    throw new Error("请在 Web 端单独选择或拖入一个 Rhino 原生 3DM。其他路径可改用 DXF（基础几何）或 OBJ（网格）。Native Rhino 3DM: on Web, choose or drop one file at a time. For other paths, use DXF for basic geometry or OBJ for meshes.");
  }
  let offset = hasBanner ? 40 : 0;

  const isKnownType = (t: string): boolean =>
    t === "META" || t === "MESH" || t === "CURV" || t === "END " || t === "VCOL";

  /* v2 META material props, applied to meshes (by order) after parsing. */
  let metaMeshProps: unknown[] | null = null;

  while (offset + 8 <= bytes.byteLength) {
    const type = readString(offset, 4);
    if (!isKnownType(type)) {
      if (hasBanner) break;
      // Tolerate leading junk in foreign files: scan forward for a chunk.
      offset += 1;
      continue;
    }
    const payloadLength = readU32(offset + 4);
    const start = offset + 8;
    const end = Math.min(bytes.byteLength, start + payloadLength);
    if (type === "END ") break;

    if (type === "MESH") {
      let p = start;
      if (p + 2 > end) break;
      const nameLen = readU16(p); p += 2;
      const meshName = readString(p, Math.min(nameLen, Math.max(0, end - p))) || fallback;
      p += nameLen;
      if (p + 2 > end) break;
      const layerLen = readU16(p); p += 2;
      const layer = readString(p, Math.min(layerLen, Math.max(0, end - p))) || "Default";
      p += layerLen;
      if (p + 12 > end) break;
      const posCount = readU32(p);
      const idxCount = readU32(p + 4);
      const normCount = readU32(p + 8);
      p += 12;
      const positions: Pt[] = [];
      for (let i = 0; i < posCount && p + 12 <= end; i += 1) {
        const pt = finitePt(view.getFloat32(p, true), view.getFloat32(p + 4, true), view.getFloat32(p + 8, true));
        if (pt) positions.push(pt);
        p += 12;
      }
      const indices: number[] = [];
      for (let i = 0; i < idxCount && p + 4 <= end; i += 1) {
        indices.push(readU32(p));
        p += 4;
      }
      const normals: Pt[] = [];
      for (let i = 0; i < normCount && p + 12 <= end; i += 1) {
        const pt = finitePt(view.getFloat32(p, true), view.getFloat32(p + 4, true), view.getFloat32(p + 8, true));
        if (pt) normals.push(pt);
        p += 12;
      }
      if (positions.length > 0 && indices.length > 0) {
        meshes.push(makeMesh(meshName, layer, positions, indices, {
          normals: normals.length === positions.length ? normals : null,
        }));
      }
    } else if (type === "CURV") {
      let p = start;
      if (p + 2 > end) break;
      const nameLen = readU16(p); p += 2;
      const curveName = readString(p, Math.min(nameLen, Math.max(0, end - p))) || "curve";
      p += nameLen;
      if (p + 2 > end) break;
      const layerLen = readU16(p); p += 2;
      const layer = readString(p, Math.min(layerLen, Math.max(0, end - p))) || "Default";
      p += layerLen;
      if (p + 5 > end) break;
      const pointCount = readU32(p);
      const closedByte = bytes[p + 4] ?? 0;
      p += 5;
      const pts: Pt[] = [];
      for (let i = 0; i < pointCount && p + 12 <= end; i += 1) {
        const pt = finitePt(view.getFloat32(p, true), view.getFloat32(p + 4, true), view.getFloat32(p + 8, true));
        if (pt) pts.push(pt);
        p += 12;
      }
      if (pts.length > 0) {
        curves.push(makeCurve(curveName, pts, {
          closed: closedByte !== 0,
          layer,
          kind: closedByte !== 0 ? "Polygon" : "Polyline",
        }));
      }
    } else if (type === "META") {
      /* v2: capture meshProps for material restoration below; legacy META
         without them simply leaves the defaults untouched. */
      try {
        const parsed = JSON.parse(readString(start, end - start)) as { meshProps?: unknown };
        if (Array.isArray(parsed.meshProps)) metaMeshProps = parsed.meshProps;
      } catch {
        /* malformed META: ignore, geometry chunks still parse */
      }
    } else if (type === "VCOL") {
      /* v2 heatmap chunk for the most recent MESH: u32 colorCount, RGB
         bytes, u32 metaJsonLen, UTF-8 heatmapMeta JSON. */
      const target = meshes[meshes.length - 1];
      if (target) {
        let p = start;
        if (p + 4 <= end) {
          const colorCount = readU32(p);
          p += 4;
          const byteCount = Math.min(colorCount * 3, Math.max(0, end - p));
          if (colorCount > 0 && colorCount === target.positions.length && byteCount >= colorCount * 3) {
            const cols: [number, number, number][] = [];
            for (let i = 0; i < colorCount; i += 1) {
              cols.push([bytes[p + i * 3] ?? 0, bytes[p + i * 3 + 1] ?? 0, bytes[p + i * 3 + 2] ?? 0]);
            }
            target.vertexColors = cols;
          }
          p += colorCount * 3;
          if (p + 4 <= end) {
            const metaLen = readU32(p);
            p += 4;
            if (metaLen > 0 && p + metaLen <= end + 0) {
              try {
                const metaJson = JSON.parse(readString(p, Math.min(metaLen, Math.max(0, end - p)))) as TriMeshData["heatmapMeta"];
                if (metaJson && typeof metaJson === "object") target.heatmapMeta = metaJson;
              } catch {
                /* malformed heatmap JSON: keep vertex colors, drop meta */
              }
            }
          }
        }
      }
    }
    // META handled above; unknown payloads are skipped by length.
    offset = start + payloadLength;
  }

  /* Restore v2 per-mesh material props (META order == MESH order). */
  if (metaMeshProps) {
    metaMeshProps.forEach((entry, i) => {
      const mesh = meshes[i];
      if (!mesh || !entry || typeof entry !== "object") return;
      const props = entry as { color?: unknown; opacity?: unknown; roughness?: unknown; metalness?: unknown };
      if (Array.isArray(props.color) && props.color.length >= 3) {
        mesh.color = [0, 1, 2].map((ch) => {
          const v = Number((props.color as unknown[])[ch]);
          return Number.isFinite(v) ? Math.min(255, Math.max(0, Math.round(v))) : 0;
        }) as [number, number, number];
      }
      const opacity = Number(props.opacity);
      if (Number.isFinite(opacity)) mesh.opacity = opacity;
      const roughness = Number(props.roughness);
      if (Number.isFinite(roughness)) mesh.roughness = roughness;
      const metalness = Number(props.metalness);
      if (Number.isFinite(metalness)) mesh.metalness = metalness;
    });
  }

  meshes.forEach((m, i) => {
    if (!m.id) m.id = m.name || `${fallback}_${i}`;
  });
  return { meshes, curves };
}

/* ------------------------------------------------------------------ */
/* Unified router                                                      */
/* ------------------------------------------------------------------ */

function extensionOf(filename: string): string {
  const clean = filename.trim().split(/[?#]/)[0] ?? "";
  const dot = clean.lastIndexOf(".");
  if (dot < 0) return "";
  const slash = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  return dot > slash ? clean.slice(dot).toLowerCase() : "";
}

function sniffFormat(bytes: Uint8Array): string {
  if (
    bytes.byteLength >= 4 &&
    bytes[0] === 0x67 && bytes[1] === 0x6c && bytes[2] === 0x54 && bytes[3] === 0x46
  ) return ".glb";
  const headBytes = bytes.subarray(0, Math.min(bytes.byteLength, 1024));
  const head = decodeText(headBytes);
  const trimmed = head.trimStart();
  if (trimmed.startsWith("{") && /"(asset|meshes|accessors)"/.test(trimmed)) return ".gltf";
  if (head.startsWith("3D Geometry")) return ".3dm";
  if (/^ply\b/i.test(trimmed)) return ".ply";
  if (/^\s*solid\b/i.test(head) || stlBinaryTriangleCount(bytes) !== null) return ".stl";
  if (/^OFF\b/.test(trimmed) || /^\d+\s+\d+\s+\d+\s*(\n|$)/.test(trimmed.slice(0, 128))) return ".off";
  if (/<svg\b/i.test(head) || /<(line|polyline|polygon|rect|circle|path)\b/i.test(head)) return ".svg";
  if (/\bSECTION\b/.test(head) && /\$ACADVER|ENTITIES/.test(head)) return ".dxf";
  if (/(^|\n)\s*v\s/.test(head) && /(^|\n)\s*f\s/.test(head)) return ".obj";
  return "";
}

export function importCadFileBytes(filename: string, bytes: Uint8Array): CadImportResult {
  const name = baseName(filename, "imported");
  let ext = extensionOf(filename);
  if (ext !== ".dxf" && !SUPPORTED_CAD_IMPORT_EXTENSIONS.includes(ext as (typeof SUPPORTED_CAD_IMPORT_EXTENSIONS)[number])) {
    ext = sniffFormat(bytes);
  }
  if (ext === ".dxf") {
    throw new Error("Use ImportCAD to open a correctly named ASCII .dxf and verify the drawing units. 请通过 ImportCAD 打开扩展名为 .dxf 的 ASCII DXF 并核对原图单位。");
  }
  switch (ext) {
    case ".obj":
      return parseObj(decodeText(bytes), name);
    case ".stl":
      return parseStlBytes(bytes, name);
    case ".ply":
      return parsePlyBytes(bytes, name);
    case ".gltf":
    case ".glb":
      return parseGltfOrGlbBytes(bytes, name);
    case ".svg":
      return parseSvgCurves(decodeText(bytes));
    case ".off":
      return parseOff(decodeText(bytes), name);
    case ".3dm":
      return parse3dmBytes(bytes, name);
    default:
      throw new Error(
        `Unsupported CAD import format for "${filename}". ` +
        `Supported formats: ${SUPPORTED_CAD_IMPORT_EXTENSIONS.join(", ")}.`,
      );
  }
}
