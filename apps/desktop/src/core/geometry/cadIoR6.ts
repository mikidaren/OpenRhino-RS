/*
 * Wave R6-6B2: multi-format file I/O for the browser-preview bridge —
 * DXF, glTF/GLB, PLY, 2D SVG, 2D PDF and TOMO exchange `.3dm` (legacy
 * header + structured chunks). Pure serializers/parsers live here (no
 * Tauri dependency) so they can be unit-tested headlessly; the browser
 * download helper is the only DOM-touching function. Re-exported from
 * `cadIo.ts` for the existing import surface.
 */
import type { CurveData, TriMeshData } from "../../types/blueprint";
import { copyPt, crossPt, emptyMeshData, normalizePt, subPt, toPt } from "./math";
import type { Pt } from "./math";

/* ------------------------------------------------------------------ */
/* Small local helpers (duplicated from cadIo.ts to avoid a cycle:    */
/* cadIo.ts re-exports this module).                                  */
/* ------------------------------------------------------------------ */

function fmt(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Number.parseFloat(value.toFixed(6));
  return String(rounded);
}

function displayBaseName(filename: string, fallback: string): string {
  const clean = filename.trim().split(/[\\/]/).filter((s) => s.length > 0).pop();
  return clean && clean.trim() ? clean.trim() : fallback;
}

function escXml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function trianglesOf(mesh: TriMeshData): [number, number, number][] {
  const triangles: [number, number, number][] = [];
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      triangles.push([mesh.indices[i] as number, mesh.indices[i + 1] as number, mesh.indices[i + 2] as number]);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) {
      triangles.push([i, i + 1, i + 2]);
    }
  }
  return triangles;
}

function resolvedIndices(mesh: TriMeshData): number[] {
  if (mesh.indices.length >= 3) return [...mesh.indices];
  return mesh.positions.map((_, i) => i);
}

/** Smooth vertex normals accumulated from face normals (flat for soup vertices). */
function computeVertexNormals(positions: Pt[], indices: number[]): Pt[] {
  const acc: Pt[] = positions.map(() => [0, 0, 0]);
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = indices[i] as number;
    const b = indices[i + 1] as number;
    const c = indices[i + 2] as number;
    const pa = positions[a];
    const pb = positions[b];
    const pc = positions[c];
    if (!pa || !pb || !pc) continue;
    const n = crossPt(subPt(pb, pa), subPt(pc, pa));
    acc[a] = [acc[a][0] + n[0], acc[a][1] + n[1], acc[a][2] + n[2]];
    acc[b] = [acc[b][0] + n[0], acc[b][1] + n[1], acc[b][2] + n[2]];
    acc[c] = [acc[c][0] + n[0], acc[c][1] + n[1], acc[c][2] + n[2]];
  }
  return acc.map((n) => normalizePt(n, [0, 0, 1]));
}

function usableNormals(mesh: TriMeshData): Pt[] | null {
  if (mesh.normals.length !== mesh.positions.length || mesh.positions.length === 0) return null;
  if (!mesh.normals.every((n) => n.every(Number.isFinite))) return null;
  return mesh.normals.map((n) => normalizePt(n, [0, 0, 1]));
}

function meshNormals(mesh: TriMeshData): Pt[] {
  const provided = usableNormals(mesh);
  if (provided) return provided;
  return computeVertexNormals(mesh.positions, resolvedIndices(mesh));
}

/** Fill normals (smooth/flat fallback) + deduplicated feature edges in place. */
function finishParsedMesh(mesh: TriMeshData, providedNormals?: Pt[] | null): TriMeshData {
  const indices = resolvedIndices(mesh);
  if (providedNormals && providedNormals.length === mesh.positions.length && mesh.positions.length > 0) {
    mesh.normals = providedNormals.map((n) => normalizePt(copyPt(n), [0, 0, 1]));
  } else {
    mesh.normals = computeVertexNormals(mesh.positions, indices.length >= 3 ? indices : []);
  }
  mesh.edges = [];
  const seen = new Set<string>();
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const tri = [indices[i] as number, indices[i + 1] as number, indices[i + 2] as number];
    for (let e = 0; e < 3; e += 1) {
      const x = tri[e] as number;
      const y = tri[(e + 1) % 3] as number;
      const key = x < y ? `${x}_${y}` : `${y}_${x}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const px = mesh.positions[x];
      const py = mesh.positions[y];
      if (px && py) mesh.edges.push(copyPt(px), copyPt(py));
    }
  }
  return mesh;
}

function meshFromTriangles(
  name: string,
  layer: string,
  tris: [Pt, Pt, Pt][],
  color: [number, number, number] = [170, 175, 182],
): TriMeshData {
  const mesh = emptyMeshData(name || "imported");
  mesh.id = name || "imported";
  mesh.layer = layer || "Default";
  mesh.color = [...color] as [number, number, number];
  tris.forEach(([a, b, c], i) => {
    const base = mesh.positions.length;
    mesh.positions.push(copyPt(a), copyPt(b), copyPt(c));
    mesh.indices.push(base, base + 1, base + 2);
    void i;
  });
  return finishParsedMesh(mesh);
}

interface Bounds2D {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export type SheetView = "top" | "front" | "right";

// Match Make2D world axes in both the bounds pass and drawing pass.
// Project on demand, without copying or mutating the 3D scene.
function projectSheet<T>(view: SheetView, emit: (u: number, v: number) => T) {
  return (x: number, y: number, z: number): T => {
    if (view === "front") return emit(x, z);
    if (view === "right") return emit(y, z);
    return emit(x, y);
  };
}

function sceneBounds2D(meshes: TriMeshData[], curves: CurveData[], view: SheetView = "top"): Bounds2D {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const eat = (x: number, y: number): void => {
    if (!Number.isFinite(x) || !Number.isFinite(y)) return;
    if (x < minX) minX = x;
    if (y < minY) minY = y;
    if (x > maxX) maxX = x;
    if (y > maxY) maxY = y;
  };
  const include = projectSheet(view, eat);
  meshes.forEach((m) => m.positions.forEach((p) => include(...p)));
  curves.forEach((c) => c.points.forEach((p) => include(p.x, p.y, p.z)));
  if (!Number.isFinite(minX)) return { minX: 0, minY: 0, maxX: 1, maxY: 1 };
  return { minX, minY, maxX, maxY };
}

/** Fit XY bounds into a width×height box; `flipY` for SVG (screen coords). */
function makeFit(
  meshes: TriMeshData[],
  curves: CurveData[],
  width: number,
  height: number,
  margin: number,
  flipY: boolean,
  view: SheetView,
): (x: number, y: number, z: number) => [number, number] {
  const b = sceneBounds2D(meshes, curves, view);
  const spanX = b.maxX - b.minX > 0 ? b.maxX - b.minX : 1;
  const spanY = b.maxY - b.minY > 0 ? b.maxY - b.minY : 1;
  const availW = Math.max(1, width - margin * 2);
  const availH = Math.max(1, height - margin * 2);
  const scale = Math.min(availW / spanX, availH / spanY);
  const extraX = (availW - spanX * scale) / 2;
  const extraY = (availH - spanY * scale) / 2;
  return projectSheet<[number, number]>(view, (x, y) => {
    const sx = margin + extraX + (x - b.minX) * scale;
    const sy = flipY
      ? height - margin - extraY - (y - b.minY) * scale
      : margin + extraY + (y - b.minY) * scale;
    return [sx, sy];
  });
}

function encodeUtf8(text: string): Uint8Array {
  return new TextEncoder().encode(text);
}

function concatBytes(parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((sum, p) => sum + p.byteLength, 0);
  const out = new Uint8Array(total);
  let offset = 0;
  parts.forEach((p) => {
    out.set(p, offset);
    offset += p.byteLength;
  });
  return out;
}

function u16le(value: number): Uint8Array {
  const buf = new Uint8Array(2);
  new DataView(buf.buffer).setUint16(0, value & 0xffff, true);
  return buf;
}

function u32le(value: number): Uint8Array {
  const buf = new Uint8Array(4);
  new DataView(buf.buffer).setUint32(0, value >>> 0, true);
  return buf;
}

function f32leArray(values: number[]): Uint8Array {
  const buf = new Uint8Array(values.length * 4);
  const view = new DataView(buf.buffer);
  values.forEach((v, i) => view.setFloat32(i * 4, Number.isFinite(v) ? v : 0, true));
  return buf;
}

function base64Encode(bytes: Uint8Array): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const b0 = bytes[i] as number;
    const has1 = i + 1 < bytes.length;
    const has2 = i + 2 < bytes.length;
    const b1 = has1 ? (bytes[i + 1] as number) : 0;
    const b2 = has2 ? (bytes[i + 2] as number) : 0;
    out += alphabet[b0 >> 2];
    out += alphabet[((b0 & 0x03) << 4) | (b1 >> 4)];
    out += has1 ? alphabet[((b1 & 0x0f) << 2) | (b2 >> 6)] : "=";
    out += has2 ? alphabet[b2 & 0x3f] : "=";
  }
  return out;
}

/* ------------------------------------------------------------------ */
/* downloadBytes                                                      */
/* ------------------------------------------------------------------ */

export function downloadBytes(filename: string, bytes: Uint8Array, mime: string): string {
  if (typeof document === "undefined") {
    throw new Error("Browser download is not available in this environment.");
  }
  const name = displayBaseName(filename, "openrhino_export");
  const blob = new Blob([bytes.slice()], { type: mime });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return name;
}

/* ------------------------------------------------------------------ */
/* DXF (ASCII, R12-style ENTITIES: 3DFACE + POLYLINE/VERTEX)           */
/* ------------------------------------------------------------------ */

function dxfLayerName(raw: string | undefined): string {
  const clean = (raw || "Default").replace(/[<>\\/:?*"=|]/g, "_").trim();
  return clean ? clean.slice(0, 255) : "Default";
}

export function meshesAndCurvesToDxf(meshes: TriMeshData[], curves: CurveData[]): string {
  const lines: string[] = [];
  const pair = (code: number, value: string | number): void => {
    lines.push(String(code));
    lines.push(String(value));
  };
  pair(0, "SECTION");
  pair(2, "HEADER");
  pair(9, "$ACADVER");
  pair(1, "AC1009");
  pair(9, "$INSUNITS");
  pair(70, 6); // model coordinates are in metres, not millimetres
  pair(0, "ENDSEC");
  pair(0, "SECTION");
  pair(2, "ENTITIES");

  meshes.forEach((mesh) => {
    const layer = dxfLayerName(mesh.layer);
    trianglesOf(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) return;
      pair(0, "3DFACE");
      pair(8, layer);
      pair(10, fmt(pa[0])); pair(20, fmt(pa[1])); pair(30, fmt(pa[2]));
      pair(11, fmt(pb[0])); pair(21, fmt(pb[1])); pair(31, fmt(pb[2]));
      pair(12, fmt(pc[0])); pair(22, fmt(pc[1])); pair(32, fmt(pc[2]));
      pair(13, fmt(pc[0])); pair(23, fmt(pc[1])); pair(33, fmt(pc[2]));
    });
  });

  const finiteDxf = (n:number) => Number.isFinite(n) ? n : 0;
  curves.forEach((curve) => {
    const layer = dxfLayerName(curve.layer);
    if (curve.points.length === 1) {
      const p = curve.points[0] as { x: number; y: number; z: number };
      pair(0, "POINT");
      pair(8, layer);
      pair(10, fmt(p.x)); pair(20, fmt(p.y)); pair(30, fmt(p.z));
      return;
    }
    if (curve.points.length < 2) return;
    const spatial = curve.points.some(p => p.z !== 0);
    pair(0, "POLYLINE");
    pair(8, layer);
    pair(66, 1); // vertices follow
    pair(10, 0); pair(20, 0); pair(30, 0);
    pair(70, (spatial ? 8 : 0) | (curve.closed ? 1 : 0));
    curve.points.forEach((p) => {
      pair(0, "VERTEX");
      pair(8, layer);
      pair(10, finiteDxf(p.x)); pair(20, finiteDxf(p.y)); pair(30, finiteDxf(p.z));
      if (spatial) pair(70, 32);
    });
    pair(0, "SEQEND");
    pair(8, layer);
  });

  pair(0, "ENDSEC");
  pair(0, "EOF");
  return `${lines.join("\n")}\n`;
}

export function parseDxf(text: string): { meshes: TriMeshData[]; curves: CurveData[] } {
  const curves: CurveData[] = [];
  const facesByLayer = new Map<string, [Pt, Pt, Pt][]>();
  const lines = text.split(/\r?\n/);

  let entity: string | null = null;
  let layer = "Default";
  let faceSlots: Pt[] = []; // index-mapped partial vertices for 3DFACE
  let lineStart: Pt = [0, 0, 0];
  let lineEnd: Pt = [0, 0, 0];
  let hasLineStart = false;
  let hasLineEnd = false;
  let point: Pt = [0, 0, 0];
  let hasPoint = false;
  let circleCenter: Pt = [0, 0, 0];
  let circleRadius = 0;
  let arcStartDeg = 0;
  let arcEndDeg = 0;
  let closed = false;
  let polylinePoints: Pt[] = [];
  let pendingPolyline: { layer: string; closed: boolean; points: Pt[] } | null = null;
  let lwPoints: Pt[] = [];
  let vertex: Pt = [0, 0, 0];

  // DXF 3DFACE group codes: 10/20/30 = vertex 0, 11/21/31 = vertex 1, …
  const slotIndex = (code: number): number => (code >= 10 && code <= 33 ? code % 10 : -1);

  const flushVertex = (): void => {
    if (entity === "VERTEX") polylinePoints.push(copyPt(vertex));
  };

  const flush = (): void => {
    if (!entity) return;
    if (entity === "3DFACE") {
      const pts = faceSlots.filter(
        (p): p is Pt => !!p && p.every((v) => typeof v === "number" && Number.isFinite(v)),
      );
      if (pts.length >= 3) {
        const key = layer || "Default";
        const arr = facesByLayer.get(key) ?? [];
        arr.push([pts[0] as Pt, pts[1] as Pt, pts[2] as Pt]);
        const fourth = pts[3];
        const third = pts[2];
        const isQuad =
          fourth !== undefined &&
          third !== undefined &&
          (Math.abs(fourth[0] - third[0]) > 1e-12 ||
            Math.abs(fourth[1] - third[1]) > 1e-12 ||
            Math.abs(fourth[2] - third[2]) > 1e-12);
        if (isQuad && fourth) arr.push([pts[0] as Pt, pts[2] as Pt, fourth]);
        facesByLayer.set(key, arr);
      }
    } else if (entity === "LINE" && hasLineStart && hasLineEnd) {
      curves.push({
        name: "LINE",
        layer,
        points: [
          { x: lineStart[0], y: lineStart[1], z: lineStart[2] },
          { x: lineEnd[0], y: lineEnd[1], z: lineEnd[2] },
        ],
        closed: false,
        kind: "Line",
      });
    } else if (entity === "POINT" && hasPoint) {
      curves.push({
        name: "POINT",
        layer,
        points: [{ x: point[0], y: point[1], z: point[2] }],
        closed: false,
        kind: "Polyline",
      });
    } else if (entity === "LWPOLYLINE" && lwPoints.length >= 1) {
      curves.push({
        name: "LWPOLYLINE",
        layer,
        points: lwPoints.map((p) => ({ x: p[0], y: p[1], z: p[2] })),
        closed,
        kind: closed ? "Polygon" : "Polyline",
      });
    } else if (entity === "POLYLINE") {
      // POLYLINE segments are emitted on SEQEND (see emitPendingPolyline):
      // VERTEX sub-entities follow, so the curve is not complete yet here.
      void 0;
    } else if (entity === "CIRCLE" && circleRadius > 0) {
      const pts: Pt[] = [];
      const segments = 64;
      for (let i = 0; i < segments; i += 1) {
        const a = (i / segments) * Math.PI * 2;
        pts.push([
          circleCenter[0] + circleRadius * Math.cos(a),
          circleCenter[1] + circleRadius * Math.sin(a),
          circleCenter[2],
        ]);
      }
      curves.push({
        name: "CIRCLE",
        layer,
        points: pts.map((p) => ({ x: p[0], y: p[1], z: p[2] })),
        closed: true,
        kind: "Circle",
      });
    } else if (entity === "ARC" && circleRadius > 0) {
      let span = arcEndDeg - arcStartDeg;
      while (span <= 0) span += 360;
      while (span > 360) span -= 360;
      const segments = Math.max(2, Math.round(span / 5));
      const pts: Pt[] = [];
      for (let i = 0; i <= segments; i += 1) {
        const a = ((arcStartDeg + (span * i) / segments) * Math.PI) / 180;
        pts.push([
          circleCenter[0] + circleRadius * Math.cos(a),
          circleCenter[1] + circleRadius * Math.sin(a),
          circleCenter[2],
        ]);
      }
      curves.push({
        name: "ARC",
        layer,
        points: pts.map((p) => ({ x: p[0], y: p[1], z: p[2] })),
        closed: false,
        kind: "Arc",
      });
    }
  };

  const emitPendingPolyline = (): void => {
    if (!pendingPolyline) return;
    const pending = pendingPolyline;
    pendingPolyline = null;
    polylinePoints = [];
    if (pending.points.length >= 1) {
      curves.push({
        name: "POLYLINE",
        layer: pending.layer,
        points: pending.points.map((p) => ({ x: p[0], y: p[1], z: p[2] })),
        closed: pending.closed,
        kind: pending.closed ? "Polygon" : "Polyline",
      });
    }
  };

  const resetTemps = (): void => {
    faceSlots = [];
    lineStart = [0, 0, 0];
    lineEnd = [0, 0, 0];
    hasLineStart = false;
    hasLineEnd = false;
    point = [0, 0, 0];
    hasPoint = false;
    circleCenter = [0, 0, 0];
    circleRadius = 0;
    arcStartDeg = 0;
    arcEndDeg = 360;
    closed = false;
    lwPoints = [];
    vertex = [0, 0, 0];
  };

  for (let i = 0; i + 1 < lines.length; i += 2) {
    const code = Number.parseInt((lines[i] as string).trim(), 10);
    const rawValue = lines[i + 1] as string;
    if (!Number.isFinite(code)) continue;
    const value = rawValue.trim();

    if (code === 0) {
      flushVertex();
      flush();
      const next = value.toUpperCase();
      if (pendingPolyline && next !== "VERTEX") emitPendingPolyline();
      if (next === "POLYLINE") {
        polylinePoints = [];
        pendingPolyline = { layer: "Default", closed: false, points: polylinePoints };
      }
      entity = next;
      layer = "Default";
      resetTemps();
      continue;
    }
    if (!entity) continue;
    if (code === 8) {
      layer = value || "Default";
      if (entity === "POLYLINE" && pendingPolyline) pendingPolyline.layer = layer;
      continue;
    }
    const num = Number.parseFloat(value);
    switch (entity) {
      case "3DFACE": {
        const slot = slotIndex(code);
        const axis = Math.floor(code / 10) - 1; // 10s=x, 20s=y, 30s=z
        if (slot >= 0 && slot <= 3 && axis >= 0 && axis <= 2 && Number.isFinite(num)) {
          while (faceSlots.length <= slot) faceSlots.push([Number.NaN, Number.NaN, Number.NaN]);
          (faceSlots[slot] as Pt)[axis] = num;
        }
        break;
      }
      case "LINE": {
        if (code === 10) { lineStart[0] = num; hasLineStart = true; }
        else if (code === 20) lineStart[1] = num;
        else if (code === 30) lineStart[2] = num;
        else if (code === 11) { lineEnd[0] = num; hasLineEnd = true; }
        else if (code === 21) lineEnd[1] = num;
        else if (code === 31) lineEnd[2] = num;
        break;
      }
      case "POINT": {
        if (code === 10) { point[0] = num; hasPoint = true; }
        else if (code === 20) point[1] = num;
        else if (code === 30) point[2] = num;
        break;
      }
      case "VERTEX": {
        if (code === 10) vertex[0] = num;
        else if (code === 20) vertex[1] = num;
        else if (code === 30) vertex[2] = num;
        break;
      }
      case "LWPOLYLINE": {
        if (code === 70) closed = (num & 1) !== 0;
        else if (code === 10) lwPoints.push([num, 0, 0]);
        else if (code === 20 && lwPoints.length > 0) (lwPoints[lwPoints.length - 1] as Pt)[1] = num;
        break;
      }
      case "POLYLINE": {
        if (code === 70) {
          closed = (num & 1) !== 0;
          if (pendingPolyline) pendingPolyline.closed = closed;
        }
        break;
      }
      case "CIRCLE":
      case "ARC": {
        if (code === 10) circleCenter[0] = num;
        else if (code === 20) circleCenter[1] = num;
        else if (code === 30) circleCenter[2] = num;
        else if (code === 40) circleRadius = num;
        else if (code === 50) arcStartDeg = num;
        else if (code === 51) arcEndDeg = num;
        break;
      }
      default:
        break;
    }
  }
  flushVertex();
  flush();
  emitPendingPolyline();

  const meshes: TriMeshData[] = [];
  facesByLayer.forEach((tris, layerName) => {
    if (tris.length === 0) return;
    const name = facesByLayer.size === 1 && layerName === "Default" ? "DXF" : layerName;
    const mesh = meshFromTriangles(name, layerName, tris);
    mesh.id = name;
    meshes.push(mesh);
  });
  return { meshes, curves };
}

/* ------------------------------------------------------------------ */
/* glTF / GLB                                                         */
/* ------------------------------------------------------------------ */

interface GltfBuild {
  bin: Uint8Array;
  accessors: Record<string, unknown>[];
  bufferViews: Record<string, unknown>[];
  meshes: Record<string, unknown>[];
  nodes: Record<string, unknown>[];
  materials: Record<string, unknown>[];
}

function buildGltf(meshes: TriMeshData[]): GltfBuild {
  const binParts: Uint8Array[] = [];
  let binLength = 0;
  const accessors: Record<string, unknown>[] = [];
  const bufferViews: Record<string, unknown>[] = [];
  const gltfMeshes: Record<string, unknown>[] = [];
  const nodes: Record<string, unknown>[] = [];
  const materials: Record<string, unknown>[] = [];

  const addView = (data: Uint8Array, target: number): number => {
    const pad = (4 - (binLength % 4)) % 4;
    if (pad > 0) {
      binParts.push(new Uint8Array(pad));
      binLength += pad;
    }
    const byteOffset = binLength;
    binParts.push(data);
    binLength += data.byteLength;
    bufferViews.push({ buffer: 0, byteOffset, byteLength: data.byteLength, target });
    return bufferViews.length - 1;
  };

  meshes.forEach((mesh) => {
    if (mesh.positions.length === 0) return;
    const normals = meshNormals(mesh);
    const posFlat: number[] = [];
    const normFlat: number[] = [];
    let minX = Infinity, minY = Infinity, minZ = Infinity;
    let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
    mesh.positions.forEach((p, i) => {
      posFlat.push(p[0], p[1], p[2]);
      const n = normals[i] ?? [0, 0, 1];
      normFlat.push(n[0], n[1], n[2]);
      if (p[0] < minX) minX = p[0];
      if (p[1] < minY) minY = p[1];
      if (p[2] < minZ) minZ = p[2];
      if (p[0] > maxX) maxX = p[0];
      if (p[1] > maxY) maxY = p[1];
      if (p[2] > maxZ) maxZ = p[2];
    });
    const indices = resolvedIndices(mesh);
    const maxIndex = indices.reduce((m, v) => Math.max(m, v), 0);
    const use32 = maxIndex > 65535;

    const posView = addView(f32leArray(posFlat), 34962);
    const posAccessor = accessors.length;
    accessors.push({
      bufferView: posView,
      componentType: 5126,
      count: mesh.positions.length,
      type: "VEC3",
      min: [minX, minY, minZ],
      max: [maxX, maxY, maxZ],
    });

    const normView = addView(f32leArray(normFlat), 34962);
    const normAccessor = accessors.length;
    accessors.push({
      bufferView: normView,
      componentType: 5126,
      count: mesh.positions.length,
      type: "VEC3",
    });

    let indexAccessor: number | undefined;
    if (indices.length >= 3) {
      let indexBytes: Uint8Array;
      if (use32) {
        indexBytes = new Uint8Array(indices.length * 4);
        const view = new DataView(indexBytes.buffer);
        indices.forEach((v, i) => view.setUint32(i * 4, v >>> 0, true));
      } else {
        indexBytes = new Uint8Array(indices.length * 2);
        const view = new DataView(indexBytes.buffer);
        indices.forEach((v, i) => view.setUint16(i * 2, v & 0xffff, true));
      }
      const idxView = addView(indexBytes, 34963);
      indexAccessor = accessors.length;
      accessors.push({
        bufferView: idxView,
        componentType: use32 ? 5125 : 5123,
        count: indices.length,
        type: "SCALAR",
      });
    }

    const color = mesh.color ?? [170, 175, 182];
    const materialIndex = materials.length;
    materials.push({
      name: mesh.name || `mesh_${materialIndex}`,
      pbrMetallicRoughness: {
        baseColorFactor: [
          Math.min(1, Math.max(0, (color[0] ?? 170) / 255)),
          Math.min(1, Math.max(0, (color[1] ?? 175) / 255)),
          Math.min(1, Math.max(0, (color[2] ?? 182) / 255)),
          Math.min(1, Math.max(0, mesh.opacity ?? 1)),
        ],
        roughnessFactor: Math.min(1, Math.max(0, mesh.roughness ?? 0.55)),
        metallicFactor: Math.min(1, Math.max(0, mesh.metalness ?? 0)),
      },
    });

    const primitive: Record<string, unknown> = {
      attributes: { POSITION: posAccessor, NORMAL: normAccessor },
      material: materialIndex,
    };
    if (indexAccessor !== undefined) primitive["indices"] = indexAccessor;
    const meshIndex = gltfMeshes.length;
    gltfMeshes.push({ name: mesh.name || mesh.id || `mesh_${meshIndex}`, primitives: [primitive] });
    nodes.push({ mesh: meshIndex, name: mesh.name || mesh.id || `mesh_${meshIndex}` });
  });

  return {
    bin: concatBytes(binParts),
    accessors,
    bufferViews,
    meshes: gltfMeshes,
    nodes,
    materials,
  };
}

function gltfJsonObject(meshes: TriMeshData[], embedded: boolean): Record<string, unknown> {
  const built = buildGltf(meshes);
  const buffer: Record<string, unknown> = { byteLength: built.bin.byteLength };
  if (embedded) {
    buffer["uri"] = `data:application/octet-stream;base64,${base64Encode(built.bin)}`;
  }
  const obj: Record<string, unknown> = {
    asset: { version: "2.0", generator: "OpenRhino-RS" },
    scene: 0,
    scenes: [{ nodes: built.nodes.map((_, i) => i), name: "OpenRhino-RS Scene" }],
    nodes: built.nodes,
    meshes: built.meshes,
    materials: built.materials,
    accessors: built.accessors,
    bufferViews: built.bufferViews,
    buffers: [buffer],
  };
  return obj;
}

export function meshesToGltfJson(meshes: TriMeshData[]): string {
  return `${JSON.stringify(gltfJsonObject(meshes, true), null, 2)}\n`;
}

export function meshesToGlbBytes(meshes: TriMeshData[]): Uint8Array {
  const built = buildGltf(meshes);
  const jsonObj: Record<string, unknown> = {
    asset: { version: "2.0", generator: "OpenRhino-RS" },
    scene: 0,
    scenes: [{ nodes: built.nodes.map((_, i) => i), name: "OpenRhino-RS Scene" }],
    nodes: built.nodes,
    meshes: built.meshes,
    materials: built.materials,
    accessors: built.accessors,
    bufferViews: built.bufferViews,
    buffers: [{ byteLength: built.bin.byteLength }],
  };
  const jsonBytes = encodeUtf8(JSON.stringify(jsonObj));
  const jsonPaddedLength = jsonBytes.byteLength + ((4 - (jsonBytes.byteLength % 4)) % 4);
  const binPaddedLength = built.bin.byteLength + ((4 - (built.bin.byteLength % 4)) % 4);
  const totalLength = 12 + 8 + jsonPaddedLength + 8 + binPaddedLength;

  const out = new Uint8Array(totalLength);
  const view = new DataView(out.buffer);
  view.setUint32(0, 0x46546c67, true); // "glTF"
  view.setUint32(4, 2, true); // version 2
  view.setUint32(8, totalLength, true);
  view.setUint32(12, jsonPaddedLength, true);
  view.setUint32(16, 0x4e4f534a, true); // "JSON"
  out.set(jsonBytes, 20);
  out.fill(0x20, 20 + jsonBytes.byteLength, 20 + jsonPaddedLength);
  const binHeader = 20 + jsonPaddedLength;
  view.setUint32(binHeader, binPaddedLength, true);
  view.setUint32(binHeader + 4, 0x004e4942, true); // "BIN\0"
  out.set(built.bin, binHeader + 8);
  // Remaining BIN padding stays zero.
  return out;
}

/* ------------------------------------------------------------------ */
/* PLY (ASCII for export; ASCII + binary for import)                  */
/* ------------------------------------------------------------------ */

export function meshesToPly(meshes: TriMeshData[]): string {
  let vertexCount = 0;
  let faceCount = 0;
  meshes.forEach((mesh) => {
    vertexCount += mesh.positions.length;
    faceCount += trianglesOf(mesh).length;
  });
  const lines: string[] = [
    "ply",
    "format ascii 1.0",
    "comment OpenRhino-RS PLY export",
    `element vertex ${vertexCount}`,
    "property float x",
    "property float y",
    "property float z",
    "property float nx",
    "property float ny",
    "property float nz",
    `element face ${faceCount}`,
    "property list uchar int vertex_indices",
    "end_header",
  ];
  meshes.forEach((mesh) => {
    const normals = meshNormals(mesh);
    mesh.positions.forEach((p, i) => {
      const n = normals[i] ?? [0, 0, 1];
      lines.push(`${fmt(p[0])} ${fmt(p[1])} ${fmt(p[2])} ${fmt(n[0])} ${fmt(n[1])} ${fmt(n[2])}`);
    });
  });
  let offset = 0;
  meshes.forEach((mesh) => {
    trianglesOf(mesh).forEach(([a, b, c]) => {
      lines.push(`3 ${a + offset} ${b + offset} ${c + offset}`);
    });
    offset += mesh.positions.length;
  });
  return `${lines.join("\n")}\n`;
}

interface PlyProp {
  isList: boolean;
  type: string;
  sizeType?: string;
  valueType?: string;
  name: string;
}

interface PlyElement {
  name: string;
  count: number;
  props: PlyProp[];
}

function plyScalarSize(type: string): number {
  const t = type.toLowerCase();
  if (t === "char" || t === "int8" || t === "uchar" || t === "uint8") return 1;
  if (t === "short" || t === "int16" || t === "ushort" || t === "uint16") return 2;
  if (t === "int" || t === "int32" || t === "uint" || t === "uint32" || t === "float" || t === "float32") return 4;
  if (t === "double" || t === "float64") return 8;
  return 4;
}

function plyReadScalar(view: DataView, offset: number, type: string, bigEndian: boolean): number {
  const t = type.toLowerCase();
  if (t === "char" || t === "int8") return view.getInt8(offset);
  if (t === "uchar" || t === "uint8") return view.getUint8(offset);
  if (t === "short" || t === "int16") return view.getInt16(offset, !bigEndian);
  if (t === "ushort" || t === "uint16") return view.getUint16(offset, !bigEndian);
  if (t === "int" || t === "int32") return view.getInt32(offset, !bigEndian);
  if (t === "uint" || t === "uint32") return view.getUint32(offset, !bigEndian);
  if (t === "double" || t === "float64") return view.getFloat64(offset, !bigEndian);
  return view.getFloat32(offset, !bigEndian);
}

export function parsePly(text: string): TriMeshData[] {
  const headerMatch = /end_header[^\n]*\n/.exec(text) ?? /end_header/.exec(text);
  if (!headerMatch || !/^ply\b/.test(text.trimStart())) return [];
  const headerText = text.slice(0, headerMatch.index);
  const dataStart = headerMatch.index + headerMatch[0].length;

  let format = "ascii 1.0";
  const elements: PlyElement[] = [];
  let current: PlyElement | null = null;
  headerText.split(/\r?\n/).forEach((raw) => {
    const line = raw.trim();
    if (line.startsWith("format ")) format = line.slice("format ".length).trim();
    else if (line.startsWith("element ")) {
      const parts = line.split(/\s+/);
      current = { name: parts[1] ?? "", count: Number.parseInt(parts[2] ?? "0", 10) || 0, props: [] };
      elements.push(current);
    } else if (line.startsWith("property ") && current) {
      const parts = line.split(/\s+/);
      if (parts[1] === "list") {
        current.props.push({
          isList: true,
          type: parts[4] ?? "",
          sizeType: parts[2] ?? "uchar",
          valueType: parts[3] ?? "int",
          name: parts[4] ?? "",
        });
      } else {
        current.props.push({ isList: false, type: parts[1] ?? "float", name: parts[2] ?? "" });
      }
    }
  });
  const vertexEl = elements.find((e) => e.name === "vertex");
  const faceEl = elements.find((e) => e.name === "face" || e.name === "faces");
  if (!vertexEl) return [];

  const positions: Pt[] = [];
  const providedNormals: Pt[] = [];
  let vertexColor: [number, number, number] | undefined;
  const faceIndices: number[] = [];

  const consumeVertex = (values: (number | number[])[]): void => {
    const get = (names: string[]): number => {
      for (const name of names) {
        const idx = vertexEl.props.findIndex((p) => p.name === name);
        if (idx >= 0) {
          const v = values[idx];
          if (typeof v === "number") return v;
        }
      }
      return 0;
    };
    positions.push([get(["x"]), get(["y"]), get(["z"])]);
    const nxIdx = vertexEl.props.findIndex((p) => ["nx", "normal_x"].includes(p.name));
    if (nxIdx >= 0) {
      providedNormals.push([
        get(["nx", "normal_x"]),
        get(["ny", "normal_y"]),
        get(["nz", "normal_z"]),
      ]);
    }
    if (!vertexColor) {
      const r = vertexEl.props.findIndex((p) => p.name === "red" || p.name === "r");
      const g = vertexEl.props.findIndex((p) => p.name === "green" || p.name === "g");
      const b = vertexEl.props.findIndex((p) => p.name === "blue" || p.name === "b");
      if (r >= 0 && g >= 0 && b >= 0) {
        const rv = values[r];
        const gv = values[g];
        const bv = values[b];
        if (typeof rv === "number" && typeof gv === "number" && typeof bv === "number") {
          const scale = rv > 1 || gv > 1 || bv > 1 ? 1 : 255;
          vertexColor = [
            Math.round(rv * scale),
            Math.round(gv * scale),
            Math.round(bv * scale),
          ];
        }
      }
    }
  };

  const consumeFace = (values: (number | number[])[]): void => {
    const listIdx = faceEl
      ? faceEl.props.findIndex(
          (p) => p.isList && ["vertex_indices", "vertex_index", "vertexindices"].includes(p.name),
        )
      : -1;
    const list = listIdx >= 0 ? values[listIdx] : values.find((v) => Array.isArray(v));
    if (!Array.isArray(list)) return;
    for (let i = 1; i + 1 < list.length; i += 1) {
      faceIndices.push(list[0] as number, list[i] as number, list[i + 1] as number);
    }
  };

  if (format.startsWith("ascii")) {
    const dataLines = text.slice(dataStart).split(/\r?\n/);
    let cursor = 0;
    const nextValues = (el: PlyElement): (number | number[])[] | null => {
      while (cursor < dataLines.length && (dataLines[cursor] as string).trim() === "") cursor += 1;
      if (cursor >= dataLines.length) return null;
      const tokens = (dataLines[cursor] as string).trim().split(/\s+/).map(Number);
      cursor += 1;
      const values: (number | number[])[] = [];
      let t = 0;
      el.props.forEach((prop) => {
        if (prop.isList) {
          const count = Math.max(0, Math.trunc(tokens[t] ?? 0));
          t += 1;
          values.push(tokens.slice(t, t + count));
          t += count;
        } else {
          values.push(tokens[t] ?? 0);
          t += 1;
        }
      });
      return values;
    };
    for (const el of elements) {
      for (let i = 0; i < el.count; i += 1) {
        const values = nextValues(el);
        if (!values) break;
        if (el === vertexEl) consumeVertex(values);
        else if (el === faceEl) consumeFace(values);
      }
    }
  } else {
    const bigEndian = format.includes("big");
    const rest = text.slice(dataStart);
    const bytes = new Uint8Array(rest.length);
    for (let i = 0; i < rest.length; i += 1) bytes[i] = rest.charCodeAt(i) & 0xff;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let offset = 0;
    const readRecord = (el: PlyElement): (number | number[])[] | null => {
      const values: (number | number[])[] = [];
      try {
        el.props.forEach((prop) => {
          if (prop.isList) {
            const count = Math.trunc(plyReadScalar(view, offset, prop.sizeType ?? "uchar", bigEndian));
            offset += plyScalarSize(prop.sizeType ?? "uchar");
            const arr: number[] = [];
            for (let k = 0; k < count; k += 1) {
              arr.push(plyReadScalar(view, offset, prop.valueType ?? "int", bigEndian));
              offset += plyScalarSize(prop.valueType ?? "int");
            }
            values.push(arr);
          } else {
            values.push(plyReadScalar(view, offset, prop.type, bigEndian));
            offset += plyScalarSize(prop.type);
          }
        });
      } catch {
        return null;
      }
      return values;
    };
    for (const el of elements) {
      for (let i = 0; i < el.count; i += 1) {
        const values = readRecord(el);
        if (!values) break;
        if (el === vertexEl) consumeVertex(values);
        else if (el === faceEl) consumeFace(values);
      }
    }
  }

  if (positions.length === 0) return [];
  const mesh = emptyMeshData("PLY");
  mesh.id = "PLY";
  mesh.layer = "Default";
  if (vertexColor) mesh.color = vertexColor;
  mesh.positions = positions;
  mesh.indices = faceIndices;
  return [finishParsedMesh(mesh, providedNormals.length === positions.length ? providedNormals : null)];
}

/* ------------------------------------------------------------------ */
/* 2D SVG (default: Top)                                              */
/* ------------------------------------------------------------------ */

export function sceneToSvg2D(meshes: TriMeshData[], curves: CurveData[], view: SheetView = "top"): string {
  // Mesh groups and linework share one document-wide SVG ID namespace.
  const nextSuffix = new Map<string, number>();
  const objectId = (name: string) => {
    const base = name.replace(/[\t\n\r ]+/g, "-");
    let id = base;
    let n = nextSuffix.get(base) ?? 2;
    while (nextSuffix.has(id)) id = `${base}-${n++}`;
    nextSuffix.set(base, n);
    if (id !== base) nextSuffix.set(id, 2);
    return escXml(id);
  };
  const width = 800;
  const height = 600;
  const toXY = makeFit(meshes, curves, width, height, 24, true, view);
  const pt = (x: number, y: number, z: number): string => {
    const [sx, sy] = toXY(x, y, z);
    return `${fmt(sx)},${fmt(sy)}`;
  };
  const lines: string[] = [
    `<?xml version="1.0" encoding="UTF-8"?>`,
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img">`,
    `<rect x="0" y="0" width="${width}" height="${height}" fill="#ffffff"/>`,
  ];
  meshes.forEach((mesh) => {
    const name = objectId(mesh.name || mesh.id || "mesh");
    lines.push(`<g id="${name}" stroke="#334155" stroke-width="1" fill="none">`);
    trianglesOf(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) return;
      lines.push(
        `<polygon points="${pt(...pa)} ${pt(...pb)} ${pt(...pc)}" fill="none" stroke="#334155" stroke-width="1"/>`,
      );
    });
    lines.push("</g>");
  });
  curves.forEach((curve) => {
    if (curve.points.length < 2) {
      if (curve.points.length === 1) {
        const p = curve.points[0];
        const [cx, cy] = toXY(p.x, p.y, p.z);
        lines.push(`<circle cx="${fmt(cx)}" cy="${fmt(cy)}" r="2" fill="#2563eb"/>`);
      }
      return;
    }
    const pts = [...curve.points.map((p) => pt(p.x, p.y, p.z))];
    if (curve.closed && pts.length > 1) pts.push(pts[0] as string);
    const name = objectId(curve.name || curve.kind || "curve");
    lines.push(
      `<polyline id="${name}" points="${pts.join(" ")}" fill="none" stroke="#2563eb" stroke-width="1.5"/>`,
    );
  });
  lines.push("</svg>");
  return `${lines.join("\n")}\n`;
}

/* ------------------------------------------------------------------ */
/* 2D PDF (vector, %PDF-1.4 with xref)                                */
/* ------------------------------------------------------------------ */

export function sceneToPdf2DBytes(meshes: TriMeshData[], curves: CurveData[], view: SheetView = "top"): Uint8Array {
  const pageW = 612;
  const pageH = 792;
  const toXY = makeFit(meshes, curves, pageW, pageH, 36, false, view);
  const moveLine = (x: number, y: number, z: number): string => {
    const [sx, sy] = toXY(x, y, z);
    return `${fmt(sx)} ${fmt(sy)}`;
  };

  const content: string[] = ["0.2 0.2 0.2 RG", "1 w"];
  meshes.forEach((mesh) => {
    trianglesOf(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) return;
      content.push(
        `${moveLine(...pa)} m`,
        `${moveLine(...pb)} l`,
        `${moveLine(...pc)} l`,
        "h S",
      );
    });
  });
  content.push("0.15 0.39 0.86 RG");
  curves.forEach((curve) => {
    if (curve.points.length === 0) return;
    curve.points.forEach((p, i) => {
      content.push(`${moveLine(p.x, p.y, p.z)} ${i === 0 ? "m" : "l"}`);
    });
    if (curve.closed && curve.points.length > 2) content.push("h");
    content.push("S");
  });
  const contentText = `${content.join("\n")}\n`;

  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${pageW} ${pageH}] /Contents 4 0 R /Resources << >> >>`,
    `<< /Length ${contentText.length} >>\nstream\n${contentText}endstream`,
  ];

  let pdf = "%PDF-1.4\n";
  const offsets: number[] = [];
  objects.forEach((body, i) => {
    offsets.push(pdf.length);
    pdf += `${i + 1} 0 obj\n${body}\nendobj\n`;
  });
  const xrefStart = pdf.length;
  pdf += `xref\n0 ${objects.length + 1}\n`;
  pdf += "0000000000 65535 f \n";
  offsets.forEach((off) => {
    pdf += `${String(off).padStart(10, "0")} 00000 n \n`;
  });
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xrefStart}\n%%EOF\n`;

  const bytes = new Uint8Array(pdf.length);
  for (let i = 0; i < pdf.length; i += 1) bytes[i] = pdf.charCodeAt(i) & 0xff;
  return bytes;
}

/* ------------------------------------------------------------------ */
/* TOMO exchange .3dm (private chunks, not native Rhino)               */
/*                                                                    */
/* Layout: 32-byte header string, u32 archive version (60 = v6),    */
/* then a sequence of chunks. Each chunk is                         */
/*   [4-byte ASCII type][u32le payloadLength][payload]              */
/* Chunk types: META (JSON), MESH (name/layer + f32 positions +     */
/* u32 indices + f32 normals), CURV (name/layer + f32 points),      */
/* END (empty terminator).                                          */
/* ------------------------------------------------------------------ */

function chunkBytes(type: string, payload: Uint8Array): Uint8Array {
  const typePadded = `${type}    `.slice(0, 4);
  return concatBytes([encodeUtf8(typePadded), u32le(payload.byteLength), payload]);
}

export function meshesAndCurvesTo3dmBytes(meshes: TriMeshData[], curves: CurveData[]): Uint8Array {
  const header = "3D Geometry File Format       60"; // 7 spaces; 32 bytes total
  const parts: Uint8Array[] = [encodeUtf8(header), u32le(60), u32le(6)];

  const bounds = sceneBounds2D(meshes, curves);
  /* v2 (Wave Q-25B): deduplicated layer table + per-mesh material props in
     META so color/opacity/roughness/metalness survive a .3dm round-trip. */
  const layerByName = new Map<string, { name: string; color: [number, number, number] }>();
  const noteLayer = (layer: string, color: unknown): void => {
    if (!layer || layerByName.has(layer)) return;
    const c = Array.isArray(color) && color.length >= 3 ? color : [255, 255, 255];
    layerByName.set(layer, {
      name: layer,
      color: [0, 1, 2].map((i) => {
        const v = Number((c as unknown[])[i]);
        return Number.isFinite(v) ? Math.min(255, Math.max(0, Math.round(v))) : 255;
      }) as [number, number, number],
    });
  };
  meshes.forEach((m) => noteLayer(m.layer || "Default", m.color));
  curves.forEach((c) => noteLayer(c.layer || "Default", (c as { color?: unknown }).color));
  const rgb3 = (c: unknown): [number, number, number] => {
    const arr = Array.isArray(c) ? c : [];
    return [0, 1, 2].map((i) => {
      const v = Number(arr[i]);
      return Number.isFinite(v) ? Math.min(255, Math.max(0, Math.round(v))) : 0;
    }) as [number, number, number];
  };
  const meta = {
    format: "OpenNURBS v6",
    generator: "OpenRhino-RS",
    version: 60,
    meshCount: meshes.length,
    curveCount: curves.length,
    bounds2d: bounds,
    layers: [...layerByName.values()],
    meshProps: meshes.map((m) => ({
      color: rgb3(m.color),
      opacity: Number.isFinite(m.opacity) ? (m.opacity as number) : 1,
      roughness: Number.isFinite(m.roughness) ? (m.roughness as number) : 0.72,
      metalness: Number.isFinite(m.metalness) ? (m.metalness as number) : 0.06,
    })),
  };
  parts.push(chunkBytes("META", encodeUtf8(JSON.stringify(meta))));

  meshes.forEach((mesh) => {
    const nameBytes = encodeUtf8(mesh.name || mesh.id || "mesh");
    const layerBytes = encodeUtf8(mesh.layer || "Default");
    const indices = resolvedIndices(mesh);
    const normals = meshNormals(mesh);
    const posFlat: number[] = [];
    mesh.positions.forEach((p) => posFlat.push(p[0], p[1], p[2]));
    const normFlat: number[] = [];
    normals.forEach((n) => normFlat.push(n[0], n[1], n[2]));
    const indexBytes = new Uint8Array(indices.length * 4);
    const indexView = new DataView(indexBytes.buffer);
    indices.forEach((v, i) => indexView.setUint32(i * 4, v >>> 0, true));
    const payload = concatBytes([
      u16le(nameBytes.byteLength),
      nameBytes,
      u16le(layerBytes.byteLength),
      layerBytes,
      u32le(mesh.positions.length),
      u32le(indices.length),
      u32le(normals.length),
      f32leArray(posFlat),
      indexBytes,
      f32leArray(normFlat),
    ]);
    parts.push(chunkBytes("MESH", payload));
    /* v2 VCOL chunk immediately after its MESH: per-vertex heatmap colors
       plus the heatmap metadata JSON. Emitted whenever the mesh carries
       valid vertex colors or heatmap metadata. */
    const vcols =
      Array.isArray(mesh.vertexColors) &&
      mesh.vertexColors.length === mesh.positions.length &&
      mesh.vertexColors.length > 0
        ? mesh.vertexColors
        : null;
    const heatmapMeta =
      mesh.heatmapMeta ??
      (mesh as { heatmap_meta?: TriMeshData["heatmapMeta"] }).heatmap_meta;
    if (vcols || heatmapMeta) {
      const count = vcols ? vcols.length : 0;
      const rgbBytes = new Uint8Array(count * 3);
      if (vcols) {
        vcols.forEach((c, i) => {
          for (let ch = 0; ch < 3; ch++) {
            const v = Number(c?.[ch]);
            rgbBytes[i * 3 + ch] = Number.isFinite(v)
              ? Math.min(255, Math.max(0, Math.round(v)))
              : 0;
          }
        });
      }
      const metaBytes = heatmapMeta ? encodeUtf8(JSON.stringify(heatmapMeta)) : new Uint8Array(0);
      const vcolPayload = concatBytes([
        u32le(count),
        rgbBytes,
        u32le(metaBytes.byteLength),
        metaBytes,
      ]);
      parts.push(chunkBytes("VCOL", vcolPayload));
    }
  });

  curves.forEach((curve) => {
    const nameBytes = encodeUtf8(curve.name || curve.kind || "curve");
    const layerBytes = encodeUtf8(curve.layer || "Default");
    const ptFlat: number[] = [];
    curve.points.forEach((p) => ptFlat.push(p.x, p.y, p.z));
    const payload = concatBytes([
      u16le(nameBytes.byteLength),
      nameBytes,
      u16le(layerBytes.byteLength),
      layerBytes,
      u32le(curve.points.length),
      new Uint8Array([curve.closed ? 1 : 0]),
      f32leArray(ptFlat),
    ]);
    parts.push(chunkBytes("CURV", payload));
  });

  parts.push(chunkBytes("END ", new Uint8Array(0)));
  return concatBytes(parts);
}
