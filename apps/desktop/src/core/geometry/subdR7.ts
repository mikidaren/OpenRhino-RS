/*
 * Rhino 7/9 SubD suite + QuadRemesh (R7-1B), pure client-side TypeScript.
 *
 * A SubDCage is the editable Catmull-Clark control cage defined in `./subd`
 * (vertices / polygon faces / smooth preview level). This module adds the
 * cage constructors and edits Rhino exposes for SubD modelling: cone, loft,
 * sweep1, multi-pipe, knife cut, stitch, slide, offset, match, soft
 * transform, quad remesh, NURBS/SubD conversion and the Box/Smooth display
 * toggle. Every edit returns a fresh cage (inputs are never mutated) so the
 * App undo snapshot keeps working unchanged. `subd.ts` re-exports this file.
 */
import type { CurveData, TriMeshData, Vec3 } from "../../types/blueprint";
import type { SubDCage } from "./subd";
import {
  addPt,
  centroidPt,
  clampInt,
  copyPt,
  crossPt,
  dotPt,
  finiteOr,
  lengthPt,
  normalizePt,
  positiveOr,
  scalePt,
  subPt,
} from "./math";
import type { Pt } from "./math";
import { loftPlanCrossing } from "./loftPlanCrossing";

type Tup = [number, number, number];

/** Anything that can be read as a list of 3D points (ring, path or profile). */
export type SubDPointInput =
  | Pt[]
  | Vec3[]
  | CurveData
  | TriMeshData
  | SubDCage
  | { points: Vec3[] }
  | { positions: Tup[] }
  | { vertices: Tup[] };

const SUBD_COLOR: Tup = [80, 180, 170];

function makeCage(
  vertices: Pt[],
  faces: number[][],
  name: string,
  color: Tup = SUBD_COLOR,
  layer = "Default",
  source?: SubDCage,
): SubDCage {
  const cage: SubDCage = {
    vertices: vertices.map(copyPt),
    faces: faces.map((f) => [...f]),
    smooth: source?.smooth ?? true,
    level: source?.level ?? 2,
    name,
    color: [...color] as Tup,
    layer: source?.layer ?? layer,
  };
  if (source?.creases && source.creases.length > 0) {
    cage.creases = source.creases.map((e) => [e[0], e[1]] as [number, number]);
  }
  return cage;
}

export function cloneCageR7(cage: SubDCage): SubDCage {
  const out = makeCage(cage.vertices, cage.faces, cage.name, cage.color, cage.layer, cage);
  if (cage.softCreases?.length) out.softCreases = cage.softCreases.map(e => [...e]);
  out.smooth = cage.smooth;
  out.level = cage.level;
  return out;
}

/* ------------------------------------------------------------------ */
/* Small vector / input helpers                                        */
/* ------------------------------------------------------------------ */

function toPtLoose(value: unknown, fallback: Pt): Pt {
  if (Array.isArray(value) && value.length >= 3) {
    const p: Pt = [
      finiteOr(Number(value[0]), fallback[0]),
      finiteOr(Number(value[1]), fallback[1]),
      finiteOr(Number(value[2]), fallback[2]),
    ];
    return p.every(Number.isFinite) ? p : copyPt(fallback);
  }
  if (value && typeof value === "object") {
    const v = value as { x?: unknown; y?: unknown; z?: unknown };
    if ("x" in v || "y" in v || "z" in v) {
      const p: Pt = [
        finiteOr(Number(v.x), fallback[0]),
        finiteOr(Number(v.y), fallback[1]),
        finiteOr(Number(v.z), fallback[2]),
      ];
      return p.every(Number.isFinite) ? p : copyPt(fallback);
    }
  }
  return copyPt(fallback);
}

function isPtArray(value: unknown): boolean {
  if (!Array.isArray(value) || value.length === 0) return false;
  const first: unknown = value[0];
  if (Array.isArray(first)) return first.length >= 3 && typeof first[0] === "number";
  return !!first && typeof first === "object" && "x" in (first as Record<string, unknown>);
}

export function pointsFrom(input: unknown): Pt[] {
  if (!input || typeof input !== "object") return [];
  if (Array.isArray(input)) {
    return (input as unknown[]).map((p) => toPtLoose(p, [0, 0, 0]));
  }
  const rec = input as Record<string, unknown>;
  if (Array.isArray(rec["points"])) {
    return (rec["points"] as unknown[]).map((p) => toPtLoose(p, [0, 0, 0]));
  }
  if (Array.isArray(rec["vertices"])) {
    return (rec["vertices"] as unknown[]).map((p) => toPtLoose(p, [0, 0, 0]));
  }
  if (Array.isArray(rec["positions"])) {
    return (rec["positions"] as unknown[]).map((p) => toPtLoose(p, [0, 0, 0]));
  }
  return [];
}

function cleanRing(points: Pt[], closed: boolean): Pt[] {
  const out: Pt[] = [];
  for (const p of points) {
    if (!p.every(Number.isFinite)) continue;
    const last = out[out.length - 1];
    if (last && lengthPt(subPt(p, last)) < 1e-9) continue;
    out.push(copyPt(p));
  }
  if (closed && out.length > 1) {
    const first = out[0] as Pt;
    const last = out[out.length - 1] as Pt;
    if (lengthPt(subPt(last, first)) < 1e-9) out.pop();
  }
  return out;
}

/** Resample a polyline (closed loop or open path) to `count` arc-length samples. */
export function resampleRing(points: Pt[], count: number, closed = true): Pt[] {
  const pts = cleanRing(points, closed);
  if (pts.length === 0) return [];
  const n = Math.max(1, Math.round(finiteOr(count, pts.length)));
  if (pts.length === 1 || n === pts.length) {
    return pts.length >= n ? pts.slice(0, n) : [...pts, ...Array<Pt>(n - pts.length).fill(copyPt(pts[0] as Pt))];
  }
  const segs: Array<{ a: Pt; b: Pt; len: number }> = [];
  const segCount = closed ? pts.length : pts.length - 1;
  let total = 0;
  for (let i = 0; i < segCount; i += 1) {
    const a = pts[i] as Pt;
    const b = pts[(i + 1) % pts.length] as Pt;
    const len = lengthPt(subPt(b, a));
    segs.push({ a, b, len });
    total += len;
  }
  if (total < 1e-12) return Array.from({ length: n }, () => copyPt(pts[0] as Pt));
  const samples = closed ? n : n;
  const out: Pt[] = [];
  let segIndex = 0;
  let segStart = 0;
  for (let i = 0; i < samples; i += 1) {
    const target = closed ? (total * i) / samples : samples === 1 ? 0 : (total * i) / (samples - 1);
    while (segIndex + 1 < segs.length && segStart + (segs[segIndex]?.len ?? 0) < target) {
      segStart += segs[segIndex]?.len ?? 0;
      segIndex += 1;
    }
    const seg = segs[Math.min(segIndex, segs.length - 1)] as { a: Pt; b: Pt; len: number };
    const t = seg.len < 1e-12 ? 0 : Math.min(1, Math.max(0, (target - segStart) / seg.len));
    out.push(addPt(seg.a, scalePt(subPt(seg.b, seg.a), t)));
  }
  return out;
}

function squareRing(center: Pt, half: number, z: number, points = 8, rot = 0): Pt[] {
  const out: Pt[] = [];
  const corners: Pt[] = [
    [-half, -half, 0],
    [half, -half, 0],
    [half, half, 0],
    [-half, half, 0],
  ];
  for (let c = 0; c < 4; c += 1) {
    const a = corners[c] as Pt;
    const b = corners[(c + 1) % 4] as Pt;
    const steps = Math.max(1, Math.round(points / 4));
    for (let s = 0; s < steps; s += 1) {
      const t = s / steps;
      const x = center[0] + a[0] + (b[0] - a[0]) * t;
      const y = center[1] + a[1] + (b[1] - a[1]) * t;
      const dx = x - center[0];
      const dy = y - center[1];
      out.push([
        center[0] + dx * Math.cos(rot) - dy * Math.sin(rot),
        center[1] + dx * Math.sin(rot) + dy * Math.cos(rot),
        z,
      ]);
    }
  }
  return out;
}

function circleRing(center: Pt, radius: number, count: number): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i < count; i += 1) {
    const a = (i / count) * Math.PI * 2;
    out.push([center[0] + radius * Math.cos(a), center[1] + radius * Math.sin(a), center[2]]);
  }
  return out;
}

/** Build a cage by skinning equal-count rings, capped with n-gon end faces. */
function cageFromRings(
  rings: Pt[][],
  opts: {
    closedRing?: boolean;
    capped?: boolean;
    name: string;
    color?: Tup;
    source?: SubDCage;
  },
): SubDCage {
  const closedRing = opts.closedRing ?? true;
  const capped = opts.capped ?? closedRing;
  const vertices: Pt[] = [];
  const faces: number[][] = [];
  const count = rings[0]?.length ?? 0;
  rings.forEach((ring) => {
    const base = vertices.length;
    ring.forEach((p) => vertices.push(copyPt(p)));
    void base;
  });
  const at = (r: number, c: number): number => r * count + (((c % count) + count) % count);
  for (let r = 0; r + 1 < rings.length; r += 1) {
    const cols = closedRing ? count : count - 1;
    for (let c = 0; c < cols; c += 1) {
      const next = closedRing ? c + 1 : c + 1;
      faces.push([at(r, c), at(r, next), at(r + 1, next), at(r + 1, c)]);
    }
  }
  if (capped && closedRing && count >= 3 && rings.length > 0) {
    faces.push(Array.from({ length: count }, (_, c) => at(0, count - 1 - c)));
    const last = rings.length - 1;
    faces.push(Array.from({ length: count }, (_, c) => at(last, c)));
  }
  return makeCage(vertices, faces, opts.name, opts.color, opts.source?.layer ?? "Default", opts.source);
}

function vert(cage: SubDCage, index: number): Pt {
  return cage.vertices[index] ?? [0, 0, 0];
}

function faceNormal(cage: SubDCage, face: number[]): Pt {
  const n: Pt = [0, 0, 0];
  for (let i = 0; i < face.length; i += 1) {
    const a = vert(cage, face[i] as number);
    const b = vert(cage, face[(i + 1) % face.length] as number);
    n[0] += (a[1] - b[1]) * (a[2] + b[2]);
    n[1] += (a[2] - b[2]) * (a[0] + b[0]);
    n[2] += (a[0] - b[0]) * (a[1] + b[1]);
  }
  return normalizePt(n, [0, 0, 1]);
}

function vertexNormals(cage: SubDCage): Pt[] {
  const acc: Pt[] = cage.vertices.map(() => [0, 0, 0]);
  for (const face of cage.faces) {
    if (face.length < 3) continue;
    const n = faceNormal(cage, face);
    // Weight by a crude fan area so big faces dominate the smooth normal.
    let area = 0;
    for (let i = 1; i + 1 < face.length; i += 1) {
      const u = subPt(vert(cage, face[i] as number), vert(cage, face[0] as number));
      const v = subPt(vert(cage, face[i + 1] as number), vert(cage, face[0] as number));
      area += lengthPt(crossPt(u, v)) * 0.5;
    }
    for (const vi of face) {
      const slot = acc[vi];
      if (slot) {
        slot[0] += n[0] * area;
        slot[1] += n[1] * area;
        slot[2] += n[2] * area;
      }
    }
  }
  const centre = centroidPt(cage.vertices);
  return acc.map((n, i) =>
    lengthPt(n) < 1e-12
      ? normalizePt(subPt(vert(cage, i), centre), [0, 0, 1])
      : normalizePt(n, [0, 0, 1]),
  );
}

function edgeKey(a: number, b: number): string {
  return a < b ? `${a}_${b}` : `${b}_${a}`;
}

function cleanFace(face: number[]): number[] {
  const out: number[] = [];
  for (const v of face) {
    if (out.length === 0 || out[out.length - 1] !== v) out.push(v);
  }
  while (out.length > 1 && out[0] === out[out.length - 1]) out.pop();
  return out;
}

/* ===================================================================== */
/* SubDCone (Rhino 7 SubD primitive)                                     */
/* ===================================================================== */

export interface SubDConeOptions {
  radius?: number;
  height?: number;
  sides?: number;
  segments?: number;
  topRadius?: number;
  center?: Pt | Vec3;
  origin?: Pt | Vec3;
}

export function createSubDConeCage(
  radiusOrOptions: number | SubDConeOptions = 5,
  height = 10,
  sides = 12,
  origin: Pt = [0, 0, 0],
  topRadius = 0,
): SubDCage {
  let radius = 5;
  let h = 10;
  let seg = 12;
  let top = 0;
  let centre: Pt = [0, 0, 0];
  if (radiusOrOptions && typeof radiusOrOptions === "object" && !Array.isArray(radiusOrOptions)) {
    const o = radiusOrOptions;
    radius = positiveOr(finiteOr(o.radius ?? 5, 5), 5);
    h = positiveOr(finiteOr(o.height ?? 10, 10), 10);
    seg = clampInt(Math.round(finiteOr(o.sides ?? o.segments ?? 12, 12)), 3, 48);
    top = Math.max(0, finiteOr(o.topRadius ?? 0, 0));
    centre = toPtLoose(o.center ?? o.origin ?? origin, [0, 0, 0]);
  } else {
    radius = positiveOr(finiteOr(Number(radiusOrOptions), 5), 5);
    h = positiveOr(finiteOr(height, 10), 10);
    seg = clampInt(Math.round(finiteOr(sides, 12)), 3, 48);
    top = Math.max(0, finiteOr(topRadius, 0));
    centre = toPtLoose(origin, [0, 0, 0]);
  }
  const z0 = centre[2] - h / 2;
  const ringAt = (r: number, z: number): Pt[] =>
    Array.from({ length: seg }, (_, i) => {
      const a = (i / seg) * Math.PI * 2;
      return [centre[0] + r * Math.cos(a), centre[1] + r * Math.sin(a), z] as Pt;
    });
  const vertices: Pt[] = [];
  const faces: number[][] = [];
  const fractions = top > 0 ? [1, 0.66, 0.33] : [1, 0.66, 0.33];
  const radii = fractions.map((f) => radius * f);
  if (top > 0) radii[radii.length - 1] = top;
  radii.forEach((r, ri) => {
    const z = z0 + (h * ri) / fractions.length;
    vertices.push(...ringAt(Math.max(0.0001, r), z));
  });
  const ringStart = (r: number): number => r * seg;
  for (let r = 0; r + 1 < radii.length; r += 1) {
    for (let i = 0; i < seg; i += 1) {
      const next = (i + 1) % seg;
      faces.push([ringStart(r) + i, ringStart(r) + next, ringStart(r + 1) + next, ringStart(r + 1) + i]);
    }
  }
  const lastRing = radii.length - 1;
  if (top > 0) {
    const zTop = z0 + h * (lastRing / fractions.length) + h / fractions.length;
    vertices.push(...ringAt(top, zTop));
    const topStart = lastRing * seg + seg;
    for (let i = 0; i < seg; i += 1) {
      const next = (i + 1) % seg;
      faces.push([ringStart(lastRing) + i, ringStart(lastRing) + next, topStart + next, topStart + i]);
    }
    faces.push(Array.from({ length: seg }, (_, i) => topStart + i));
  } else {
    const apex = vertices.length;
    vertices.push([centre[0], centre[1], centre[2] + h / 2]);
    for (let i = 0; i < seg; i += 1) {
      const next = (i + 1) % seg;
      faces.push([ringStart(lastRing) + i, ringStart(lastRing) + next, apex]);
    }
  }
  faces.unshift(Array.from({ length: seg }, (_, i) => seg - 1 - i));
  return makeCage(vertices, faces, "SubDCone", [72, 148, 196]);
}

export function SubDCone(
  ...args: Parameters<typeof createSubDConeCage>
): SubDCage {
  return createSubDConeCage(...args);
}

export const createSubDCone = createSubDConeCage;

/* ===================================================================== */
/* SubDLoft / SubDSweep1 / MultiPipe                                     */
/* ===================================================================== */

export interface SubDLoftOptions {
  closed?: boolean;
  capped?: boolean;
  name?: string;
  segments?: number;
  color?: Tup;
}

export function createSubDLoftCage(
  profiles: SubDPointInput[] = [],
  options: SubDLoftOptions = {},
): SubDCage {
  let list: SubDPointInput[] = Array.isArray(profiles) ? profiles : [profiles];
  // A single raw ring passed straight in reads as the first (only) profile.
  if (isPtArray(list)) list = [list as unknown as Pt[]];
  const closed = options.closed ?? true;
  let rings = list
    .map((p) => pointsFrom(p))
    .map((pts) => cleanRing(pts, closed))
    .filter((pts) => pts.length >= (closed ? 3 : 2));
  if (rings.length < 2) {
    rings = [
      squareRing([0, 0, -5], 5, -5, 8),
      squareRing([0, 0, 5], 3, 5, 8, Math.PI / 8),
    ];
  }
  return loftFromProfiles(rings,closed,options);
}

function loftFromProfiles(rings: Pt[][], closed:boolean, options: SubDLoftOptions) {
  const count = clampInt(
    Math.round(finiteOr(options.segments ?? Math.max(...rings.map((r) => r.length)), 8)),
    closed ? 3 : 2,
    48,
  );
  const resampled = rings.map((r) => resampleRing(r, count, closed));
  return cageFromRings(resampled, {
    closedRing: closed,
    capped: options.capped ?? closed,
    name: options.name ?? "SubDLoft",
    color: options.color,
  });
}

/** Explicit command only. Inspect actual resampled side quads once; keep
 * the non-null procedural/Blueprint API and its optional end caps intact. */
export function createCheckedSubDLoftCage(profiles: SubDPointInput[], options: SubDLoftOptions): SubDCage | null {
  if (profiles.length<2) return null;
  const closed=options.closed ?? true;
  const rings=profiles.map(profile=>cleanRing(pointsFrom(profile),closed));
  if (rings.some(ring=>ring.length<(closed ? 3 : 2))) return null;
  const cage=loftFromProfiles(rings,closed,options);
  const sides=cage.faces.length - (options.closed!==false && options.capped!==false ? 2 : 0);
  const v=cage.vertices;
  for (let i=0;i<sides;i++) {
    const [a,b,c,d]=cage.faces[i];
    if (loftPlanCrossing(v[a],v[b],v[c],v[d])) return null;
  }
  return cage;
}

export function SubDLoft(...args: unknown[]): SubDCage {
  // Accept SubDLoft([ringA, ringB], opts), SubDLoft(ringA, ringB), SubDLoft()
  if (args.length === 0) return createSubDLoftCage();
  const first = args[0];
  if (Array.isArray(first) && first.length > 0 && (isPtArray(first[0]) || !isPtArray(first))) {
    const profiles = first as SubDPointInput[];
    // SubDLoft([pt,pt,...]) is one ring; SubDLoft([ring,ring]) is profiles.
    if (isPtArray(first) && args.length === 1) return createSubDLoftCage([first as Pt[]]);
    const opts = (args[1] && typeof args[1] === "object" && !Array.isArray(args[1])
      ? args[1]
      : {}) as SubDLoftOptions;
    return createSubDLoftCage(profiles, opts);
  }
  const profiles = args.filter((a) => a && typeof a === "object") as SubDPointInput[];
  return createSubDLoftCage(profiles);
}

export const createSubDLoft = createSubDLoftCage;

type LongitudinalLoftRail = "start" | "end";
export interface ExactOpenSubDLoftOptions {
  name?: string;
  color?: Tup;
  creaseRails?: readonly LongitudinalLoftRail[];
}
/** Skin corresponding authored profile knots without caps or invented profiles. */
export function createExactOpenSubDLoftCage(
  profiles: readonly (readonly Pt[])[],
  options: ExactOpenSubDLoftOptions = {},
): { cage: SubDCage; rails: Record<LongitudinalLoftRail, number[]> } | null {
  const columns = profiles[0]?.length ?? 0;
  if (profiles.length < 2 || columns < 2 || profiles.length * columns > 16_384) return null;
  const distinct = (a: Pt, b: Pt) => lengthPt(subPt(a, b)) > 1e-9;
  for (let row = 0; row < profiles.length; row++) {
    const profile = profiles[row]!;
    if (profile.length !== columns || profile.some((point) => point.length !== 3 || !point.every(Number.isFinite))) return null;
    for (let col = 0; col < columns; col++) {
      const point = profile[col]!;
      if (col > 0 && !distinct(point, profile[col - 1]!)) return null;
      if (row > 0 && !distinct(point, profiles[row - 1]![col]!)) return null;
      if (row > 0 && col > 0 && loftPlanCrossing(
        profiles[row-1]![col-1]!, profiles[row-1]![col]!, point, profile[col-1]!,
      )) return null;
    }
    if (columns > 2 && !distinct(profile[0]!, profile[columns - 1]!)) return null;
  }
  let area = 0;
  // An all-collinear strip creates no surface at all.
  for (let row = 1; row < profiles.length && !area; row++) {
    for (let col = 1; col < columns && !area; col++) {
      const a = profiles[row - 1]![col - 1]!, b = profiles[row - 1]![col]!;
      const c = profiles[row]![col]!, d = profiles[row]![col - 1]!;
      area = Math.max(lengthPt(crossPt(subPt(b, a), subPt(c, a))), lengthPt(crossPt(subPt(c, a), subPt(d, a))));
      if (area < 1e-12) area = 0;
    }
  }
  if (!area) return null;
  const cage = cageFromRings(profiles.map((row) => row.map(copyPt)), {
    closedRing: false, capped: false, name: options.name ?? "SubD Loft", color: options.color,
  });
  const rails = {
    start: profiles.map((_, row) => row * columns),
    end: profiles.map((_, row) => row * columns + columns - 1),
  };
  const creases: [number, number][] = [];
  for (const name of new Set(options.creaseRails ?? [])) {
    const rail = rails[name];
    for (let i = 1; i < rail.length; i++) creases.push([rail[i - 1]!, rail[i]!]);
  }
  if (creases.length > 0) cage.creases = creases;
  return { cage, rails };
}


export interface SubDSweep1Options {
  closedProfile?: boolean;
  capped?: boolean;
  name?: string;
  profileSegments?: number;
  pathSegments?: number;
  radius?: number;
}

function frameAt(tangent: Pt, prevE1: Pt | null): { e1: Pt; e2: Pt } {
  const t = normalizePt(tangent, [1, 0, 0]);
  let e1: Pt;
  if (prevE1) {
    e1 = normalizePt(subPt(prevE1, scalePt(t, dotPt(prevE1, t))), [0, 1, 0]);
    if (lengthPt(e1) < 1e-9) e1 = [0, 1, 0];
  } else {
    const helper: Pt = Math.abs(t[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0];
    e1 = normalizePt(crossPt(helper, t), [0, 1, 0]);
  }
  const e2 = normalizePt(crossPt(t, e1), [0, 0, 1]);
  return { e1, e2 };
}

export function createSubDSweep1Cage(
  profile: SubDPointInput | number = [],
  path: SubDPointInput | number = [],
  options: SubDSweep1Options = {},
): SubDCage {
  let profilePts: Pt[] = [];
  if (typeof profile === "number") {
    profilePts = circleRing([0, 0, 0], positiveOr(profile, 2), 8);
  } else {
    profilePts = cleanRing(pointsFrom(profile), options.closedProfile ?? true);
  }
  let pathPts: Pt[] = [];
  if (typeof path === "number") {
    // SubDSweep1(path, radius)-style call: first arg was the rail, not a profile.
    if (profilePts.length >= 2) pathPts = cleanRing(profilePts, false);
    profilePts = circleRing([0, 0, 0], positiveOr(path, options.radius ?? 2), 8);
  } else {
    pathPts = cleanRing(pointsFrom(path), false);
  }
  if (pathPts.length < 2) {
    pathPts = [
      [-12, 0, 0],
      [-6, 0, 4],
      [0, 0, 6],
      [6, 0, 4],
      [12, 0, 0],
    ];
  }
  if (profilePts.length < 3) {
    profilePts = circleRing([0, 0, 0], positiveOr(options.radius ?? 2, 2), 8);
  }
  const closedProfile = options.closedProfile ?? true;
  const profileCount = clampInt(
    Math.round(finiteOr(options.profileSegments ?? profilePts.length, 8)),
    closedProfile ? 3 : 2,
    32,
  );
  const profileResampled = resampleRing(profilePts, profileCount, closedProfile);
  const pathCount = options.pathSegments
    ? clampInt(Math.round(options.pathSegments), 2, 64)
    : pathPts.length;
  const pathResampled =
    pathCount === pathPts.length ? pathPts : resampleRing(pathPts, pathCount, false);
  const profileCentre = centroidPt(profileResampled);
  const offsets = profileResampled.map((p) => subPt(p, profileCentre));
  const tangentAt = (i: number): Pt => {
    const prev = pathResampled[Math.max(0, i - 1)] as Pt;
    const next = pathResampled[Math.min(pathResampled.length - 1, i + 1)] as Pt;
    return normalizePt(subPt(next, prev), [1, 0, 0]);
  };
  let prevE1: Pt | null = null;
  const rings: Pt[][] = pathResampled.map((centre, i) => {
    const tangent = tangentAt(i);
    const { e1, e2 } = frameAt(tangent, prevE1);
    prevE1 = e1;
    return offsets.map((o) =>
      addPt(
        addPt(addPt(centre, scalePt(e1, dotPt(o, e1))), scalePt(e2, dotPt(o, e2))),
        scalePt(tangent, dotPt(o, tangent)),
      ),
    );
  });
  return cageFromRings(rings, {
    closedRing: closedProfile,
    capped: options.capped ?? closedProfile,
    name: options.name ?? "SubDSweep1",
    color: [196, 132, 74],
  });
}

export function SubDSweep1(...args: [unknown?, unknown?, SubDSweep1Options?]): SubDCage {
  const [profile, path, options] = args;
  return createSubDSweep1Cage(
    profile as SubDPointInput | number | undefined,
    path as SubDPointInput | number | undefined,
    options ?? {},
  );
}

export const createSubDSweep1 = createSubDSweep1Cage;

export interface MultiPipeOptions {
  radius?: number;
  radii?: number[];
  radialSegments?: number;
  segments?: number;
  capped?: boolean;
  name?: string;
  color?: Tup;
}

export function createMultiPipeCage(
  paths: SubDPointInput[] | SubDPointInput = [],
  radiusOrOptions: number | number[] | MultiPipeOptions = 1,
  maybeOptions: MultiPipeOptions = {},
): SubDCage {
  const options: MultiPipeOptions =
    radiusOrOptions && typeof radiusOrOptions === "object" && !Array.isArray(radiusOrOptions)
      ? { ...(radiusOrOptions as MultiPipeOptions), ...maybeOptions }
      : { ...maybeOptions };
  if (Array.isArray(radiusOrOptions)) options.radii = radiusOrOptions;
  if (typeof radiusOrOptions === "number") options.radius = radiusOrOptions;

  let list: SubDPointInput[] = [];
  if (isPtArray(paths)) list = [paths as Pt[]];
  else if (Array.isArray(paths)) list = paths as SubDPointInput[];
  else if (paths && typeof paths === "object") list = [paths as SubDPointInput];

  let pathPtsList = list
    .map((p) => cleanRing(pointsFrom(p), false))
    .filter((pts) => pts.length >= 2);
  if (pathPtsList.length === 0) {
    pathPtsList = [
      [
        [-12, -5, 0],
        [0, -5, 7],
        [12, -5, 0],
      ],
      [
        [-12, 5, 0],
        [0, 5, 7],
        [12, 5, 0],
      ],
    ];
  }
  const radial = clampInt(
    Math.round(finiteOr(options.radialSegments ?? options.segments ?? 8, 8)),
    3,
    24,
  );
  const cages: SubDCage[] = pathPtsList.map((pathPts, pi) => {
    const radius = positiveOr(
      finiteOr(options.radii?.[pi] ?? options.radius ?? 1, 1),
      1,
    );
    const tangentAt = (i: number): Pt => {
      const prev = pathPts[Math.max(0, i - 1)] as Pt;
      const next = pathPts[Math.min(pathPts.length - 1, i + 1)] as Pt;
      return normalizePt(subPt(next, prev), [1, 0, 0]);
    };
    let prevE1: Pt | null = null;
    const rings = pathPts.map((centre, i) => {
      const { e1, e2 } = frameAt(tangentAt(i), prevE1);
      prevE1 = e1;
      return Array.from({ length: radial }, (_, k) => {
        const a = (k / radial) * Math.PI * 2;
        return addPt(
          centre,
          addPt(scalePt(e1, radius * Math.cos(a)), scalePt(e2, radius * Math.sin(a))),
        );
      });
    });
    return cageFromRings(rings, {
      closedRing: true,
      capped: options.capped ?? true,
      name: options.name ?? "MultiPipe",
      color: options.color ?? [196, 132, 74],
    });
  });
  if (cages.length === 1) return cages[0] as SubDCage;
  return Stitch(cages, 0);
}

export function MultiPipe(
  ...args: Parameters<typeof createMultiPipeCage>
): SubDCage {
  return createMultiPipeCage(...args);
}

export const createMultiPipe = createMultiPipeCage;

/* ===================================================================== */
/* Stitch (weld / merge cages)                                           */
/* ===================================================================== */

export function Stitch(
  a: SubDCage | SubDCage[],
  b?: SubDCage | number,
  tolerance = 1e-4,
): SubDCage {
  const cages: SubDCage[] = Array.isArray(a)
    ? a
    : b && typeof b === "object"
      ? [a, b]
      : [a];
  const tol = typeof b === "number" ? b : Math.max(0, finiteOr(tolerance, 1e-4));
  const first = cages[0];
  if (!first) return makeCage([], [], "Stitch");
  const vertices: Pt[] = [];
  const faces: number[][] = [];
  const exact = new Map<string, number>();
  const keyOf = (p: Pt): string => `${p[0].toFixed(6)},${p[1].toFixed(6)},${p[2].toFixed(6)}`;
  const weld = (p: Pt): number => {
    if (tol > 0) {
      for (let i = 0; i < vertices.length; i += 1) {
        if (lengthPt(subPt(p, vertices[i] as Pt)) <= tol) return i;
      }
    } else {
      const k = keyOf(p);
      const hit = exact.get(k);
      if (hit !== undefined) return hit;
    }
    const idx = vertices.length;
    vertices.push(copyPt(p));
    if (tol <= 0) exact.set(keyOf(p), idx);
    return idx;
  };
  for (const cage of cages) {
    const remap = cage.vertices.map((p) => weld(p));
    for (const face of cage.faces) {
      const mapped = cleanFace(face.map((vi) => remap[vi] ?? -1).filter((v) => v >= 0));
      if (mapped.length >= 3) faces.push(mapped);
    }
  }
  const name =
    cages.length > 1 ? cages.map((c) => c.name).join("+") : first.name;
  return makeCage(vertices, faces, name, first.color, first.layer, first);
}

export function stitchSubDCages(
  a: SubDCage | SubDCage[],
  b?: SubDCage | number,
  tolerance?: number,
): SubDCage {
  return Stitch(a, b as SubDCage | number | undefined, tolerance ?? 1e-4);
}

export const weldSubDCage = (cage: SubDCage, tolerance = 1e-4): SubDCage =>
  Stitch(cage, tolerance);

/* ===================================================================== */
/* Knife (plane cut), Slide, OffsetSubD, MatchSubD, SoftTransform       */
/* ===================================================================== */

export interface KnifeOptions {
  point?: Pt | Vec3;
  planePoint?: Pt | Vec3;
  normal?: Pt | Vec3;
  planeNormal?: Pt | Vec3;
  keepPositive?: boolean;
  keepSide?: "positive" | "negative";
  capped?: boolean;
  name?: string;
}

export function Knife(
  cage: SubDCage,
  planePointOrOptions: Pt | Vec3 | KnifeOptions | number = [0, 0, 0],
  planeNormal: Pt | Vec3 = [0, 0, 1],
  keepNegative = false,
): SubDCage {
  let point: Pt = [0, 0, 0];
  let normal: Pt = [0, 0, 1];
  let negative = keepNegative;
  let capped = true;
  let name = `${cage.name} Knife`;
  if (typeof planePointOrOptions === "number") {
    const n = normalizePt(toPtLoose(planeNormal, [0, 0, 1]), [0, 0, 1]);
    normal = n;
    point = scalePt(n, finiteOr(planePointOrOptions, 0));
  } else if (
    planePointOrOptions &&
    typeof planePointOrOptions === "object" &&
    !Array.isArray(planePointOrOptions) &&
    !("x" in (planePointOrOptions as Record<string, unknown>))
  ) {
    const o = planePointOrOptions as KnifeOptions;
    point = toPtLoose(o.point ?? o.planePoint ?? [0, 0, 0], [0, 0, 0]);
    normal = normalizePt(toPtLoose(o.normal ?? o.planeNormal ?? planeNormal, [0, 0, 1]), [0, 0, 1]);
    negative = o.keepSide === "negative" || o.keepPositive === false;
    capped = o.capped ?? true;
    name = o.name ?? name;
  } else {
    point = toPtLoose(planePointOrOptions, [0, 0, 0]);
    normal = normalizePt(toPtLoose(planeNormal, [0, 0, 1]), [0, 0, 1]);
  }
  const side = negative ? -1 : 1;
  const signed = (p: Pt): number => dotPt(subPt(p, point), normal);
  const inside = (p: Pt): boolean => side * signed(p) >= -1e-9;

  const vertices: Pt[] = [];
  const origMap = new Map<number, number>();
  const getOrig = (orig: number): number => {
    const hit = origMap.get(orig);
    if (hit !== undefined) return hit;
    const idx = vertices.length;
    vertices.push(copyPt(vert(cage, orig)));
    origMap.set(orig, idx);
    return idx;
  };
  const interMap = new Map<string, number>();
  const capPoints: number[] = [];
  const getIntersection = (aIdx: number, bIdx: number): number => {
    const key = edgeKey(aIdx, bIdx);
    const hit = interMap.get(key);
    if (hit !== undefined) return hit;
    const pa = vert(cage, aIdx);
    const pb = vert(cage, bIdx);
    const da = signed(pa);
    const db = signed(pb);
    const denom = da - db;
    const t = Math.abs(denom) < 1e-12 ? 0.5 : Math.min(1, Math.max(0, da / denom));
    const idx = vertices.length;
    vertices.push(addPt(pa, scalePt(subPt(pb, pa), t)));
    interMap.set(key, idx);
    capPoints.push(idx);
    return idx;
  };

  interface ClipEntry {
    orig?: number;
    created?: number;
    pos: Pt;
  }
  const faces: number[][] = [];
  for (const face of cage.faces) {
    if (face.length < 3) continue;
    let poly: ClipEntry[] = face.map((vi) => ({ orig: vi, pos: vert(cage, vi) }));
    const clipped: ClipEntry[] = [];
    for (let i = 0; i < poly.length; i += 1) {
      const curr = poly[i] as ClipEntry;
      const prev = poly[(i + poly.length - 1) % poly.length] as ClipEntry;
      const currIn = inside(curr.pos);
      const prevIn = inside(prev.pos);
      const crossing = (): ClipEntry => {
        const aIdx = curr.orig ?? curr.created ?? -1;
        const bIdx = prev.orig ?? prev.created ?? -1;
        // Both endpoints are original cage vertices on a face edge, except
        // after earlier clips within this same face which never occur here
        // (single-plane Sutherland pass), so indices always resolve.
        const created = getIntersection(aIdx, bIdx);
        return { created, pos: vertices[created] as Pt };
      };
      if (currIn) {
        if (!prevIn) clipped.push(crossing());
        clipped.push(curr);
      } else if (prevIn) {
        clipped.push(crossing());
      }
    }
    poly = clipped;
    const mapped = cleanFace(
      poly.map((e) =>
        e.orig !== undefined ? getOrig(e.orig) : (e.created as number),
      ),
    );
    if (mapped.length >= 3) faces.push(mapped);
  }
  if (faces.length === 0) return cloneCageR7(cage);

  if (capped && capPoints.length >= 3) {
    const centre = centroidPt(capPoints.map((i) => vertices[i] as Pt));
    const helper: Pt = Math.abs(normal[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
    const u = normalizePt(crossPt(normal, helper), [1, 0, 0]);
    const v = normalizePt(crossPt(normal, u), [0, 1, 0]);
    const ordered = [...new Set(capPoints)].sort((ia, ib) => {
      const pa = vertices[ia] as Pt;
      const pb = vertices[ib] as Pt;
      const aa = Math.atan2(dotPt(subPt(pa, centre), v), dotPt(subPt(pa, centre), u));
      const ab = Math.atan2(dotPt(subPt(pb, centre), v), dotPt(subPt(pb, centre), u));
      return aa - ab;
    });
    // Ascending angle faces along +normal; flip when keeping the + side.
    faces.push(side > 0 ? [...ordered].reverse() : ordered);
  }

  // Prune vertices the cut clipped away, remapping faces/creases.
  const used = new Set<number>();
  faces.forEach((f) => f.forEach((vi) => used.add(vi)));
  const remap = new Map<number, number>();
  const prunedVertices: Pt[] = [];
  vertices.forEach((p, i) => {
    if (used.has(i)) {
      remap.set(i, prunedVertices.length);
      prunedVertices.push(copyPt(p));
    }
  });
  const prunedFaces = faces.map((f) => f.map((vi) => remap.get(vi) as number));
  const out = makeCage(prunedVertices, prunedFaces, name, cage.color, cage.layer, cage);
  out.smooth = cage.smooth;
  out.level = cage.level;
  if (cage.creases) {
    out.creases = cage.creases
      .map((e) => {
        const a = remap.get(e[0]);
        const b = remap.get(e[1]);
        return a !== undefined && b !== undefined ? ([a, b] as [number, number]) : null;
      })
      .filter((e): e is [number, number] => e !== null);
  }
  return out;
}

export const knifeSubDCage = Knife;

export interface SlideOptions {
  vertex?: number;
  vertexIndex?: number;
  index?: number;
  indices?: number[];
  edge?: [number, number];
  delta?: Pt | Vec3;
  direction?: Pt | Vec3;
  distance?: number;
  amount?: number;
}

export function Slide(
  cage: SubDCage,
  vertexOrDeltaOrOptions: number | Pt | Vec3 | SlideOptions | number[] = 0,
  deltaArg?: Pt | Vec3 | number,
): SubDCage {
  let indices: number[] = [0];
  let delta: Pt = [1, 0, 0];
  const readOptions = (o: SlideOptions): void => {
    indices = o.indices ?? (o.edge ? [...o.edge] : [o.vertex ?? o.vertexIndex ?? o.index ?? 0]);
    const base = toPtLoose(o.delta ?? o.direction ?? [1, 0, 0], [1, 0, 0]);
    const amt = finiteOr(o.distance ?? o.amount ?? 1, 1);
    delta = o.delta || o.direction ? scalePt(base, o.delta ? 1 : amt) : base;
    if (!o.delta && !o.direction) delta = scalePt(base, amt);
  };
  if (typeof vertexOrDeltaOrOptions === "number") {
    indices = [vertexOrDeltaOrOptions];
    if (Array.isArray(deltaArg)) delta = toPtLoose(deltaArg, [1, 0, 0]);
    else if (typeof deltaArg === "number") delta = [finiteOr(deltaArg, 1), 0, 0];
  } else if (Array.isArray(vertexOrDeltaOrOptions)) {
    const arr = vertexOrDeltaOrOptions as unknown[];
    if (arr.length === 3 && typeof arr[0] === "number" && typeof deltaArg === "number") {
      // Slide(cage, delta, vertexIndex) — flipped argument order.
      delta = toPtLoose(arr, [1, 0, 0]);
      indices = [deltaArg];
    } else if (arr.length > 0 && typeof arr[0] === "number" && Array.isArray(deltaArg)) {
      indices = arr.filter((v): v is number => typeof v === "number");
      delta = toPtLoose(deltaArg, [1, 0, 0]);
    } else if (arr.length > 0 && typeof arr[0] === "number" && typeof deltaArg === "number") {
      // Slide(cage, [i, j], distance) along +X.
      indices = arr.filter((v): v is number => typeof v === "number");
      delta = [finiteOr(deltaArg, 1), 0, 0];
    } else {
      // Slide(cage, delta) — slide vertex 0 (callers drag a chosen vertex).
      delta = toPtLoose(vertexOrDeltaOrOptions, [1, 0, 0]);
    }
  } else if (
    vertexOrDeltaOrOptions &&
    typeof vertexOrDeltaOrOptions === "object" &&
    ("x" in (vertexOrDeltaOrOptions as Record<string, unknown>) ||
      "y" in (vertexOrDeltaOrOptions as Record<string, unknown>))
  ) {
    delta = toPtLoose(vertexOrDeltaOrOptions, [1, 0, 0]);
  } else if (vertexOrDeltaOrOptions && typeof vertexOrDeltaOrOptions === "object") {
    readOptions(vertexOrDeltaOrOptions as SlideOptions);
  }
  const out = cloneCageR7(cage);
  for (const i of indices) {
    const p = out.vertices[i];
    if (p) out.vertices[i] = addPt(p, delta);
  }
  return out;
}

export const slideSubDVertex = Slide;
export const slideSubDEdge = Slide;

export function OffsetSubD(cage: SubDCage, distance = 1): SubDCage {
  const d = finiteOr(distance, 0);
  const normals = vertexNormals(cage);
  const out = cloneCageR7(cage);
  out.name = `${cage.name} Offset`;
  out.vertices = cage.vertices.map((p, i) =>
    addPt(p, scalePt(normals[i] ?? [0, 0, 1], d)),
  );
  return out;
}

export const offsetSubDCage = OffsetSubD;

export function MatchSubD(
  cage: SubDCage,
  target: SubDPointInput,
  strength = 1,
): SubDCage {
  const s = Math.min(1, Math.max(0, finiteOr(strength, 1)));
  const out = cloneCageR7(cage);
  const rec = target as unknown as Record<string, unknown>;
  const targetCage =
    rec && Array.isArray(rec["vertices"]) && Array.isArray(rec["faces"])
      ? (target as SubDCage)
      : null;
  if (targetCage && targetCage.vertices.length === cage.vertices.length) {
    out.vertices = cage.vertices.map((p, i) =>
      addPt(p, scalePt(subPt(targetCage.vertices[i] as Pt, p), s)),
    );
    return out;
  }
  let pts = pointsFrom(target);
  // Bound the nearest search on dense meshes.
  if (pts.length > 1200) {
    const stride = Math.ceil(pts.length / 1200);
    pts = pts.filter((_, i) => i % stride === 0);
  }
  if (pts.length === 0) return out;
  out.vertices = cage.vertices.map((p) => {
    let best: Pt = pts[0] as Pt;
    let bestD = Infinity;
    for (const q of pts) {
      const d = lengthPt(subPt(q, p));
      if (d < bestD) {
        bestD = d;
        best = q;
      }
    }
    return addPt(p, scalePt(subPt(best, p), s));
  });
  return out;
}

export const matchSubDCage = MatchSubD;

export interface SoftTransformOptions {
  center?: Pt | Vec3;
  vertex?: number;
  index?: number;
  delta?: Pt | Vec3;
  direction?: Pt | Vec3;
  distance?: number;
  radius?: number;
  falloff?: "cosine" | "smoothstep" | "linear";
}

export function SoftTransform(
  cage: SubDCage,
  centerOrOptions: Pt | Vec3 | number | SoftTransformOptions = [0, 0, 0],
  deltaArg: Pt | Vec3 | number = [0, 0, 5],
  radiusArg = 10,
): SubDCage {
  let centre: Pt = [0, 0, 0];
  let delta: Pt = toPtLoose(deltaArg, [0, 0, 5]);
  let radius = positiveOr(finiteOr(radiusArg, 10), 10);
  // SoftTransform(cage, delta, radius) — flipped order, centre = cage centroid.
  if (typeof deltaArg === "number" && (Array.isArray(centerOrOptions) || (centerOrOptions && typeof centerOrOptions === "object" && "x" in (centerOrOptions as Record<string, unknown>)))) {
    delta = toPtLoose(centerOrOptions, [0, 0, 5]);
    centre = centroidPt(cage.vertices);
    radius = positiveOr(finiteOr(deltaArg, 10), 10);
  }
  let falloff: NonNullable<SoftTransformOptions["falloff"]> = "cosine";
  if (typeof centerOrOptions === "number") {
    centre = copyPt(vert(cage, centerOrOptions));
  } else if (
    centerOrOptions &&
    typeof centerOrOptions === "object" &&
    !Array.isArray(centerOrOptions) &&
    !("x" in (centerOrOptions as Record<string, unknown>))
  ) {
    const o = centerOrOptions as SoftTransformOptions;
    const idx = o.vertex ?? o.index;
    centre =
      idx !== undefined
        ? copyPt(vert(cage, idx))
        : toPtLoose(o.center ?? [0, 0, 0], [0, 0, 0]);
    if (o.delta) delta = toPtLoose(o.delta, delta);
    else if (o.direction) delta = scalePt(toPtLoose(o.direction, delta), finiteOr(o.distance ?? 1, 1));
    radius = positiveOr(finiteOr(o.radius ?? radius, radius), radius);
    falloff = o.falloff ?? falloff;
  } else {
    centre = toPtLoose(centerOrOptions, [0, 0, 0]);
  }
  const out = cloneCageR7(cage);
  out.vertices = cage.vertices.map((p) => {
    const d = lengthPt(subPt(p, centre));
    if (d >= radius) return copyPt(p);
    const t = radius <= 0 ? 0 : d / radius;
    const w =
      falloff === "linear"
        ? 1 - t
        : falloff === "smoothstep"
          ? 1 - (3 * t * t - 2 * t * t * t)
          : (1 + Math.cos(Math.PI * t)) / 2;
    return addPt(p, scalePt(delta, Math.min(1, Math.max(0, w))));
  });
  return out;
}

export const softTransformSubD = SoftTransform;

/* ===================================================================== */
/* ExtrudeSubD / Bevel / Bridge / Reflect / Crease / InsertEdge          */
/* ===================================================================== */

export function ExtrudeSubD(cage: SubDCage, distance = 10): SubDCage {
  const out = cloneCageR7(cage);
  const face = out.faces[out.faces.length - 1];
  if (!face || face.length < 3) return out;
  const step = finiteOr(distance, 0);
  if (Math.abs(step) < 1e-12) return out;
  const offset = scalePt(faceNormal(cage, face), step);
  const moved = face.map((vi) => {
    out.vertices.push(addPt(vert(cage, vi), offset));
    return out.vertices.length - 1;
  });
  for (let i = 0; i < face.length; i += 1) {
    const next = (i + 1) % face.length;
    out.faces.push([face[i] as number, face[next] as number, moved[next] as number, moved[i] as number]);
  }
  const origIndex = out.faces.length - 1 - face.length;
  out.faces[origIndex] = moved;
  const top = out.faces.splice(origIndex, 1)[0] as number[];
  out.faces.push(top);
  return out;
}

export const extrudeSubD = ExtrudeSubD;

function insetLastFace(cage: SubDCage, ratio: number, lift: number): SubDCage {
  const out = cloneCageR7(cage);
  const face = out.faces[out.faces.length - 1];
  if (!face || face.length < 3) return out;
  const t = Math.min(0.9, Math.max(0.01, finiteOr(ratio, 0.2)));
  const pts = face.map((vi) => vert(cage, vi));
  const centre = centroidPt(pts);
  const normal = faceNormal(cage, face);
  const radius = Math.max(...pts.map((p) => lengthPt(subPt(p, centre))), 1e-9);
  const liftVec = scalePt(normal, lift * radius);
  const insetIdx = pts.map((p) => {
    out.vertices.push(
      addPt(
        [
          centre[0] + (p[0] - centre[0]) * (1 - t),
          centre[1] + (p[1] - centre[1]) * (1 - t),
          centre[2] + (p[2] - centre[2]) * (1 - t),
        ],
        liftVec,
      ),
    );
    return out.vertices.length - 1;
  });
  for (let i = 0; i < face.length; i += 1) {
    const next = (i + 1) % face.length;
    out.faces.push([face[i] as number, face[next] as number, insetIdx[next] as number, insetIdx[i] as number]);
  }
  const origIndex = out.faces.length - 1 - face.length;
  out.faces[origIndex] = insetIdx;
  const top = out.faces.splice(origIndex, 1)[0] as number[];
  out.faces.push(top);
  return out;
}

export function Bevel(cage: SubDCage, ratio = 0.15): SubDCage {
  return insetLastFace(cage, ratio, 0.5);
}

export const bevelSubD = Bevel;
export const SubDBevelR7 = Bevel;

export interface BridgeOptions {
  distance?: number;
  name?: string;
}

export function Bridge(a: SubDCage, b?: SubDCage, options: BridgeOptions = {}): SubDCage {
  if (!b) {
    const out = ExtrudeSubD(a, finiteOr(options.distance ?? 5, 5));
    out.name = options.name ?? "Bridge";
    return out;
  }
  const vertices: Pt[] = [...a.vertices.map(copyPt), ...b.vertices.map(copyPt)];
  const aLoop = a.faces[a.faces.length - 1] ?? [];
  const bLoop = b.faces[0] ?? [];
  const faces: number[][] = [];
  a.faces.forEach((f, i) => {
    if (i !== a.faces.length - 1) faces.push([...f]);
  });
  b.faces.forEach((f, i) => {
    if (i !== 0) faces.push(f.map((vi) => vi + a.vertices.length));
  });
  const n = aLoop.length;
  const m = bLoop.length;
  const steps = Math.max(n, m);
  for (let i = 0; i < steps; i += 1) {
    const quad = cleanFace([
      aLoop[i % n] as number,
      aLoop[(i + 1) % n] as number,
      (a.vertices.length + (bLoop[(i + 1) % m] as number)),
      a.vertices.length + (bLoop[i % m] as number),
    ]);
    if (quad.length >= 3) faces.push(quad);
  }
  return makeCage(vertices, faces, options.name ?? "Bridge", a.color, a.layer, a);
}

export const bridgeSubDCages = Bridge;

export function Reflect(
  cage: SubDCage,
  planePoint: Pt | Vec3 = [0, 0, 0],
  planeNormal: Pt | Vec3 = [1, 0, 0],
): SubDCage {
  const origin = toPtLoose(planePoint, [0, 0, 0]);
  const n = normalizePt(toPtLoose(planeNormal, [1, 0, 0]), [1, 0, 0]);
  const out = cloneCageR7(cage);
  out.vertices = cage.vertices.map((p) => {
    const d = dotPt(subPt(p, origin), n);
    return subPt(p, scalePt(n, 2 * d));
  });
  out.faces = cage.faces.map((f) => [...f].reverse());
  if (out.creases) out.creases = out.creases.map((e) => [...e] as [number, number]);
  return out;
}

export const reflectSubDPlane = Reflect;

export type SubDControlEdge = readonly [number, number];

/** Undirected cage edges, not diagonals of the triangulated display mesh. */
export function listSubDControlEdges(cage: SubDCage): [number, number][] {
  const byKey = new Map<string, [number, number]>();
  const valid = (index: number) =>
    Number.isInteger(index) && index >= 0 && index < cage.vertices.length;
  for (const face of cage.faces) {
    for (let i = 0; i < face.length; i++) {
      const a = face[i]!, b = face[(i + 1) % face.length]!;
      if (a === b || !valid(a) || !valid(b)) continue;
      byKey.set(edgeKey(a, b), [Math.min(a, b), Math.max(a, b)]);
    }
  }
  return [...byKey.values()];
}

export type SubDEdgeCreaseResult =
  | { ok: true; cage: SubDCage; changed: number }
  | { ok: false; error: string };

/**
 * Adds or removes hard crease tags on explicitly identified control-net edges.
 * Rejects all input on an invalid edge; never falls back to a face or all edges.
 * Tag removal does not change the natural boundary behavior of a one-face edge.
 * Returns the existing cage unchanged when none of the requested tags changed.
 */
export function setSubDControlEdgeCrease(
  cage: SubDCage, edges: readonly SubDControlEdge[], hard: boolean,
): SubDEdgeCreaseResult {
  if (!edges.length) return { ok: false, error: "Select one or more SubD control edges." };
  const valid = new Set(listSubDControlEdges(cage).map(([a, b]) => edgeKey(a, b)));
  const requested = new Map<string, [number, number]>();
  for (const edge of edges) {
    const [a, b] = edge;
    if (edge.length !== 2 || !Number.isInteger(a) || !Number.isInteger(b) || !valid.has(edgeKey(a, b))) {
      return { ok: false, error: `Invalid SubD control edge ${a}–${b}; select a cage edge, not a mesh diagonal.` };
    }
    requested.set(edgeKey(a, b), [Math.min(a, b), Math.max(a, b)]);
  }
  const original = cage.creases ?? [];
  const existing = new Set(original.map(([a, b]) => edgeKey(a, b)));
  const soft = new Set((cage.softCreases ?? []).map(([a,b]) => edgeKey(a,b)));
  const changes = [...requested].filter(([key]) => soft.has(key) || (hard ? !existing.has(key) : existing.has(key)));
  if (!changes.length) return { ok: true, cage, changed: 0 };
  const out = cloneCageR7(cage);
  if (out.softCreases) {
    out.softCreases = out.softCreases.filter(([a,b]) => !requested.has(edgeKey(a,b)));
    if (!out.softCreases.length) delete out.softCreases;
  }
  const copied = out.creases ?? [];
  out.creases = hard
    ? [...copied, ...changes.map(([, edge]) => edge)]
    : copied.filter(([a, b]) => !requested.has(edgeKey(a, b)));
  return { ok: true, cage: out, changed: changes.length };
}

function normalizeEdges(
  cage: SubDCage,
  edges?: Array<[number, number]> | number,
  faceIndex?: number,
): Array<[number, number]> {
  if (Array.isArray(edges) && edges.length > 0 && Array.isArray(edges[0])) {
    return (edges as Array<[number, number]>)
      .filter((e) => e && e.length >= 2 && cage.vertices[e[0]] && cage.vertices[e[1]])
      .map((e) => [Math.min(e[0], e[1]), Math.max(e[0], e[1])] as [number, number]);
  }
  const fi =
    faceIndex !== undefined && cage.faces[faceIndex]
      ? faceIndex
      : cage.faces.length - 1;
  const face = cage.faces[fi] ?? [];
  const splitAt = typeof edges === "number" ? edges : -1;
  const result: Array<[number, number]> = [];
  for (let i = 0; i < face.length; i += 1) {
    if (splitAt >= 0 && i !== splitAt) continue;
    const a = face[i] as number;
    const b = face[(i + 1) % face.length] as number;
    result.push([Math.min(a, b), Math.max(a, b)]);
  }
  return result;
}

export function SubDCrease(
  cage: SubDCage,
  edges?: Array<[number, number]> | number,
  faceIndex?: number,
): SubDCage {
  const out = cloneCageR7(cage);
  const existing = new Map<string, [number, number]>();
  for (const e of out.creases ?? []) existing.set(edgeKey(e[0], e[1]), e);
  for (const e of normalizeEdges(cage, edges, faceIndex)) {
    existing.set(edgeKey(e[0], e[1]), e);
  }
  out.creases = [...existing.values()];
  return out;
}

export const creaseSubDCage = SubDCrease;
export const SetCrease = SubDCrease;

export function RemoveCrease(
  cage: SubDCage,
  edges?: Array<[number, number]> | number,
  faceIndex?: number,
): SubDCage {
  const out = cloneCageR7(cage);
  if (edges === undefined) {
    out.creases = [];
    return out;
  }
  const remove = new Set(normalizeEdges(cage, edges, faceIndex).map((e) => edgeKey(e[0], e[1])));
  out.creases = (out.creases ?? []).filter((e) => !remove.has(edgeKey(e[0], e[1])));
  return out;
}

export const removeSubDCrease = RemoveCrease;

export function InsertEdge(cage: SubDCage, faceIndex?: number): SubDCage {
  const out = cloneCageR7(cage);
  const fi =
    faceIndex !== undefined && cage.faces[faceIndex] ? faceIndex : out.faces.length - 1;
  const face = out.faces[fi];
  if (!face || face.length < 4) return out;
  const n = face.length;
  const mid = (a: number, b: number): number => {
    out.vertices.push(scalePt(addPt(vert(cage, a), vert(cage, b)), 0.5));
    return out.vertices.length - 1;
  };
  const j = Math.floor(n / 2);
  const m0 = mid(face[0] as number, face[1] as number);
  const m1 = mid(face[j] as number, face[(j + 1) % n] as number);
  const chain1: number[] = [m0];
  for (let i = 1; i <= j; i += 1) chain1.push(face[i] as number);
  chain1.push(m1);
  const chain2: number[] = [m1];
  for (let i = j + 1; i < j + 1 + n; i += 1) chain2.push(face[i % n] as number);
  chain2.push(m0);
  const f1 = cleanFace(chain1);
  const f2 = cleanFace(chain2);
  if (f1.length < 3 || f2.length < 3) return cloneCageR7(cage);
  out.faces[fi] = f1;
  out.faces.push(f2);
  out.creases = [];
  return out;
}

export const insertSubDEdge = InsertEdge;
export const SubDInsertEdge = InsertEdge;

/* ===================================================================== */
/* QuadRemesh (triangle pairing + quad subdivision)                      */
/* ===================================================================== */

function weldMeshTriangles(mesh: TriMeshData): { vertices: Pt[]; tris: number[][] } {
  const vertices: Pt[] = [];
  const map = new Map<string, number>();
  const weldIndex = (p: Pt): number => {
    const key = `${Math.round(p[0] * 10000)},${Math.round(p[1] * 10000)},${Math.round(p[2] * 10000)}`;
    const hit = map.get(key);
    if (hit !== undefined) return hit;
    const idx = vertices.length;
    vertices.push(copyPt(p));
    map.set(key, idx);
    return idx;
  };
  const tris: number[][] = [];
  const idx = mesh.indices.length > 0 ? mesh.indices : mesh.positions.map((_, i) => i);
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const tri = [idx[i] as number, idx[i + 1] as number, idx[i + 2] as number].map(
      (vi) => weldIndex(mesh.positions[vi] ?? [0, 0, 0]),
    );
    if (new Set(tri).size === 3) tris.push(tri);
  }
  return { vertices, tris };
}

function pairTrianglesToQuads(vertices: Pt[], tris: number[][]): number[][] {
  const edgeToTris = new Map<string, number[]>();
  tris.forEach((tri, ti) => {
    for (let e = 0; e < 3; e += 1) {
      const key = edgeKey(tri[e] as number, tri[(e + 1) % 3] as number);
      const list = edgeToTris.get(key) ?? [];
      list.push(ti);
      edgeToTris.set(key, list);
    }
  });
  const triNormal = (tri: number[]): Pt =>
    normalizePt(
      crossPt(
        subPt(vertices[tri[1] as number] as Pt, vertices[tri[0] as number] as Pt),
        subPt(vertices[tri[2] as number] as Pt, vertices[tri[0] as number] as Pt),
      ),
      [0, 0, 1],
    );
  const used = new Array<boolean>(tris.length).fill(false);
  const faces: number[][] = [];
  for (let ti = 0; ti < tris.length; ti += 1) {
    if (used[ti]) continue;
    const tri = tris[ti] as number[];
    let bestPartner = -1;
    let bestScore = -Infinity;
    let bestQuad: number[] | null = null;
    for (let e = 0; e < 3; e += 1) {
      const a = tri[e] as number;
      const b = tri[(e + 1) % 3] as number;
      const apexA = tri[(e + 2) % 3] as number;
      for (const oi of edgeToTris.get(edgeKey(a, b)) ?? []) {
        if (oi === ti || used[oi]) continue;
        const other = tris[oi] as number[];
        const apexB = other.find((v) => v !== a && v !== b);
        if (apexB === undefined || apexB === apexA) continue;
        const quad = [a, apexA, b, apexB];
        if (new Set(quad).size !== 4) continue;
        const score = dotPt(triNormal(tri), triNormal(other));
        if (score > bestScore) {
          bestScore = score;
          bestPartner = oi;
          bestQuad = quad;
        }
      }
    }
    used[ti] = true;
    if (bestPartner >= 0 && bestQuad) {
      used[bestPartner] = true;
      faces.push(bestQuad);
    } else {
      faces.push([...tri]);
    }
  }
  return faces;
}

/** Split every face once (quad -> 4 quads, triangle -> 4 triangles). */
function splitFacesOnce(cage: SubDCage): SubDCage {
  const out = cloneCageR7(cage);
  const midMap = new Map<string, number>();
  const midpoint = (a: number, b: number): number => {
    const key = edgeKey(a, b);
    const hit = midMap.get(key);
    if (hit !== undefined) return hit;
    const idx = out.vertices.length;
    out.vertices.push(scalePt(addPt(vert(cage, a), vert(cage, b)), 0.5));
    midMap.set(key, idx);
    return idx;
  };
  const faces: number[][] = [];
  for (const face of cage.faces) {
    if (face.length < 3) continue;
    const centreIdx = out.vertices.length;
    out.vertices.push(centroidPt(face.map((vi) => vert(cage, vi))));
    if (face.length === 3) {
      const [a, b, c] = face as [number, number, number];
      const mab = midpoint(a, b);
      const mbc = midpoint(b, c);
      const mca = midpoint(c, a);
      faces.push([a, mab, mca], [mab, b, mbc], [mca, mbc, c], [mab, mbc, mca]);
      // Centre vertex added above is unused for triangles; keep it harmless
      // by leaving it unreferenced (splitFacesOnce is only a remesh aid).
      void centreIdx;
    } else {
      for (let i = 0; i < face.length; i += 1) {
        const curr = face[i] as number;
        const next = face[(i + 1) % face.length] as number;
        const prev = face[(i + face.length - 1) % face.length] as number;
        faces.push([curr, midpoint(curr, next), centreIdx, midpoint(prev, curr)]);
      }
    }
  }
  out.faces = faces;
  out.creases = [];
  return out;
}

export interface QuadRemeshOptions {
  targetFaces?: number;
  targetFaceCount?: number;
  count?: number;
  resolution?: number;
  segments?: number;
  name?: string;
}

export function QuadRemesh(
  input: SubDCage | TriMeshData,
  targetOrOptions: number | QuadRemeshOptions = 200,
): SubDCage {
  const opts: QuadRemeshOptions =
    targetOrOptions && typeof targetOrOptions === "object" ? targetOrOptions : {};
  const rawTarget =
    typeof targetOrOptions === "number"
      ? targetOrOptions
      : (opts.targetFaces ?? opts.targetFaceCount ?? opts.count ?? opts.resolution ?? opts.segments ?? 200);
  const target = clampInt(Math.round(finiteOr(rawTarget, 200)), 4, 20000);
  const isCage =
    Array.isArray((input as SubDCage).vertices) && Array.isArray((input as SubDCage).faces);
  let cage: SubDCage;
  if (isCage) {
    cage = cloneCageR7(input as SubDCage);
  } else {
    const mesh = input as TriMeshData;
    const { vertices, tris } = weldMeshTriangles(mesh);
    cage = makeCage(
      vertices,
      pairTrianglesToQuads(vertices, tris),
      mesh.name || "QuadRemesh",
      mesh.color ?? SUBD_COLOR,
      mesh.layer ?? "Default",
    );
  }
  let guard = 0;
  while (cage.faces.length < target && guard < 5) {
    guard += 1;
    const next = splitFacesOnce(cage);
    if (next.faces.length > target * 1.6 && cage.faces.length >= target * 0.45) break;
    cage = next;
  }
  cage.name = opts.name ?? (cage.name.includes("QuadRemesh") || cage.name.includes("Remesh") ? cage.name : `${cage.name} QuadRemesh`);
  cage.smooth = true;
  return cage;
}

export const quadRemeshSubD = QuadRemesh;
export const createQuadRemeshCage = QuadRemesh;

/* ===================================================================== */
/* ToSubD / ToNURBS / SubDDisplayToggle                                  */
/* ===================================================================== */

export interface ToSubDOptions {
  name?: string;
  smooth?: boolean;
  level?: number;
}

export function ToSubD(
  input: TriMeshData | SubDCage | CurveData | Pt[] | Vec3[],
  options: ToSubDOptions = {},
): SubDCage {
  const rec = input as unknown as Record<string, unknown>;
  if (rec && Array.isArray(rec["vertices"]) && Array.isArray(rec["faces"])) {
    const cage = cloneCageR7(input as SubDCage);
    if (options.smooth !== undefined) cage.smooth = options.smooth;
    if (options.level !== undefined) cage.level = clampInt(Math.round(options.level), 0, 4);
    if (options.name) cage.name = options.name;
    return cage;
  }
  if (rec && Array.isArray(rec["positions"])) {
    const mesh = input as TriMeshData;
    const { vertices, tris } = weldMeshTriangles(mesh);
    const cage = makeCage(
      vertices,
      pairTrianglesToQuads(vertices, tris),
      options.name ?? `${mesh.name || "Mesh"} SubD`,
      mesh.color ?? SUBD_COLOR,
      mesh.layer ?? "Default",
    );
    cage.smooth = options.smooth ?? true;
    cage.level = clampInt(Math.round(options.level ?? 2), 0, 4);
    return cage;
  }
  const pts = cleanRing(pointsFrom(input), true);
  if (pts.length >= 3) {
    const cage = makeCage(
      pts,
      [pts.map((_, i) => i)],
      options.name ?? "SubD",
      SUBD_COLOR,
      "Default",
    );
    cage.smooth = options.smooth ?? true;
    cage.level = clampInt(Math.round(options.level ?? 2), 0, 4);
    return cage;
  }
  if (pts.length === 2) {
    const dir = normalizePt(subPt(pts[1] as Pt, pts[0] as Pt), [0, 1, 0]);
    const perp: Pt = Math.abs(dir[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
    const side = normalizePt(crossPt(dir, perp), [0, 1, 0]);
    const verts = [
      pts[0] as Pt,
      pts[1] as Pt,
      addPt(pts[1] as Pt, side),
      addPt(pts[0] as Pt, side),
    ];
    return makeCage(verts, [[0, 1, 2, 3]], options.name ?? "SubD", SUBD_COLOR, "Default");
  }
  const fallback = cageFromRings([squareRing([0, 0, -5], 5, -5, 4), squareRing([0, 0, 5], 5, 5, 4)], {
    closedRing: true,
    capped: true,
    name: options.name ?? "SubDBox",
  });
  return fallback;
}

export function toSubDCage(
  input: TriMeshData | SubDCage | CurveData | Pt[] | Vec3[],
  options?: ToSubDOptions,
): SubDCage {
  return ToSubD(input, options ?? {});
}

export const convertToSubD = toSubDCage;

function smoothMeshNormals(mesh: TriMeshData): TriMeshData {
  const { vertices, tris } = weldMeshTriangles(mesh);
  const acc: Pt[] = vertices.map(() => [0, 0, 0]);
  for (const tri of tris) {
    const [a, b, c] = tri as [number, number, number];
    const n = crossPt(
      subPt(vertices[b] as Pt, vertices[a] as Pt),
      subPt(vertices[c] as Pt, vertices[a] as Pt),
    );
    for (const vi of tri) {
      const slot = acc[vi] as Pt;
      slot[0] += n[0];
      slot[1] += n[1];
      slot[2] += n[2];
    }
  }
  void acc;
  // Rebuild a clean indexed mesh sharing the welded vertices.
  const normals = acc.map((n) => normalizePt(n, [0, 0, 1]) as Tup);
  const positions: Tup[] = vertices.map((p) => copyPt(p) as Tup);
  const indices: number[] = [];
  tris.forEach((tri) => indices.push(...tri));
  return {
    id: mesh.id,
    name: mesh.name,
    layer: mesh.layer,
    color: [...mesh.color] as Tup,
    positions,
    normals,
    indices,
    edges: mesh.edges.map((e) => copyPt(e) as Tup),
    ...(mesh.opacity !== undefined ? { opacity: mesh.opacity } : {}),
    ...(mesh.roughness !== undefined ? { roughness: mesh.roughness } : {}),
    ...(mesh.metalness !== undefined ? { metalness: mesh.metalness } : {}),
  };
}

export function ToNURBS(cage: SubDCage, level?: number): SubDCage;
export function ToNURBS(mesh: TriMeshData): TriMeshData;
export function ToNURBS(input: SubDCage | TriMeshData, level = 3): SubDCage | TriMeshData {
  const rec = input as unknown as Record<string, unknown>;
  if (rec && Array.isArray(rec["vertices"]) && Array.isArray(rec["faces"])) {
    const cage = cloneCageR7(input as SubDCage);
    cage.smooth = true;
    cage.level = clampInt(Math.round(finiteOr(level, 3)), 0, 4);
    cage.name = cage.name.includes("NURBS") ? cage.name : `${cage.name} (NURBS)`;
    return cage;
  }
  const mesh = input as TriMeshData;
  const out = smoothMeshNormals(mesh);
  out.name = out.name.includes("NURBS") ? out.name : `${out.name} (NURBS)`;
  return out;
}

export function toNurbs(input: SubDCage | TriMeshData, level?: number): SubDCage | TriMeshData {
  return ToNURBS(input as SubDCage, level);
}

export const convertToNURBS = toNurbs;

export type SubDDisplayMode = boolean | "smooth" | "box" | "flat" | "toggle";

export function SubDDisplayToggle(
  cage: SubDCage,
  mode?: SubDDisplayMode | { smooth?: boolean; mode?: string; display?: string },
): SubDCage {
  const out = cloneCageR7(cage);
  let next: boolean;
  if (mode && typeof mode === "object") {
    const m = (mode.mode ?? mode.display ?? "").toLowerCase();
    next =
      mode.smooth !== undefined
        ? mode.smooth
        : m === "box" || m === "flat"
          ? false
          : m === "smooth"
            ? true
            : !cage.smooth;
  } else if (typeof mode === "boolean") {
    next = mode;
  } else if (typeof mode === "string") {
    const m = mode.toLowerCase();
    next = m === "box" || m === "flat" ? false : m === "smooth" ? true : !cage.smooth;
  } else {
    next = !cage.smooth;
  }
  out.smooth = next;
  return out;
}

export const toggleSubDDisplay = SubDDisplayToggle;
export const SubDTabToggle = SubDDisplayToggle;

/* ===================================================================== */
/* SelSubD helper (command wiring lives in App.tsx)                      */
/* ===================================================================== */

export function isSubDObjectName(name: string): boolean {
  return /subd/i.test(name);
}

export function SelSubD<T extends { id: string; name?: string }>(
  objects: T[],
  cages?: ReadonlyMap<string, SubDCage>,
): T[] {
  return objects.filter(
    (o) => (cages ? cages.has(o.id) : undefined) || isSubDObjectName(o.name ?? ""),
  );
}

export const selectSubDObjects = SelSubD;
