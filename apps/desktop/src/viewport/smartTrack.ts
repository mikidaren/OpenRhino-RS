/*
 * Rhino 9 SmartTrack + OSnap HUD badge engine (pure TS, no rendering deps).
 *
 * Model: the user hovers temporary SmartPoints (max 8 active). From each
 * SmartPoint, guide rays emanate on the working plane:
 *   - orthogonal rays along the plane axes (0° / 90° / 180° / 270°) and
 *     along the plane normal ("Z"),
 *   - polar rays at a configurable angular step (15° / 30° / 45° …),
 *   - line-extension rays through pairs of SmartPoints,
 *   - intersections of any two guide rays from different SmartPoints.
 *
 * `computeSmartTrackSnap` projects the cursor onto every guide line (and
 * every ray–ray intersection) and returns the closest exact world point
 * within tolerance, the active guide segments to draw, and a localized
 * HUD badge label (e.g. "SmartTrack X 0°", "SmartTrack ∩ 45° / 90°").
 */
import type { AppLanguage } from "../i18n";
import type { Pt } from "../app/types";
import { cleanPoint } from "./precisionGuard";

export type { Pt };

/** Maximum number of simultaneously tracked SmartPoints (Rhino behaviour). */
export const MAX_SMART_POINTS = 8;

export type SmartPointKind = "point" | "end" | "mid" | "center" | "quad" | "near" | "grid";

export interface SmartPoint {
  id: string;
  point: Pt;
  label?: string;
  kind?: SmartPointKind;
  /** Disabled points stay in the list but emit no guide rays. */
  enabled?: boolean;
}

export type SmartTrackGuideKind =
  | "orthogonal-x"
  | "orthogonal-y"
  | "orthogonal-z"
  | "polar"
  | "extension";

/** A concrete guide ray (infinite line) before a cursor is snapped to it. */
export interface SmartTrackGuideLine {
  id: string;
  kind: SmartTrackGuideKind;
  anchorId: string;
  /** Second anchor for extension rays; undefined otherwise. */
  anchor2Id?: string;
  anchor: Pt;
  anchor2?: Pt;
  /** Unit 3D direction of the ray. */
  direction: Pt;
  /** Line angle in the working plane, degrees in [0, 360) (150°-style for extension lines is normalised by the caller-facing badge). */
  angleDeg: number;
  planar: boolean;
  label: string;
}

/** An active guide segment to render for a winning snap. */
export interface SmartTrackGuide {
  id: string;
  kind: SmartTrackGuideKind;
  anchorId: string;
  anchor2Id?: string;
  anchor: Pt;
  direction: Pt;
  angleDeg: number;
  start: Pt;
  end: Pt;
  label: string;
}

export type SmartTrackSnapKind = SmartTrackGuideKind | "intersection" | "none";

export interface SmartTrackOptions {
  /** Master switch; false always yields the no-snap fallback. */
  enabled?: boolean;
  language?: AppLanguage;
  /** Cap on active SmartPoints (default 8, clamped to >= 0). */
  maxSmartPoints?: number;
  /** World-unit distance from cursor to a guide within which it snaps. */
  snapTolerance?: number;
  /** Polar step in degrees (15 / 30 / 45 …); <= 0 disables polar rays. */
  polarStepDeg?: number;
  orthogonal?: boolean;
  polar?: boolean;
  extension?: boolean;
  intersection?: boolean;
  /** Working-plane normal (default world Z / top CPlane). */
  planeNormal?: Pt;
  planeXAxis?: Pt;
  planeYAxis?: Pt;
  /** Extra length added beyond the snapped point / anchors when materialising guide segments. */
  guideLength?: number;
  /** Precision Guard: suppress near-cardinal extension rays and clean snapped points. */
  precisionGuard?: boolean;
  precisionGuardAngleDeg?: number;
}

export interface SmartTrackSnapResult {
  snapped: boolean;
  /** Exact snapped world point (the raw cursor copy when nothing snapped). */
  point: Pt;
  snappedPoint: Pt;
  cursor: Pt;
  kind: SmartTrackSnapKind;
  snapKind: SmartTrackSnapKind;
  /** Winning guide segment(s): 1 for a ray snap, 2 for an intersection. */
  guides: SmartTrackGuide[];
  activeGuides: SmartTrackGuide[];
  guide: SmartTrackGuide | null;
  anchorId: string | null;
  anchorIds: string[];
  /** Cursor-to-snapped distance (Infinity when nothing snapped). */
  distance: number;
  snapDistance: number;
  /** Direction angle from the (first) anchor to the snapped point, or null. */
  angleDeg: number | null;
  /** Localized HUD badge, e.g. "SmartTrack X 0°" / "智能跟踪 ∩ 45° / 90°". */
  badge: string;
  badgeLabel: string;
  /** Canonical English label (same text as `badge` for English). */
  label: string;
}

/* ------------------------------------------------------------------ */
/* Small vector helpers (tuples, no allocation-heavy classes)         */
/* ------------------------------------------------------------------ */

function isFinitePt(p: Pt | undefined): p is Pt {
  return !!p && p.length === 3 && p.every((v) => Number.isFinite(v));
}
function dot(a: Pt, b: Pt): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}
function cross(a: Pt, b: Pt): Pt {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}
function len(a: Pt): number {
  return Math.hypot(a[0], a[1], a[2]);
}
function norm(a: Pt, fallback: Pt): Pt {
  const l = len(a);
  return l > 1e-12 ? [a[0] / l, a[1] / l, a[2] / l] : [...fallback] as Pt;
}
function add(a: Pt, b: Pt): Pt {
  return [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
}
function sub(a: Pt, b: Pt): Pt {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}
function scale(a: Pt, s: number): Pt {
  return [a[0] * s, a[1] * s, a[2] * s];
}
function dist(a: Pt, b: Pt): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}
function clonePt(p: Pt): Pt {
  return [p[0], p[1], p[2]];
}
function normDeg(deg: number): number {
  let d = deg % 360;
  if (d < 0) d += 360;
  // Avoid 359.9999999 style artefacts when printing.
  const r = Math.round(d * 1e6) / 1e6;
  return r >= 360 ? r - 360 : r;
}
function angleOfDirU(uDir: number, vDir: number): number {
  return normDeg((Math.atan2(vDir, uDir) * 180) / Math.PI);
}

interface PlaneBasis {
  u: Pt;
  v: Pt;
  n: Pt;
}

function planeBasis(normalInput: Pt | undefined, xInput?: Pt, yInput?: Pt): PlaneBasis {
  const n = isFinitePt(normalInput) ? norm(normalInput, [0, 0, 1]) : [0, 0, 1] as Pt;
  if (isFinitePt(xInput) && isFinitePt(yInput)) {
    const ux = norm(xInput, [1, 0, 0]);
    const vy = norm(yInput, [0, 1, 0]);
    if (Math.abs(dot(ux, vy)) < 1e-4 && Math.abs(dot(ux, n)) < 1e-4 && Math.abs(dot(vy, n)) < 1e-4) {
      return { u: ux, v: vy, n };
    }
  }
  const helper: Pt = Math.abs(n[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0];
  const u = norm(cross(helper, n), [1, 0, 0]);
  const v = cross(n, u);
  return { u, v, n };
}

interface UVW {
  u: number;
  v: number;
  w: number;
}
function toUVW(p: Pt, b: PlaneBasis): UVW {
  return { u: dot(p, b.u), v: dot(p, b.v), w: dot(p, b.n) };
}
function fromUVW(q: UVW, b: PlaneBasis): Pt {
  return add(add(scale(b.u, q.u), scale(b.v, q.v)), scale(b.n, q.w));
}

/* ------------------------------------------------------------------ */
/* SmartPoint list management (pure helpers + tracker class)          */
/* ------------------------------------------------------------------ */

export function activeSmartPoints(
  points: readonly SmartPoint[] | null | undefined,
  maxSmartPoints: number = MAX_SMART_POINTS,
): SmartPoint[] {
  const max = Math.max(0, Math.floor(Number.isFinite(maxSmartPoints) ? maxSmartPoints : MAX_SMART_POINTS));
  if (!Array.isArray(points)) return [];
  return points.filter((p) => !!p && p.enabled !== false && isFinitePt(p?.point)).slice(0, max);
}

export function addSmartPoint(
  points: readonly SmartPoint[] | null | undefined,
  point: SmartPoint,
  maxSmartPoints: number = MAX_SMART_POINTS,
): SmartPoint[] {
  const max = Math.max(1, Math.floor(Number.isFinite(maxSmartPoints) ? maxSmartPoints : MAX_SMART_POINTS));
  const base = Array.isArray(points) ? points : [];
  if (!point || !point.id) return [...base];
  const next = base.filter((p) => !!p && p.id !== point.id);
  next.push(point);
  return next.slice(-max);
}

export function toggleSmartPoint(
  points: readonly SmartPoint[] | null | undefined,
  point: SmartPoint,
  maxSmartPoints: number = MAX_SMART_POINTS,
): SmartPoint[] {
  const base = Array.isArray(points) ? points : [];
  if (!point || !point.id) return [...base];
  if (base.some((p) => !!p && p.id === point.id)) {
    return base.filter((p) => !!p && p.id !== point.id);
  }
  return addSmartPoint(base, point, maxSmartPoints);
}

export function removeSmartPoint(points: readonly SmartPoint[] | null | undefined, id: string): SmartPoint[] {
  if (!Array.isArray(points)) return [];
  return points.filter((p) => !!p && p.id !== id);
}

export function clearSmartPoints(): SmartPoint[] {
  return [];
}

export interface SmartTrackTrackerOptions {
  maxSmartPoints?: number;
  enabled?: boolean;
}

/** Stateful holder for the hovered SmartPoints (max 8, toggleable/clearable). */
export class SmartTrackTracker {
  private list: SmartPoint[] = [];
  private seq = 0;
  readonly maxActive: number;
  private on = true;

  constructor(options: SmartTrackTrackerOptions = {}) {
    this.maxActive = Math.max(
      1,
      Math.floor(Number.isFinite(options.maxSmartPoints) ? (options.maxSmartPoints as number) : MAX_SMART_POINTS),
    );
    this.on = options.enabled !== false;
  }

  get enabled(): boolean {
    return this.on;
  }
  get isEnabled(): boolean {
    return this.on;
  }
  get size(): number {
    return this.list.length;
  }
  get points(): SmartPoint[] {
    return [...this.list];
  }
  get activePoints(): SmartPoint[] {
    return this.list.filter((p) => p.enabled !== false);
  }

  setEnabled(on: boolean): void {
    this.on = on;
  }
  toggleEnabled(): boolean {
    this.on = !this.on;
    return this.on;
  }

  has(id: string): boolean {
    return this.list.some((p) => p.id === id);
  }

  add(point: SmartPoint): SmartPoint[] {
    this.list = addSmartPoint(this.list, point, this.maxActive);
    return this.points;
  }

  /** Convenience: track a raw world point, returns the created SmartPoint. */
  addPoint(point: Pt, extra: Partial<Omit<SmartPoint, "point">> = {}): SmartPoint {
    this.seq += 1;
    const sp: SmartPoint = {
      id: extra.id ?? `smart-${this.seq}`,
      point: clonePt(point),
      label: extra.label,
      kind: extra.kind,
      enabled: extra.enabled,
    };
    this.add(sp);
    return sp;
  }

  /** Hover-toggle: an already tracked id is removed, otherwise it is added. */
  toggle(point: SmartPoint): SmartPoint[] {
    this.list = toggleSmartPoint(this.list, point, this.maxActive);
    return this.points;
  }

  remove(id: string): SmartPoint[] {
    this.list = removeSmartPoint(this.list, id);
    return this.points;
  }

  clear(): SmartPoint[] {
    this.list = [];
    return this.points;
  }

  compute(cursor: Pt, options: SmartTrackOptions = {}): SmartTrackSnapResult {
    return computeSmartTrackSnap(cursor, this.list, {
      ...options,
      enabled: this.on && options.enabled !== false,
      maxSmartPoints: options.maxSmartPoints ?? this.maxActive,
    });
  }

  computeSnap(cursor: Pt, options: SmartTrackOptions = {}): SmartTrackSnapResult {
    return this.compute(cursor, options);
  }
}

export function createSmartTrackTracker(options: SmartTrackTrackerOptions = {}): SmartTrackTracker {
  return new SmartTrackTracker(options);
}

/* ------------------------------------------------------------------ */
/* Guide-ray construction                                             */
/* ------------------------------------------------------------------ */

/** All angles of a polar step, e.g. step 45 -> [0, 45, 90, …, 315]. */
export function polarGuideAngles(stepDeg: number): number[] {
  if (!Number.isFinite(stepDeg) || stepDeg <= 0 || stepDeg > 180) return [];
  const count = Math.max(1, Math.ceil(360 / stepDeg));
  return Array.from({ length: count }, (_, i) => normDeg(i * stepDeg));
}

function isOrthogonalAngle(angleDeg: number): boolean {
  const a = normDeg(angleDeg);
  return [0, 90, 180, 270].some((o) => Math.abs(a - o) < 1e-9);
}

export function buildSmartTrackGuides(
  smartPoints: readonly SmartPoint[] | null | undefined,
  options: SmartTrackOptions = {},
): SmartTrackGuideLine[] {
  const max = options.maxSmartPoints ?? MAX_SMART_POINTS;
  const pts = activeSmartPoints(Array.isArray(smartPoints) ? smartPoints : [], max);
  const basis = planeBasis(options.planeNormal, options.planeXAxis, options.planeYAxis);
  const { u, v, n } = basis;
  const doOrthogonal = options.orthogonal !== false;
  const doPolar = options.polar !== false;
  const doExtension = options.extension !== false;
  const step = options.polarStepDeg ?? 45;

  const lines: SmartTrackGuideLine[] = [];
  for (const sp of pts) {
    const name = sp.label ?? sp.id;
    if (doOrthogonal) {
      lines.push({
        id: `${sp.id}:ortho-x`, kind: "orthogonal-x", anchorId: sp.id,
        anchor: clonePt(sp.point), direction: clonePt(u), angleDeg: 0, planar: true,
        label: `Orthogonal X · ${name}`,
      });
      lines.push({
        id: `${sp.id}:ortho-y`, kind: "orthogonal-y", anchorId: sp.id,
        anchor: clonePt(sp.point), direction: clonePt(v), angleDeg: 90, planar: true,
        label: `Orthogonal Y · ${name}`,
      });
      lines.push({
        id: `${sp.id}:ortho-z`, kind: "orthogonal-z", anchorId: sp.id,
        anchor: clonePt(sp.point), direction: clonePt(n), angleDeg: 90, planar: false,
        label: `Orthogonal Z · ${name}`,
      });
    }
    if (doPolar && Number.isFinite(step) && step > 0 && step <= 180) {
      for (const angleDeg of polarGuideAngles(step)) {
        if (isOrthogonalAngle(angleDeg)) continue;
        const rad = (angleDeg * Math.PI) / 180;
        const dir = norm(add(scale(u, Math.cos(rad)), scale(v, Math.sin(rad))), u);
        lines.push({
          id: `${sp.id}:polar-${angleDeg}`, kind: "polar", anchorId: sp.id,
          anchor: clonePt(sp.point), direction: dir, angleDeg, planar: true,
          label: `Polar ${angleDeg}° · ${name}`,
        });
      }
    }
  }

  if (doExtension) {
    for (let i = 0; i < pts.length; i += 1) {
      for (let j = i + 1; j < pts.length; j += 1) {
        const a = pts[i] as SmartPoint;
        const b = pts[j] as SmartPoint;
        const du = dot(sub(b.point, a.point), u);
        const dv = dot(sub(b.point, a.point), v);
        const l = Math.hypot(du, dv);
        if (l < 1e-9) continue;
        if (options.precisionGuard) {
          const guardCosTol = Math.cos(((options.precisionGuardAngleDeg ?? 2) * Math.PI) / 180);
          if (Math.max(Math.abs(du / l), Math.abs(dv / l)) >= guardCosTol) continue;
        }
        const dir = norm(add(scale(u, du / l), scale(v, dv / l)), u);
        lines.push({
          id: `${a.id}->${b.id}:extension`, kind: "extension",
          anchorId: a.id, anchor2Id: b.id,
          anchor: clonePt(a.point), anchor2: clonePt(b.point),
          direction: dir, angleDeg: normDeg(angleOfDirU(du / l, dv / l)),
          planar: true,
          label: `Extension · ${a.label ?? a.id}–${b.label ?? b.id}`,
        });
      }
    }
  }
  return lines;
}

/* ------------------------------------------------------------------ */
/* Badge localisation                                                 */
/* ------------------------------------------------------------------ */

const BADGE_ZH: Record<string, string> = {
  "orthogonal-x": "正交 X",
  "orthogonal-y": "正交 Y",
  "orthogonal-z": "正交 Z",
  polar: "极轴",
  extension: "延长线",
  intersection: "交点",
};

function badgeText(kind: SmartTrackSnapKind, angleDeg: number | null, language: AppLanguage | undefined): string {
  if (kind === "none") return "";
  const zh = language === "zh-CN";
  const prefix = zh ? "智能跟踪" : "SmartTrack";
  if (kind === "intersection") {
    return `${prefix} ∩`;
  }
  const word = zh ? (BADGE_ZH[kind] ?? kind) : kindLabelEn(kind);
  const angle = angleDeg !== null && Number.isFinite(angleDeg) ? ` ${Math.round(normDeg(angleDeg))}°` : "";
  return `${prefix} ${word}${angle}`;
}

function kindLabelEn(kind: SmartTrackSnapKind): string {
  switch (kind) {
    case "orthogonal-x": return "X";
    case "orthogonal-y": return "Y";
    case "orthogonal-z": return "Z";
    case "polar": return "Polar";
    case "extension": return "Extension";
    case "intersection": return "Intersection";
    default: return "";
  }
}

function englishLabel(kind: SmartTrackSnapKind, angleDeg: number | null): string {
  if (kind === "none") return "";
  if (kind === "intersection") return "SmartTrack Intersection";
  const angle = angleDeg !== null && Number.isFinite(angleDeg) ? ` ${Math.round(normDeg(angleDeg))}°` : "";
  return `SmartTrack ${kindLabelEn(kind)}${angle}`;
}

/* ------------------------------------------------------------------ */
/* Snap solver                                                        */
/* ------------------------------------------------------------------ */

interface Candidate {
  point: Pt;
  distance: number;
  kind: SmartTrackSnapKind;
  lines: SmartTrackGuideLine[];
  angleDeg: number | null;
  /** Lower is better; only used to break exact distance ties. */
  priority: number;
}

const KIND_PRIORITY: Record<SmartTrackSnapKind, number> = {
  intersection: 0,
  extension: 1,
  polar: 2,
  "orthogonal-x": 3,
  "orthogonal-y": 3,
  "orthogonal-z": 3,
  none: 4,
};

function noSnap(cursor: Pt, language: AppLanguage | undefined): SmartTrackSnapResult {
  const pt = clonePt(cursor);
  return {
    snapped: false,
    point: pt,
    snappedPoint: clonePt(pt),
    cursor: clonePt(cursor),
    kind: "none",
    snapKind: "none",
    guides: [],
    activeGuides: [],
    guide: null,
    anchorId: null,
    anchorIds: [],
    distance: Infinity,
    snapDistance: Infinity,
    angleDeg: null,
    badge: "",
    badgeLabel: "",
    label: "",
  };
}

function materializeGuide(
  line: SmartTrackGuideLine,
  snapped: Pt,
  guideLength: number | undefined,
  basis: PlaneBasis,
): SmartTrackGuide {
  let start: Pt;
  let end: Pt;
  if (line.planar) {
    const a = toUVW(line.anchor, basis);
    const s = toUVW(snapped, basis);
    const du = dot(line.direction, basis.u);
    const dv = dot(line.direction, basis.v);
    const dl = Math.hypot(du, dv) || 1;
    const ux = du / dl;
    const uy = dv / dl;
    const tAnchor = 0;
    const tSnap = (s.u - a.u) * ux + (s.v - a.v) * uy;
    let t0 = Math.min(tAnchor, tSnap);
    let t1 = Math.max(tAnchor, tSnap);
    if (line.anchor2) {
      const b = toUVW(line.anchor2, basis);
      const tB = (b.u - a.u) * ux + (b.v - a.v) * uy;
      t0 = Math.min(t0, tB);
      t1 = Math.max(t1, tB);
    }
    const span = Math.max(0, t1 - t0);
    const pad = guideLength !== undefined && Number.isFinite(guideLength) && guideLength >= 0
      ? guideLength
      : Math.max(0.5, 0.25 * span + 0.25);
    start = fromUVW({ u: a.u + ux * (t0 - pad), v: a.v + uy * (t0 - pad), w: a.w }, basis);
    end = fromUVW({ u: a.u + ux * (t1 + pad), v: a.v + uy * (t1 + pad), w: a.w }, basis);
  } else {
    const tSnap = dot(sub(snapped, line.anchor), line.direction);
    const t0 = Math.min(0, tSnap);
    const t1 = Math.max(0, tSnap);
    const span = Math.max(0, t1 - t0);
    const pad = guideLength !== undefined && Number.isFinite(guideLength) && guideLength >= 0
      ? guideLength
      : Math.max(0.5, 0.25 * span + 0.25);
    start = add(line.anchor, scale(line.direction, t0 - pad));
    end = add(line.anchor, scale(line.direction, t1 + pad));
  }
  return {
    id: line.id,
    kind: line.kind,
    anchorId: line.anchorId,
    anchor2Id: line.anchor2Id,
    anchor: clonePt(line.anchor),
    direction: clonePt(line.direction),
    angleDeg: line.angleDeg,
    start,
    end,
    label: line.label,
  };
}

/**
 * Snap `cursor` (world Pt) onto the SmartTrack guide network built from
 * `smartPoints`. Returns the exact snapped point, the active guide
 * segment(s), and a localized OSnap/SmartTrack HUD badge label.
 */
export function computeSmartTrackSnap(
  cursor: Pt,
  smartPoints: readonly SmartPoint[] | null | undefined,
  options: SmartTrackOptions = {},
): SmartTrackSnapResult {
  const safePoints = Array.isArray(smartPoints) ? smartPoints : [];
  if (!isFinitePt(cursor) || options.enabled === false) {
    return noSnap(isFinitePt(cursor) ? cursor : [0, 0, 0], options.language);
  }
  const tolerance = options.snapTolerance !== undefined && Number.isFinite(options.snapTolerance) && options.snapTolerance >= 0
    ? options.snapTolerance
    : 0.5;
  const basis = planeBasis(options.planeNormal, options.planeXAxis, options.planeYAxis);
  const lines = buildSmartTrackGuides(safePoints, options);
  if (lines.length === 0) return noSnap(cursor, options.language);

  const cur = toUVW(cursor, basis);
  const candidates: Candidate[] = [];

  for (const line of lines) {
    if (line.planar) {
      const a = toUVW(line.anchor, basis);
      const du = dot(line.direction, basis.u);
      const dv = dot(line.direction, basis.v);
      const dl = Math.hypot(du, dv);
      if (dl < 1e-12) continue;
      const ux = du / dl;
      const uy = dv / dl;
      const t = (cur.u - a.u) * ux + (cur.v - a.v) * uy;
      const rawSnapped = fromUVW({ u: a.u + ux * t, v: a.v + uy * t, w: a.w }, basis);
      const snapped = options.precisionGuard ? cleanPoint(rawSnapped) : rawSnapped;
      const d = dist(cursor, snapped);
      if (d <= tolerance + 1e-9) {
        const angleDeg = line.kind === "extension"
          ? normDeg(angleOfDirU(ux, uy))
          : line.kind === "polar"
            ? line.angleDeg
            : angleOfDirU(ux * Math.sign(t || 1), uy * Math.sign(t || 1));
        candidates.push({ point: snapped, distance: d, kind: line.kind, lines: [line], angleDeg, priority: KIND_PRIORITY[line.kind] });
      }
    } else {
      const t = dot(sub(cursor, line.anchor), line.direction);
      const rawSnapped = add(line.anchor, scale(line.direction, t));
      const snapped = options.precisionGuard ? cleanPoint(rawSnapped) : rawSnapped;
      const d = dist(cursor, snapped);
      if (d <= tolerance + 1e-9) {
        candidates.push({ point: snapped, distance: d, kind: line.kind, lines: [line], angleDeg: 90, priority: KIND_PRIORITY[line.kind] });
      }
    }
  }

  if (options.intersection !== false) {
    const planar = lines.filter((l) => l.planar);
    for (let i = 0; i < planar.length; i += 1) {
      for (let j = i + 1; j < planar.length; j += 1) {
        const l1 = planar[i] as SmartTrackGuideLine;
        const l2 = planar[j] as SmartTrackGuideLine;
        // Same-anchor pairs only intersect at the anchor itself, except
        // extension rays which are anchored at their first endpoint.
        const a1 = toUVW(l1.anchor, basis);
        const a2 = toUVW(l2.anchor, basis);
        const d1u = dot(l1.direction, basis.u);
        const d1v = dot(l1.direction, basis.v);
        const d2u = dot(l2.direction, basis.u);
        const d2v = dot(l2.direction, basis.v);
        const denom = d1u * d2v - d1v * d2u;
        if (Math.abs(denom) < 1e-12) continue;
        const ex = a2.u - a1.u;
        const ey = a2.v - a1.v;
        const t = (ex * d2v - ey * d2u) / denom;
        const s = (ex * d1v - ey * d1u) / denom;
        const pu = a1.u + d1u * t;
        const pv = a1.v + d1v * t;
        // Skip intersections sitting on an anchor (that is an OSnap to the
        // SmartPoint itself, not a ray–ray intersection).
        const onAnchor = (q: UVW): boolean => Math.hypot(pu - q.u, pv - q.v) < 1e-4;
        if (onAnchor(a1) || onAnchor(a2)) continue;
        if (l1.anchor2 && onAnchor(toUVW(l1.anchor2, basis))) continue;
        if (l2.anchor2 && onAnchor(toUVW(l2.anchor2, basis))) continue;
        void s;
        const rawSnapped = fromUVW({
          u: pu,
          v: pv,
          w: options.precisionGuard && Math.abs(a1.w - a2.w) > 1e-6
            ? (Math.min(Math.abs(cur.w - a1.w), Math.abs(cur.w - a2.w)) <= tolerance
                ? (Math.abs(cur.w - a1.w) <= Math.abs(cur.w - a2.w) ? a1.w : a2.w)
                : cur.w)
            : (a1.w + a2.w) / 2,
        }, basis);
        const snapped = options.precisionGuard ? cleanPoint(rawSnapped) : rawSnapped;
        const d = dist(cursor, snapped);
        if (d <= tolerance + 1e-9) {
          candidates.push({
            point: snapped, distance: d, kind: "intersection",
            lines: [l1, l2],
            angleDeg: angleOfDirU(d1u, d1v),
            priority: KIND_PRIORITY.intersection,
          });
        }
      }
    }
  }

  if (candidates.length === 0) return noSnap(cursor, options.language);

  candidates.sort((x, y) => (x.distance - y.distance) || (x.priority - y.priority));
  // Rhino semantics: when the cursor sits near the crossing of two guide
  // rays, the ray–ray intersection wins over either single-ray projection
  // (a single ray's projection is always at least as close to the cursor).
  // An intersection candidate only exists within tolerance of the cursor,
  // which already implies both parent rays are within tolerance too.
  const intersections = candidates.filter((c) => c.kind === "intersection");
  const best = (intersections[0] ?? candidates[0]) as Candidate;
  const guides = best.lines.map((line) => materializeGuide(line, best.point, options.guideLength, basis));
  const anchorIds = best.lines.flatMap((l) => (l.anchor2Id ? [l.anchorId, l.anchor2Id] : [l.anchorId]));
  const uniqueAnchors = [...new Set(anchorIds)];

  let angleDeg: number | null = best.angleDeg;
  if (best.kind === "intersection") {
    // Badge shows both ray angles, e.g. "∩ 45° / 90°".
    const a1 = Math.round(normDeg(best.lines[0]?.angleDeg ?? 0));
    const a2 = Math.round(normDeg(best.lines[1]?.angleDeg ?? 0));
    const zh = options.language === "zh-CN";
    const badge = `${zh ? "智能跟踪" : "SmartTrack"} ∩ ${a1}° / ${a2}°`;
    const label = `SmartTrack Intersection ${a1}° / ${a2}°`;
    return {
      snapped: true,
      point: clonePt(best.point),
      snappedPoint: clonePt(best.point),
      cursor: clonePt(cursor),
      kind: best.kind,
      snapKind: best.kind,
      guides,
      activeGuides: guides,
      guide: guides[0] ?? null,
      anchorId: uniqueAnchors[0] ?? null,
      anchorIds: uniqueAnchors,
      distance: best.distance,
      snapDistance: best.distance,
      angleDeg,
      badge,
      badgeLabel: badge,
      label,
    };
  }

  // For planar rays report the anchor->snapped direction (0/90/180/270 for
  // orthogonal, the polar step angle for polar rays).
  if (best.lines[0]?.planar) {
    const a = toUVW((best.lines[0] as SmartTrackGuideLine).anchor, basis);
    const sp = toUVW(best.point, basis);
    if (Math.hypot(sp.u - a.u, sp.v - a.v) > 1e-9) {
      angleDeg = angleOfDirU(sp.u - a.u, sp.v - a.v);
    }
  }
  const badge = badgeText(best.kind, angleDeg, options.language);
  const label = englishLabel(best.kind, angleDeg);
  return {
    snapped: true,
    point: clonePt(best.point),
    snappedPoint: clonePt(best.point),
    cursor: clonePt(cursor),
    kind: best.kind,
    snapKind: best.kind,
    guides,
    activeGuides: guides,
    guide: guides[0] ?? null,
    anchorId: uniqueAnchors[0] ?? null,
    anchorIds: uniqueAnchors,
    distance: best.distance,
    snapDistance: best.distance,
    angleDeg,
    badge,
    badgeLabel: badge,
    label,
  };
}

/* ------------------------------------------------------------------ */
/* Live viewport helpers (dwell registration, HUD labels, 3D segments) */
/* ------------------------------------------------------------------ */

/** Hover dwell (ms) over an OSnap hit before it becomes a SmartPoint. */
export const SMART_TRACK_DWELL_MS = 350;

/** Crisp guide colours used by the live Three.js overlay. */
export const SMART_TRACK_CYAN_HEX = "#22d3ee";
export const SMART_TRACK_WHITE_HEX = "#f8fafc";

/** Canonical short HUD labels shown in the OSnap floating badge. */
export function smartTrackHudLabel(
  resultOrKind: Pick<SmartTrackSnapResult, "snapped" | "kind"> | SmartTrackSnapKind,
): string {
  const kind: SmartTrackSnapKind =
    typeof resultOrKind === "string" ? resultOrKind : resultOrKind.snapped ? resultOrKind.kind : "none";
  switch (kind) {
    case "orthogonal-x":
    case "orthogonal-y":
    case "orthogonal-z":
      return "SmartTrack Ortho";
    case "polar":
      return "SmartTrack Polar";
    case "extension":
      return "SmartTrack Ext";
    case "intersection":
      return "SmartTrack Int";
    default:
      return "";
  }
}

function proximityEq(a: Pt, b: Pt, epsilon: number): boolean {
  return dist(a, b) <= Math.max(0, epsilon);
}

/**
 * Register a SmartPoint with duplicate suppression and FIFO cap:
 * a point already tracked within `epsilon` is not added twice, and the
 * list keeps at most `maxSmartPoints` entries (default 8, oldest evicted).
 */
export function registerSmartPoint(
  points: readonly SmartPoint[] | null | undefined,
  candidate: SmartPoint,
  maxSmartPoints: number = MAX_SMART_POINTS,
  epsilon: number = 1e-4,
): SmartPoint[] {
  const base = Array.isArray(points) ? points : [];
  if (!candidate || !isFinitePt(candidate.point)) return [...base];
  const eps = Number.isFinite(epsilon) ? Math.max(0, epsilon) : 1e-4;
  if (base.some((p) => !!p && isFinitePt(p.point) && proximityEq(p.point, candidate.point, eps))) {
    return [...base];
  }
  return addSmartPoint(base, candidate, maxSmartPoints);
}

/** Quantized key for a world point (dwell tracking / generated ids). */
export function smartPointKeyFor(point: Pt | null | undefined, quantum: number = 1e-3): string {
  if (!point || !isFinitePt(point)) return "NaN,NaN,NaN";
  const q = Number.isFinite(quantum) && quantum > 0 ? quantum : 1e-3;
  return `${Math.round(point[0] / q)},${Math.round(point[1] / q)},${Math.round(point[2] / q)}`;
}

/**
 * Dwell tracker: a candidate SmartPoint must be hovered continuously for
 * `dwellMs` (default 350ms) before `consider` registers it. Moving to a
 * different point resets the timer; the registered point is returned once.
 */
export class SmartPointDwellTracker {
  readonly dwellMs: number;
  private pending: { key: string; candidate: SmartPoint; startedAt: number } | null = null;
  private registeredKey: string | null = null;

  constructor(dwellMs: number = SMART_TRACK_DWELL_MS) {
    this.dwellMs = Number.isFinite(dwellMs) && dwellMs >= 0 ? dwellMs : SMART_TRACK_DWELL_MS;
  }

  get pendingSince(): number | null {
    return this.pending ? this.pending.startedAt : null;
  }

  get pendingKey(): string | null {
    return this.pending ? this.pending.key : null;
  }

  reset(): void {
    this.pending = null;
    this.registeredKey = null;
  }

  /** Drop the pending candidate (cursor left / command ended). */
  clearCandidate(): void {
    this.pending = null;
  }

  /**
   * Feed a hovered candidate at time `now` (ms). Returns the candidate once
   * it has been hovered for the full dwell, otherwise null.
   */
  consider(candidate: SmartPoint, now: number): SmartPoint | null {
    if (!candidate || !isFinitePt(candidate.point) || !Number.isFinite(now)) return null;
    const key = smartPointKeyFor(candidate.point);
    if (this.registeredKey === key) return null;
    if (!this.pending || this.pending.key !== key) {
      this.pending = { key, candidate, startedAt: now };
      if (this.dwellMs <= 0) {
        this.registeredKey = key;
        this.pending = null;
        return candidate;
      }
      return null;
    }
    if (now - this.pending.startedAt >= this.dwellMs) {
      this.registeredKey = key;
      const out = this.pending.candidate;
      this.pending = null;
      return out;
    }
    return null;
  }
}

/** Flatten winning guides to renderable pairs (start/end kept verbatim). */
export function buildSmartTrackGuideSegments(
  guides: readonly SmartTrackGuide[] | null | undefined,
): Array<{ start: Pt; end: Pt; kind: SmartTrackGuideKind; label: string }> {
  if (!Array.isArray(guides)) return [];
  const out: Array<{ start: Pt; end: Pt; kind: SmartTrackGuideKind; label: string }> = [];
  for (const g of guides) {
    if (!g || !isFinitePt(g.start) || !isFinitePt(g.end)) continue;
    out.push({ start: clonePt(g.start), end: clonePt(g.end), kind: g.kind, label: typeof g.label === "string" ? g.label : "" });
  }
  return out;
}

/** Flat xyz positions for a THREE.LineSegments geometry (6 numbers/segment). */
export function smartTrackGuideSegmentPositions(
  guides: readonly SmartTrackGuide[] | null | undefined,
): number[] {
  const positions: number[] = [];
  for (const seg of buildSmartTrackGuideSegments(guides)) {
    positions.push(seg.start[0], seg.start[1], seg.start[2], seg.end[0], seg.end[1], seg.end[2]);
  }
  return positions;
}

export interface ResolveSmartTrackPointArgs {
  /** Raw interactive cursor point (before any SmartTrack snap). */
  cursor: Pt;
  /** Exact OSnap hit point, if any — always wins over SmartTrack guides. */
  osnapPoint?: Pt | null;
  smartPoints: readonly SmartPoint[];
  enabled?: boolean;
  language?: AppLanguage;
  snapTolerance?: number;
  polarStepDeg?: number;
  planeNormal?: Pt;
  planeXAxis?: Pt;
  planeYAxis?: Pt;
  precisionGuard?: boolean;
  precisionGuardAngleDeg?: number;
}

export interface ResolveSmartTrackPointResult {
  point: Pt;
  /** Non-null only when a SmartTrack guide snap actually won. */
  smartTrack: SmartTrackSnapResult | null;
  snapped: boolean;
}

/**
 * Priority resolution for the live hover loop: an exact OSnap hit beats
 * SmartTrack; otherwise `computeSmartTrackSnap` resolves its own internal
 * priority (intersection > extension > polar > orthogonal on ties), and
 * when SmartTrack is toggled off the raw/osnap point passes through.
 */
export function resolveSmartTrackPoint(args: ResolveSmartTrackPointArgs): ResolveSmartTrackPointResult {
  const cursor = isFinitePt(args?.cursor) ? args.cursor : ([0, 0, 0] as Pt);
  if (args?.osnapPoint && isFinitePt(args.osnapPoint)) {
    return { point: clonePt(args.osnapPoint), smartTrack: null, snapped: false };
  }
  if (args?.enabled === false || !Array.isArray(args?.smartPoints) || args.smartPoints.length === 0) {
    return { point: clonePt(cursor), smartTrack: null, snapped: false };
  }
  const r = computeSmartTrackSnap(cursor, args.smartPoints, {
    enabled: true,
    language: args.language,
    snapTolerance: args.snapTolerance,
    polarStepDeg: args.polarStepDeg,
    planeNormal: args.planeNormal,
    planeXAxis: args.planeXAxis,
    planeYAxis: args.planeYAxis,
    precisionGuard: args.precisionGuard,
    precisionGuardAngleDeg: args.precisionGuardAngleDeg,
  });
  return r.snapped
    ? { point: clonePt(r.point), smartTrack: r, snapped: true }
    : { point: clonePt(cursor), smartTrack: null, snapped: false };
}
