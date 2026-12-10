import * as THREE from "three";
import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ types */

export type Make2DView = "top" | "front" | "right" | "perspective" | "4view";
export type DetailViewKind = Exclude<Make2DView, "4view">;
export type PaperSize = "A4" | "A3" | "A1";

export const PAPER_SIZES_MM: Record<PaperSize, { width: number; height: number }> = {
  A4: { width: 297, height: 210 },
  A3: { width: 420, height: 297 },
  A1: { width: 841, height: 594 },
};

interface AnnotationBase {
  id: string;
  selected?: boolean;
}

export type DraftingAnnotation =
  | (AnnotationBase & { kind: "dim_linear" | "dim_aligned"; p1: Vec3; p2: Vec3; gap: number; text?: string })
  | (AnnotationBase & { kind: "dim_rotated"; p1: Vec3; p2: Vec3; gap: number; angle?: number; text?: string })
  | (AnnotationBase & { kind: "dim_angle"; vertex: Vec3; p1: Vec3; p2: Vec3 })
  | (AnnotationBase & { kind: "dim_radius"; center: Vec3; point: Vec3 })
  | (AnnotationBase & { kind: "dim_diameter"; center: Vec3; points: Vec3[] })
  | (AnnotationBase & { kind: "dim_ordinate"; axis: "x" | "y" | "z"; coordinate: number })
  | (AnnotationBase & { kind: "dim_area"; boundary: Vec3[] })
  | (AnnotationBase & { kind: "dim_volume"; boundary: Vec3[] })
  | (AnnotationBase & { kind: "dim_curve_length"; curve: CurveData })
  | (AnnotationBase & { kind: "leader"; points: Vec3[]; text: string })
  | (AnnotationBase & { kind: "text"; value: string; insertion: Vec3; height: number })
  | (AnnotationBase & { kind: "dot"; position: Vec3; radius: number })
  | (AnnotationBase & { kind: "hatch"; boundary: Vec3[]; spacing: number; angleDeg: number; cross: boolean })
  | (AnnotationBase & { kind: "centermark"; center: Vec3; radius: number; lineLength: number })
  | (AnnotationBase & { kind: "revcloud"; points: Vec3[]; convex: boolean; width: number; height: number });

export interface DetailViewConfig {
  id: string;
  name: string;
  view: DetailViewKind;
  scale: number;
}

export interface LayoutSheet {
  paperSize: PaperSize;
  project: string;
  scale: string;
  date: string;
  drawingNo: string;
  details: DetailViewConfig[];
}

export function defaultLayoutSheet(): LayoutSheet {
  return {
    paperSize: "A4",
    project: "OpenRhino Project",
    scale: "1:100",
    date: new Date().toISOString().slice(0, 10),
    drawingNo: "A-101",
    details: [{ id: "detail-1", name: "Detail 1", view: "top", scale: 100 }],
  };
}

/* ------------------------------------------------------------ vec helpers */

const v3 = (x: number, y: number, z: number): Vec3 => ({ x, y, z });
const add = (a: Vec3, b: Vec3): Vec3 => v3(a.x + b.x, a.y + b.y, a.z + b.z);
const sub = (a: Vec3, b: Vec3): Vec3 => v3(a.x - b.x, a.y - b.y, a.z - b.z);
const mul = (a: Vec3, s: number): Vec3 => v3(a.x * s, a.y * s, a.z * s);
const dot = (a: Vec3, b: Vec3): number => a.x * b.x + a.y * b.y + a.z * b.z;
const cross = (a: Vec3, b: Vec3): Vec3 =>
  v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
const len = (a: Vec3): number => Math.hypot(a.x, a.y, a.z);
const dist = (a: Vec3, b: Vec3): number => len(sub(a, b));
function norm(a: Vec3): Vec3 {
  const l = len(a);
  return l > 1e-12 ? mul(a, 1 / l) : v3(0, 0, 1);
}
const lerpVec = (a: Vec3, b: Vec3, t: number): Vec3 =>
  v3(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t);
const fmt = (n: number): string => (Number.isFinite(n) ? n.toFixed(2) : "0.00");

/** Iterate triangles of a mesh as vertex-index triples. */
function meshTriangles(mesh: TriMeshData): [number, number, number][] {
  const tris: [number, number, number][] = [];
  const idx = mesh.indices ?? [];
  if (idx.length >= 3) {
    for (let i = 0; i + 2 < idx.length; i += 3) tris.push([idx[i], idx[i + 1], idx[i + 2]]);
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) tris.push([i, i + 1, i + 2]);
  }
  return tris;
}

function vertex(mesh: TriMeshData, i: number): Vec3 {
  const p = mesh.positions[i] ?? [0, 0, 0];
  return v3(p[0], p[1], p[2]);
}

function faceNormal(mesh: TriMeshData, tri: [number, number, number]): Vec3 {
  const a = vertex(mesh, tri[0]);
  const b = vertex(mesh, tri[1]);
  const c = vertex(mesh, tri[2]);
  return norm(cross(sub(b, a), sub(c, a)));
}

/** Chain 3D segments sharing endpoints into polylines (loops closed when they return to start). */
function chainSegments(segments: { a: Vec3; b: Vec3 }[]): Vec3[][] {
  const key = (p: Vec3): string => `${p.x.toFixed(4)},${p.y.toFixed(4)},${p.z.toFixed(4)}`;
  const byPoint = new Map<string, number[]>();
  segments.forEach((seg, i) => {
    for (const p of [seg.a, seg.b]) {
      const k = key(p);
      const list = byPoint.get(k) ?? [];
      list.push(i);
      byPoint.set(k, list);
    }
  });
  const used = new Array<boolean>(segments.length).fill(false);
  const polylines: Vec3[][] = [];
  for (let s = 0; s < segments.length; s++) {
    if (used[s]) continue;
    used[s] = true;
    const line: Vec3[] = [segments[s].a, segments[s].b];
    let grew = true;
    while (grew) {
      grew = false;
      const head = line[0];
      const tail = line[line.length - 1];
      if (key(head) === key(tail) && line.length > 3) break;
      for (let i = 0; i < segments.length; i++) {
        if (used[i]) continue;
        const seg = segments[i];
        if (key(seg.a) === key(tail)) {
          line.push(seg.b);
          used[i] = true;
          grew = true;
        } else if (key(seg.b) === key(tail)) {
          line.push(seg.a);
          used[i] = true;
          grew = true;
        } else if (key(seg.b) === key(head)) {
          line.unshift(seg.a);
          used[i] = true;
          grew = true;
        } else if (key(seg.a) === key(head)) {
          line.unshift(seg.b);
          used[i] = true;
          grew = true;
        }
      }
    }
    if (line.length >= 2) polylines.push(line);
  }
  return polylines;
}

function toCurves(
  polylines: Vec3[][],
  name: string,
): CurveData[] {
  return polylines
    .filter((line) => line.length >= 2)
    .map((line) => {
      const closed = line.length > 2 && dist(line[0], line[line.length - 1]) < 1e-4;
      return {
        name,
        points: line.map((p) => ({ ...p })),
        closed,
        kind: "Polyline" as const,
      };
    });
}

/* -------------------------------------------------------- section / contour */

/** Section segments of every mesh triangle cut by the plane (point, unitNormal). */
function sectionSegments(meshes: TriMeshData[], point: Vec3, n: Vec3): { a: Vec3; b: Vec3 }[] {
  const segments: { a: Vec3; b: Vec3 }[] = [];
  for (const mesh of meshes) {
    for (const tri of meshTriangles(mesh)) {
      const pts = tri.map((i) => vertex(mesh, i));
      const ds = pts.map((p) => dot(sub(p, point), n));
      const hit: Vec3[] = [];
      for (let e = 0; e < 3; e++) {
        const a = pts[e];
        const b = pts[(e + 1) % 3];
        const da = ds[e];
        const db = ds[(e + 1) % 3];
        if ((da <= 0 && db > 0) || (db <= 0 && da > 0)) {
          const t = da / (da - db);
          hit.push(lerpVec(a, b, Number.isFinite(t) ? t : 0.5));
        }
      }
      if (hit.length === 2) segments.push({ a: hit[0], b: hit[1] });
    }
  }
  return segments;
}

export function computeSectionCurves(meshes: TriMeshData[], origin: Vec3, normal: Vec3): CurveData[] {
  const n = norm(normal);
  return toCurves(chainSegments(sectionSegments(meshes, origin, n)), "Section");
}

export function computeContourCurves(meshes: TriMeshData[], spacing: number, normal?: Vec3): CurveData[] {
  const n = norm(normal ?? v3(0, 0, 1));
  const step = Number.isFinite(spacing) && spacing > 0 ? spacing : 1;
  let min = Infinity;
  let max = -Infinity;
  for (const mesh of meshes) {
    for (const p of mesh.positions) {
      const s = p[0] * n.x + p[1] * n.y + p[2] * n.z;
      if (s < min) min = s;
      if (s > max) max = s;
    }
  }
  if (!Number.isFinite(min) || !Number.isFinite(max) || max <= min) return [];
  const curves: CurveData[] = [];
  const maxLevels = 256;
  for (let s = min + step, level = 0; s < max && level < maxLevels; s += step, level++) {
    const origin = mul(n, s);
    curves.push(...toCurves(chainSegments(sectionSegments(meshes, origin, n)), `Contour ${level + 1}`));
  }
  return curves;
}

/* -------------------------------------------------------------- silhouette */

export function computeSilhouetteCurves(meshes: TriMeshData[], direction: Vec3): CurveData[] {
  const dir = norm(direction);
  const segments: { a: Vec3; b: Vec3 }[] = [];
  for (const mesh of meshes) {
    const tris = meshTriangles(mesh);
    const faceNx = tris.map((tri) => faceNormal(mesh, tri));
    const edgeFaces = new Map<string, { tris: number[]; a: number; b: number }>();
    tris.forEach((tri, ti) => {
      for (let e = 0; e < 3; e++) {
        const a = tri[e];
        const b = tri[(e + 1) % 3];
        const k = a < b ? `${a}_${b}` : `${b}_${a}`;
        const entry = edgeFaces.get(k) ?? { tris: [], a, b };
        entry.tris.push(ti);
        edgeFaces.set(k, entry);
      }
    });
    for (const entry of edgeFaces.values()) {
      let silhouette = entry.tris.length === 1; // boundary edge -> outline
      if (entry.tris.length >= 2) {
        // Silhouette edge: exactly one adjacent face fronts the viewer.
        // Grazing faces (dot ~ 0) count as non-fronting, so axis-aligned
        // views (e.g. top face vs. side faces) still yield the outline.
        const d0 = dot(faceNx[entry.tris[0]], dir);
        const d1 = dot(faceNx[entry.tris[1]], dir);
        silhouette = d0 > 1e-6 !== d1 > 1e-6;
      }
      if (silhouette) segments.push({ a: vertex(mesh, entry.a), b: vertex(mesh, entry.b) });
    }
  }
  return toCurves(chainSegments(segments), "Silhouette");
}

/* ------------------------------------------------------------------- hatch */

export function generateHatchSegments(
  points: [number, number][],
  spacing: number,
  angleDeg: number,
  cross?: boolean,
): [[number, number], [number, number]][] {
  if (points.length < 3 || !Number.isFinite(spacing) || spacing <= 0) return [];
  const rayForAngle = (angDeg: number): [[number, number], [number, number]][] => {
    const rad = (angDeg * Math.PI) / 180;
    const cos = Math.cos(-rad);
    const sin = Math.sin(-rad);
    const rot: [number, number][] = points.map(([x, y]) => [x * cos - y * sin, x * sin + y * cos]);
    let minY = Infinity;
    let maxY = -Infinity;
    for (const [, y] of rot) {
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
    const back: [number, number][] = points.map(([x, y]) => [x, y]);
    void back;
    const cosB = Math.cos(rad);
    const sinB = Math.sin(rad);
    const out: [[number, number], [number, number]][] = [];
    for (let y = minY + spacing * 0.5; y < maxY; y += spacing) {
      const xs: number[] = [];
      for (let e = 0; e < rot.length; e++) {
        const [x1, y1] = rot[e];
        const [x2, y2] = rot[(e + 1) % rot.length];
        if ((y1 <= y && y2 > y) || (y2 <= y && y1 > y)) {
          xs.push(x1 + ((y - y1) * (x2 - x1)) / (y2 - y1));
        }
      }
      xs.sort((a, b) => a - b);
      for (let i = 0; i + 1 < xs.length; i += 2) {
        const unrot = (rx: number, ry: number): [number, number] => [
          rx * cosB - ry * sinB,
          rx * sinB + ry * cosB,
        ];
        out.push([unrot(xs[i], y), unrot(xs[i + 1], y)]);
      }
    }
    return out;
  };
  const segs = rayForAngle(angleDeg);
  if (cross) segs.push(...rayForAngle(angleDeg + 90));
  return segs;
}

/* ------------------------------------------------------------------ Make2D */

interface ViewBasis {
  u: Vec3;
  v: Vec3;
  d: Vec3; // toward viewer; depth = dot(p, d)
}

function viewBasis(view: DetailViewKind): ViewBasis {
  switch (view) {
    case "front":
      return { u: v3(1, 0, 0), v: v3(0, 0, 1), d: v3(0, -1, 0) };
    case "right":
      return { u: v3(0, 1, 0), v: v3(0, 0, 1), d: v3(1, 0, 0) };
    case "perspective": {
      const d = norm(v3(1, -1, 1));
      const upHint = v3(0, 0, 1);
      const u = norm(cross(upHint, d));
      const v = norm(cross(d, u));
      return { u, v, d };
    }
    case "top":
    default:
      return { u: v3(1, 0, 0), v: v3(0, 1, 0), d: v3(0, 0, 1) };
  }
}

interface Polyline2 {
  pts: [number, number][];
  hidden: boolean;
}

function collectMake2DPolylines(
  meshes: TriMeshData[],
  curves: CurveData[],
  view: DetailViewKind,
  includeHidden: boolean,
): { polylines: Polyline2[]; visibleCount: number; hiddenCount: number } {
  const basis = viewBasis(view);
  const proj = (p: Vec3): [number, number] => [dot(p, basis.u), dot(p, basis.v)];
  const visibleSegs: { a: Vec3; b: Vec3 }[] = [];
  const hiddenSegs: { a: Vec3; b: Vec3 }[] = [];
  let visibleCount = 0;
  let hiddenCount = 0;

  for (const mesh of meshes) {
    const tris = meshTriangles(mesh);
    const faceNx = tris.map((tri) => faceNormal(mesh, tri));
    const edgeFaces = new Map<string, { tris: number[]; a: number; b: number }>();
    tris.forEach((tri, ti) => {
      for (let e = 0; e < 3; e++) {
        const a = tri[e];
        const b = tri[(e + 1) % 3];
        const k = a < b ? `${a}_${b}` : `${b}_${a}`;
        const entry = edgeFaces.get(k) ?? { tris: [], a, b };
        entry.tris.push(ti);
        edgeFaces.set(k, entry);
      }
    });
    // Declared mesh edges (wireframe) that are not triangle edges still draw.
    const declared = new Map<string, [number, number]>();
    if (Array.isArray(mesh.edges)) {
      for (const e of mesh.edges) {
        if (Array.isArray(e) && e.length >= 2) {
          const [a, b] = e;
          declared.set(a < b ? `${a}_${b}` : `${b}_${a}`, [a, b]);
        }
      }
    }
    const emit = (aIdx: number, bIdx: number, frontFacing: boolean): void => {
      const pa = vertex(mesh, aIdx);
      const pb = vertex(mesh, bIdx);
      if (len(sub(pb, pa)) < 1e-9) return;
      const [au, av] = proj(pa);
      const [bu, bv] = proj(pb);
      const seg = { a: v3(au, av, 0), b: v3(bu, bv, 0) };
      if (frontFacing) {
        visibleSegs.push(seg);
        visibleCount += 1;
      } else {
        hiddenCount += 1;
        if (includeHidden) hiddenSegs.push(seg);
      }
    };
    for (const [k, entry] of edgeFaces) {
      const facing = entry.tris.some((ti) => dot(faceNx[ti], basis.d) > 1e-6);
      emit(entry.a, entry.b, facing);
      declared.delete(k);
    }
    for (const [a, b] of declared.values()) emit(a, b, true);
  }

  const polylines: Polyline2[] = [];
  const pushChained = (segs: { a: Vec3; b: Vec3 }[], hidden: boolean): void => {
    for (const line of chainSegments(segs)) {
      polylines.push({ pts: line.map((p): [number, number] => [p.x, p.y]), hidden });
    }
  };
  pushChained(visibleSegs, false);
  if (includeHidden) pushChained(hiddenSegs, true);

  for (const curve of curves) {
    if (curve.points.length < 2) continue;
    const pts = curve.points.map((p): [number, number] => proj(p));
    polylines.push({ pts, hidden: false });
    visibleCount += pts.length - 1;
  }
  return { polylines, visibleCount, hiddenCount };
}

function boundsOf(polylines: Polyline2[]): { minX: number; minY: number; maxX: number; maxY: number } {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const line of polylines) {
    for (const [x, y] of line.pts) {
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (!Number.isFinite(minX)) return { minX: -1, minY: -1, maxX: 1, maxY: 1 };
  if (maxX - minX < 1e-6) { minX -= 0.5; maxX += 0.5; }
  if (maxY - minY < 1e-6) { minY -= 0.5; maxY += 0.5; }
  return { minX, minY, maxX, maxY };
}

function svgFromPolylines(polylines: Polyline2[]): string {
  const b = boundsOf(polylines);
  const w = b.maxX - b.minX;
  const pad = Math.max(w, b.maxY - b.minY) * 0.04 + 1e-6;
  // SVG y grows downward: flip model-y so plans read y-up.
  const minX = b.minX - pad;
  const minY = -(b.maxY + pad);
  const width = w + pad * 2;
  const height = b.maxY - b.minY + pad * 2;
  const paths = polylines
    .map((line) => {
      if (line.pts.length < 2) return "";
      const d = line.pts
        .map(([x, y], i) => `${i === 0 ? "M" : "L"}${x.toFixed(3)} ${(-y).toFixed(3)}`)
        .join(" ");
      const dash = line.hidden ? ` stroke-dasharray="${(width * 0.015).toFixed(3)} ${(
        width * 0.01
      ).toFixed(3)}"` : "";
      return `<path d="${d}" fill="none" stroke="#111" stroke-width="${(width * 0.004).toFixed(3)}"${dash}/>`;
    })
    .filter(Boolean)
    .join("\n");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${minX.toFixed(3)} ${minY.toFixed(3)} ${width.toFixed(3)} ${height.toFixed(3)}" width="100%" height="100%" preserveAspectRatio="xMidYMid meet">\n${paths}\n</svg>`;
}

function dxfLine(x1: number, y1: number, x2: number, y2: number): string {
  return [
    "0", "LINE", "8", "0",
    "10", x1.toFixed(4), "20", y1.toFixed(4), "30", "0",
    "11", x2.toFixed(4), "21", y2.toFixed(4), "31", "0",
  ].join("\n");
}

function dxfFromPolylines(polylines: Polyline2[], extraEntities: string[] = []): string {
  const entities: string[] = [...extraEntities];
  for (const line of polylines) {
    for (let i = 0; i + 1 < line.pts.length; i++) {
      entities.push(dxfLine(line.pts[i][0], line.pts[i][1], line.pts[i + 1][0], line.pts[i + 1][1]));
    }
  }
  return [
    "0", "SECTION", "2", "HEADER",
    "9", "$ACADVER", "1", "AC1009",
    "9", "$INSUNITS", "70", "4", // millimetres
    "0", "ENDSEC",
    "0", "SECTION", "2", "ENTITIES",
    ...entities,
    "0", "ENDSEC",
    "0", "EOF",
    "",
  ].join("\n");
}

export interface Make2DOutput {
  curves: CurveData[];
  svg: string;
  dxf: string;
  visibleCount: number;
  hiddenCount: number;
}

export function computeMake2D(
  meshes: TriMeshData[],
  curves: CurveData[],
  view: Make2DView,
  includeHidden: boolean,
): Make2DOutput {
  const views: DetailViewKind[] =
    view === "4view" ? ["top", "front", "right", "perspective"] : [view];
  let visibleCount = 0;
  let hiddenCount = 0;
  const allPolylines: Polyline2[] = [];
  const sceneCurves: CurveData[] = [];

  const perView = views.map((v) => collectMake2DPolylines(meshes, curves, v, includeHidden));
  // Offsets for the 4view sheet so quadrants do not overlap in DXF/scene space.
  const extents = perView.map((r) => {
    const b = boundsOf(r.polylines);
    return { w: b.maxX - b.minX, h: b.maxY - b.minY };
  });
  const cellW = Math.max(1, ...extents.map((e) => e.w));
  const cellH = Math.max(1, ...extents.map((e) => e.h));
  const offsets: [number, number][] =
    views.length === 4
      ? [
          [0, cellH],
          [0, 0],
          [cellW, 0],
          [cellW, cellH],
        ]
      : [[0, 0]];

  perView.forEach((result, vi) => {
    visibleCount += result.visibleCount;
    hiddenCount += result.hiddenCount;
    const [ox, oy] = offsets[vi];
    const shifted: Polyline2[] = result.polylines.map((line) => ({
      hidden: line.hidden,
      pts: line.pts.map(([x, y]): [number, number] => [x + ox, y + oy]),
    }));
    allPolylines.push(...shifted);
    for (const line of shifted) {
      sceneCurves.push({
        name: `Make2D ${views[vi]}`,
        points: line.pts.map(([x, y]) => v3(x, y, 0)),
        closed: false,
        kind: "Polyline",
      });
    }
  });

  return {
    curves: sceneCurves,
    svg: svgFromPolylines(allPolylines),
    dxf: dxfFromPolylines(allPolylines),
    visibleCount,
    hiddenCount,
  };
}

/* ------------------------------------------------------ paper-space export */

function detailCells(count: number, paperW: number, paperH: number) {
  const margin = 12;
  const titleH = 24;
  const usableW = paperW - margin * 2;
  const usableH = paperH - margin * 2 - titleH;
  const cols = Math.max(1, Math.ceil(Math.sqrt(Math.max(1, count))));
  const rows = Math.max(1, Math.ceil(count / cols));
  const gap = 6;
  const cellW = (usableW - gap * (cols - 1)) / cols;
  const cellH = (usableH - gap * (rows - 1)) / rows;
  return Array.from({ length: count }, (_, i) => {
    const col = i % cols;
    const row = Math.floor(i / cols);
    return {
      x: margin + col * (cellW + gap),
      y: margin + row * (cellH + gap),
      w: cellW,
      h: cellH,
    };
  });
}

/**
 * Fit a detail's model polylines into a cell (mm, SVG y-down coordinates).
 * Returns the transform mapping (u, vModelYup) -> svg (x, y).
 */
function fitTransform(
  polylines: Polyline2[],
  cell: { x: number; y: number; w: number; h: number },
): (u: number, v: number) => [number, number] {
  const b = boundsOf(polylines);
  const bw = b.maxX - b.minX;
  const bh = b.maxY - b.minY;
  const pad = 3;
  const iw = Math.max(1e-6, cell.w - pad * 2);
  const ih = Math.max(1e-6, cell.h - pad * 2);
  const scale = Math.min(iw / bw, ih / bh);
  const ox = cell.x + (cell.w - bw * scale) / 2;
  const oy = cell.y + (cell.h - bh * scale) / 2;
  return (u: number, v: number): [number, number] => [
    ox + (u - b.minX) * scale,
    oy + (b.maxY - v) * scale, // flip y
  ];
}

const xmlEscape = (s: string): string =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

export function buildSheetSvg(sheet: LayoutSheet, meshes: TriMeshData[], curves: CurveData[]): string {
  const paper = PAPER_SIZES_MM[sheet.paperSize] ?? PAPER_SIZES_MM.A4;
  const W = paper.width;
  const H = paper.height;
  const margin = 12;
  const titleW = 78;
  const titleH = 24;
  const cells = detailCells(sheet.details.length, W, H);
  const parts: string[] = [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}mm" height="${H}mm">`,
    `<rect x="0" y="0" width="${W}" height="${H}" fill="#ffffff"/>`,
    `<rect x="${margin}" y="${margin}" width="${W - margin * 2}" height="${H - margin * 2}" fill="none" stroke="#111" stroke-width="0.7"/>`,
  ];
  sheet.details.forEach((detail, i) => {
    const cell = cells[i];
    const { polylines } = collectMake2DPolylines(meshes, curves, detail.view, false);
    const fit = fitTransform(polylines, cell);
    const bw = boundsOf(polylines);
    const strokeW = Math.max(0.2, ((bw.maxX - bw.minX) * 0.004 * (cell.w / Math.max(1, bw.maxX - bw.minX))) * 0.1);
    parts.push(
      `<rect x="${cell.x}" y="${cell.y}" width="${cell.w}" height="${cell.h}" fill="none" stroke="#888" stroke-width="0.35"/>`,
    );
    for (const line of polylines) {
      if (line.pts.length < 2) continue;
      const d = line.pts
        .map(([u, v], idx) => {
          const [x, y] = fit(u, v);
          return `${idx === 0 ? "M" : "L"}${x.toFixed(3)} ${y.toFixed(3)}`;
        })
        .join(" ");
      parts.push(`<path d="${d}" fill="none" stroke="#111" stroke-width="${strokeW.toFixed(3)}"/>`);
    }
    parts.push(
      `<text x="${(cell.x + 2).toFixed(2)}" y="${(cell.y + 5).toFixed(2)}" font-family="sans-serif" font-size="4" fill="#111">${xmlEscape(detail.name)} (${xmlEscape(detail.view)}, 1:${detail.scale})</text>`,
    );
  });
  const tx = W - margin - titleW;
  const ty = H - margin - titleH;
  parts.push(
    `<rect x="${tx}" y="${ty}" width="${titleW}" height="${titleH}" fill="#ffffff" stroke="#111" stroke-width="0.6"/>`,
    `<line x1="${tx}" y1="${ty + titleH / 2}" x2="${tx + titleW}" y2="${ty + titleH / 2}" stroke="#111" stroke-width="0.35"/>`,
    `<line x1="${tx + titleW / 2}" y1="${ty}" x2="${tx + titleW / 2}" y2="${ty + titleH}" stroke="#111" stroke-width="0.35"/>`,
    `<text x="${tx + 2}" y="${ty + 5.5}" font-family="sans-serif" font-size="4.5" fill="#111">${xmlEscape(sheet.project)}</text>`,
    `<text x="${tx + 2}" y="${ty + 11}" font-family="sans-serif" font-size="3.5" fill="#444">Scale ${xmlEscape(sheet.scale)} · ${xmlEscape(sheet.date)}</text>`,
    `<text x="${tx + titleW / 2 + 2}" y="${ty + 5.5}" font-family="sans-serif" font-size="4" fill="#111">Drawing No. ${xmlEscape(sheet.drawingNo)}</text>`,
    `<text x="${tx + titleW / 2 + 2}" y="${ty + 11}" font-family="sans-serif" font-size="3.5" fill="#444">${xmlEscape(sheet.paperSize)}</text>`,
    `</svg>`,
  );
  return parts.join("\n");
}

export function buildSheetDxf(sheet: LayoutSheet, meshes: TriMeshData[], curves: CurveData[]): string {
  const paper = PAPER_SIZES_MM[sheet.paperSize] ?? PAPER_SIZES_MM.A4;
  const W = paper.width;
  const H = paper.height;
  const margin = 12;
  const titleW = 78;
  const titleH = 24;
  const cells = detailCells(sheet.details.length, W, H);
  const extras: string[] = [
    dxfLine(margin, H - margin, W - margin, H - margin),
    dxfLine(W - margin, H - margin, W - margin, margin),
    dxfLine(W - margin, margin, margin, margin),
    dxfLine(margin, margin, margin, H - margin),
  ];
  const tx = W - margin - titleW;
  const ty = margin; // DXF y-up: title block sits at the bottom
  extras.push(
    dxfLine(tx, ty, tx + titleW, ty),
    dxfLine(tx + titleW, ty, tx + titleW, ty + titleH),
    dxfLine(tx + titleW, ty + titleH, tx, ty + titleH),
    dxfLine(tx, ty + titleH, tx, ty),
    dxfLine(tx, ty + titleH / 2, tx + titleW, ty + titleH / 2),
  );
  const dxfText = (x: number, y: number, h: number, value: string): string =>
    ["0", "TEXT", "8", "0", "10", x.toFixed(4), "20", y.toFixed(4), "30", "0", "40", h.toFixed(4), "1", value].join("\n");
  extras.push(
    dxfText(tx + 2, ty + titleH - 6, 4.5, sheet.project),
    dxfText(tx + 2, ty + 3, 3.5, `Scale ${sheet.scale}  ${sheet.date}`),
    dxfText(tx + titleW / 2 + 2, ty + titleH - 6, 4, `Drawing No. ${sheet.drawingNo}`),
    dxfText(tx + titleW / 2 + 2, ty + 3, 3.5, sheet.paperSize),
  );
  // DXF detail geometry: transform model space into each cell (mm, y-up).
  const allLines: Polyline2[] = [];
  sheet.details.forEach((detail, i) => {
    const cell = cells[i];
    const { polylines } = collectMake2DPolylines(meshes, curves, detail.view, false);
    const b = boundsOf(polylines);
    const bw = b.maxX - b.minX;
    const bh = b.maxY - b.minY;
    const pad = 3;
    const scale = Math.min(Math.max(1e-6, cell.w - pad * 2) / bw, Math.max(1e-6, cell.h - pad * 2) / bh);
    const ox = cell.x + (cell.w - bw * scale) / 2;
    // cell.y is SVG-top-based; convert to DXF bottom-based origin.
    const oyDxf = H - (cell.y + cell.h) + (cell.h - bh * scale) / 2;
    for (const line of polylines) {
      allLines.push({
        hidden: line.hidden,
        pts: line.pts.map(([u, v]): [number, number] => [ox + (u - b.minX) * scale, oyDxf + (v - b.minY) * scale]),
      });
    }
    extras.push(
      dxfLine(cell.x, H - (cell.y + cell.h), cell.x + cell.w, H - (cell.y + cell.h)),
      dxfLine(cell.x + cell.w, H - (cell.y + cell.h), cell.x + cell.w, H - cell.y),
      dxfLine(cell.x + cell.w, H - cell.y, cell.x, H - cell.y),
      dxfLine(cell.x, H - cell.y, cell.x, H - (cell.y + cell.h)),
    );
  });
  return dxfFromPolylines(allLines, extras);
}

/* ------------------------------------------------------- 3D drafting group */

const DIM_COLOR = 0xf2f2f2;
const SELECTED_COLOR = 0xffc400;
const HATCH_COLOR = 0x7fb3d5;
const TEXT_COLOR = "#ffffff";

function makeTextSprite(text: string, height: number, selected: boolean): THREE.Sprite {
  const fontPx = 64;
  const pad = 18;
  const measure = document.createElement("canvas").getContext("2d");
  if (measure) measure.font = `600 ${fontPx}px sans-serif`;
  const textW = measure ? measure.measureText(text).width : text.length * fontPx * 0.6;
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(8, Math.ceil(textW + pad * 2));
  canvas.height = fontPx + pad * 2;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    ctx.font = `600 ${fontPx}px sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.shadowColor = "rgba(0,0,0,0.85)";
    ctx.shadowBlur = 8;
    ctx.fillStyle = selected ? "#ffc400" : TEXT_COLOR;
    ctx.fillText(text, canvas.width / 2, canvas.height / 2);
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false });
  const sprite = new THREE.Sprite(mat);
  const h = Math.max(0.05, height);
  sprite.scale.set(h * (canvas.width / canvas.height), h, 1);
  sprite.renderOrder = 999;
  return sprite;
}

class DraftingBuilder {
  readonly group = new THREE.Group();
  private linePositions: number[] = [];
  private hatchPositions: number[] = [];

  constructor() {
    this.group.name = "drafting";
  }

  segment(a: Vec3, b: Vec3, hatch = false): void {
    const arr = hatch ? this.hatchPositions : this.linePositions;
    arr.push(a.x, a.y, a.z, b.x, b.y, b.z);
  }

  polyline(points: Vec3[], closed = false, hatch = false): void {
    for (let i = 0; i + 1 < points.length; i++) this.segment(points[i], points[i + 1], hatch);
    if (closed && points.length > 2) this.segment(points[points.length - 1], points[0], hatch);
  }

  arrow(tip: Vec3, dir: Vec3, size: number, color: number): void {
    const d = norm(dir);
    const lenArrow = Math.max(0.05, size);
    const radius = lenArrow * 0.32;
    const geo = new THREE.ConeGeometry(radius, lenArrow, 10);
    const mat = new THREE.MeshBasicMaterial({ color, depthTest: false, transparent: true, opacity: 0.95 });
    const cone = new THREE.Mesh(geo, mat);
    cone.position.set(tip.x - d.x * (lenArrow / 2), tip.y - d.y * (lenArrow / 2), tip.z - d.z * (lenArrow / 2));
    cone.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), new THREE.Vector3(d.x, d.y, d.z));
    cone.renderOrder = 998;
    this.group.add(cone);
  }

  text(at: Vec3, value: string, height: number, selected: boolean): void {
    const sprite = makeTextSprite(value, height, selected);
    sprite.position.set(at.x, at.y, at.z);
    this.group.add(sprite);
  }

  finish(selected: boolean): void {
    const color = selected ? SELECTED_COLOR : DIM_COLOR;
    if (this.linePositions.length >= 6) {
      const geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.Float32BufferAttribute(this.linePositions, 3));
      const lines = new THREE.LineSegments(
        geo,
        new THREE.LineBasicMaterial({ color, depthTest: false, transparent: true, opacity: 0.95 }),
      );
      lines.renderOrder = 997;
      this.group.add(lines);
    }
    if (this.hatchPositions.length >= 6) {
      const geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.Float32BufferAttribute(this.hatchPositions, 3));
      const lines = new THREE.LineSegments(
        geo,
        new THREE.LineBasicMaterial({ color: HATCH_COLOR, depthTest: false, transparent: true, opacity: 0.9 }),
      );
      lines.renderOrder = 996;
      this.group.add(lines);
    }
  }
}

/** Perpendicular to `dir` in the XY plane (falls back to Y when dir is along Z). */
function perpXY(dir: Vec3): Vec3 {
  const c = cross(dir, v3(0, 0, 1));
  if (len(c) > 1e-6) return norm(c);
  const c2 = cross(dir, v3(0, 1, 0));
  return len(c2) > 1e-6 ? norm(c2) : v3(1, 0, 0);
}

function polygonArea2D(pts: [number, number][]): number {
  let sum = 0;
  for (let i = 0; i < pts.length; i++) {
    const [x1, y1] = pts[i];
    const [x2, y2] = pts[(i + 1) % pts.length];
    sum += x1 * y2 - x2 * y1;
  }
  return Math.abs(sum / 2);
}

function dominantPlane(boundary: Vec3[]): { dropAxis: "x" | "y" | "z"; axes: ["x" | "y" | "z", "x" | "y" | "z"] } {
  const min = v3(Infinity, Infinity, Infinity);
  const max = v3(-Infinity, -Infinity, -Infinity);
  for (const p of boundary) {
    min.x = Math.min(min.x, p.x); min.y = Math.min(min.y, p.y); min.z = Math.min(min.z, p.z);
    max.x = Math.max(max.x, p.x); max.y = Math.max(max.y, p.y); max.z = Math.max(max.z, p.z);
  }
  const ext = { x: max.x - min.x, y: max.y - min.y, z: max.z - min.z };
  if (ext.z <= ext.x && ext.z <= ext.y) return { dropAxis: "z", axes: ["x", "y"] };
  if (ext.y <= ext.x && ext.y <= ext.z) return { dropAxis: "y", axes: ["x", "z"] };
  return { dropAxis: "x", axes: ["y", "z"] };
}

export function buildDraftingGroup(annotations: DraftingAnnotation[]): THREE.Group {
  const root = new THREE.Group();
  root.name = "draftingGroup";

  for (const ann of annotations) {
    const b = new DraftingBuilder();
    const selected = ann.selected === true;
    const color = selected ? SELECTED_COLOR : DIM_COLOR;
    const textH = 1;

    switch (ann.kind) {
      case "dim_linear":
      case "dim_aligned":
      case "dim_rotated": {
        const dir = norm(sub(ann.p2, ann.p1));
        let measureDir = dir;
        if (ann.kind === "dim_rotated" && ann.angle) {
          const rad = ann.angle;
          const cos = Math.cos(rad);
          const sin = Math.sin(rad);
          measureDir = norm(v3(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos, dir.z));
        }
        const perp = perpXY(measureDir);
        const gap = Math.max(0.05, ann.gap ?? 1);
        const measured = Math.abs(dot(sub(ann.p2, ann.p1), measureDir));
        const q1 = add(ann.p1, mul(perp, gap));
        const q2 = add(q1, mul(measureDir, dot(sub(ann.p2, ann.p1), measureDir)));
        const ext = gap * 0.35 + measured * 0.02;
        b.segment(add(ann.p1, mul(perp, -ext * 0.25)), add(ann.p1, mul(perp, gap + ext)));
        b.segment(add(ann.p2, mul(perp, -ext * 0.25)), add(ann.p2, mul(perp, gap + ext)));
        b.segment(q1, q2);
        const arrowSize = Math.max(0.25, measured * 0.06);
        b.arrow(q1, mul(measureDir, -1), arrowSize, color);
        b.arrow(q2, measureDir, arrowSize, color);
        const label = ann.text ?? fmt(measured);
        const mid = lerpVec(q1, q2, 0.5);
        b.text(add(mid, mul(perp, textH * 0.9)), label, textH, selected);
        break;
      }
      case "dim_angle": {
        const u1 = norm(sub(ann.p1, ann.vertex));
        const u2 = norm(sub(ann.p2, ann.vertex));
        const r = Math.min(dist(ann.vertex, ann.p1), dist(ann.vertex, ann.p2));
        if (r > 1e-9) {
          b.segment(ann.vertex, ann.p1);
          b.segment(ann.vertex, ann.p2);
          const arc: Vec3[] = [];
          const steps = 24;
          for (let i = 0; i <= steps; i++) {
            const t = i / steps;
            const p = norm(lerpVec(u1, u2, t));
            arc.push(add(ann.vertex, mul(p, r)));
          }
          b.polyline(arc);
          const midDir = norm(lerpVec(u1, u2, 0.5));
          const angleDeg = (Math.acos(Math.max(-1, Math.min(1, dot(u1, u2)))) * 180) / Math.PI;
          b.text(add(ann.vertex, mul(midDir, r * 1.25)), `${angleDeg.toFixed(1)}°`, textH, selected);
          b.arrow(arc[arc.length - 1], norm(sub(arc[arc.length - 1], arc[arc.length - 2])), 0.4, color);
        }
        break;
      }
      case "dim_radius": {
        const dir = norm(sub(ann.point, ann.center));
        const r = dist(ann.center, ann.point);
        b.segment(ann.center, ann.point);
        b.arrow(ann.point, dir, Math.max(0.25, r * 0.12), color);
        const mid = lerpVec(ann.center, ann.point, 0.5);
        b.text(add(mid, mul(perpXY(dir), textH)), `R${fmt(r)}`, textH, selected);
        break;
      }
      case "dim_diameter": {
        const [p1, p2] = ann.points;
        if (p1 && p2) {
          const d = dist(p1, p2);
          const dir = norm(sub(p2, p1));
          b.segment(p1, p2);
          b.arrow(p1, mul(dir, -1), Math.max(0.25, d * 0.08), color);
          b.arrow(p2, dir, Math.max(0.25, d * 0.08), color);
          const mid = lerpVec(p1, p2, 0.5);
          b.text(add(mid, mul(perpXY(dir), textH)), `Ø${fmt(d)}`, textH, selected);
        }
        break;
      }
      case "dim_ordinate": {
        const axisVec: Vec3 = ann.axis === "y" ? v3(0, 1, 0) : ann.axis === "z" ? v3(0, 0, 1) : v3(1, 0, 0);
        const origin = v3(0, 0, 0);
        const end = mul(axisVec, ann.coordinate);
        b.segment(origin, end);
        b.segment(add(end, mul(perpXY(axisVec), -textH * 0.6)), add(end, mul(perpXY(axisVec), textH * 0.6)));
        b.text(add(end, mul(perpXY(axisVec), textH)), fmt(ann.coordinate), textH, selected);
        break;
      }
      case "dim_area": {
        if (ann.boundary.length >= 3) {
          b.polyline(ann.boundary, true);
          const { axes } = dominantPlane(ann.boundary);
          const pts2: [number, number][] = ann.boundary.map((p) => [p[axes[0]], p[axes[1]]]);
          const area = polygonArea2D(pts2);
          const centroid = ann.boundary.reduce((s, p) => add(s, p), v3(0, 0, 0));
          const c = mul(centroid, 1 / ann.boundary.length);
          b.text(c, `A=${fmt(area)}`, textH, selected);
        }
        break;
      }
      case "dim_volume": {
        if (ann.boundary.length >= 8) {
          const [p0, p1, p2, p3, p4, p5, p6, p7] = ann.boundary;
          b.polyline([p0, p1, p2, p3], true);
          b.polyline([p4, p5, p6, p7], true);
          for (let i = 0; i < 4; i++) b.segment(ann.boundary[i], ann.boundary[i + 4]);
          const min = v3(Infinity, Infinity, Infinity);
          const max = v3(-Infinity, -Infinity, -Infinity);
          for (const p of ann.boundary) {
            min.x = Math.min(min.x, p.x); min.y = Math.min(min.y, p.y); min.z = Math.min(min.z, p.z);
            max.x = Math.max(max.x, p.x); max.y = Math.max(max.y, p.y); max.z = Math.max(max.z, p.z);
          }
          const vol = Math.abs((max.x - min.x) * (max.y - min.y) * (max.z - min.z));
          b.text(mul(add(min, max), 0.5), `V=${fmt(vol)}`, textH, selected);
        } else if (ann.boundary.length >= 3) {
          b.polyline(ann.boundary, true);
        }
        break;
      }
      case "dim_curve_length": {
        const pts = ann.curve.points;
        if (pts.length >= 2) {
          b.polyline(pts, ann.curve.closed);
          let total = 0;
          for (let i = 0; i + 1 < pts.length; i++) total += dist(pts[i], pts[i + 1]);
          if (ann.curve.closed) total += dist(pts[pts.length - 1], pts[0]);
          const midPt = pts[Math.floor(pts.length / 2)];
          b.text(add(midPt, v3(0, textH, 0)), `L=${fmt(total)}`, textH, selected);
        }
        break;
      }
      case "leader": {
        if (ann.points.length >= 2) {
          b.polyline(ann.points);
          const end = ann.points[ann.points.length - 1];
          const first = ann.points[0];
          b.arrow(first, norm(sub(end, first)), 0.4, color);
          b.text(add(end, v3(0, textH * 0.5, 0)), ann.text, textH, selected);
        }
        break;
      }
      case "text": {
        b.text(ann.insertion, ann.value, Math.max(0.05, ann.height || 1), selected);
        break;
      }
      case "dot": {
        const r = Math.max(0.01, ann.radius || 0.25);
        const geo = new THREE.SphereGeometry(r, 16, 12);
        const sphere = new THREE.Mesh(
          geo,
          new THREE.MeshBasicMaterial({ color, depthTest: false, transparent: true, opacity: 0.95 }),
        );
        sphere.position.set(ann.position.x, ann.position.y, ann.position.z);
        sphere.renderOrder = 998;
        b.group.add(sphere);
        break;
      }
      case "hatch": {
        if (ann.boundary.length >= 3) {
          b.polyline(ann.boundary, true);
          const { dropAxis, axes } = dominantPlane(ann.boundary);
          const centroid = ann.boundary.reduce((s, p) => add(s, p), v3(0, 0, 0));
          const c = mul(centroid, 1 / ann.boundary.length);
          const pts2: [number, number][] = ann.boundary.map((p) => [p[axes[0]], p[axes[1]]]);
          const segs = generateHatchSegments(pts2, Math.max(0.01, ann.spacing || 1), ann.angleDeg ?? 45, ann.cross);
          const lift = ([u, v]: [number, number]): Vec3 => {
            const p = { ...c };
            p[axes[0]] = u;
            p[axes[1]] = v;
            void dropAxis;
            return p;
          };
          for (const [a2, b2] of segs) b.segment(lift(a2), lift(b2), true);
        }
        break;
      }
      case "centermark": {
        const { center, radius, lineLength } = ann;
        const ring: Vec3[] = [];
        const steps = 48;
        for (let i = 0; i < steps; i++) {
          const t = (i / steps) * Math.PI * 2;
          ring.push(v3(center.x + Math.cos(t) * radius, center.y + Math.sin(t) * radius, center.z));
        }
        b.polyline(ring, true);
        const ext = radius + Math.max(0.05, lineLength || 1);
        b.segment(v3(center.x - ext, center.y, center.z), v3(center.x + ext, center.y, center.z));
        b.segment(v3(center.x, center.y - ext, center.z), v3(center.x, center.y + ext, center.z));
        break;
      }
      case "revcloud": {
        if (ann.points.length >= 3) {
          const xs = ann.points.map((p) => p.x);
          const ys = ann.points.map((p) => p.y);
          const minX = Math.min(...xs);
          const maxX = Math.max(...xs);
          const minY = Math.min(...ys);
          const maxY = Math.max(...ys);
          const z = ann.points[0].z;
          const corners: Vec3[] = [v3(minX, minY, z), v3(maxX, minY, z), v3(maxX, maxY, z), v3(minX, maxY, z)];
          const arcSize = Math.max(0.2, Math.max(maxX - minX, maxY - minY) / 10);
          const cloud: Vec3[] = [];
          for (let e = 0; e < 4; e++) {
            const a = corners[e];
            const cpt = corners[(e + 1) % 4];
            const edgeLen = dist(a, cpt);
            const n = Math.max(2, Math.round(edgeLen / arcSize));
            const dir = norm(sub(cpt, a));
            // Traversal is CCW; outward normal is to the right of travel.
            const outN = v3(dir.y, -dir.x, 0);
            const bulge = (ann.convex === false ? -1 : 1) * (edgeLen / n) * 0.32;
            for (let k = 0; k < n; k++) {
              const scallopSteps = 6;
              for (let sIdx = 0; sIdx < scallopSteps; sIdx++) {
                const t = (k + sIdx / scallopSteps) / n;
                const along = lerpVec(a, cpt, t);
                const hump = Math.sin((sIdx / scallopSteps) * Math.PI) * bulge;
                cloud.push(add(along, mul(outN, hump)));
              }
            }
          }
          b.polyline(cloud, true);
        }
        break;
      }
    }

    b.finish(selected);
    root.add(b.group);
  }
  return root;
}
