/*
 * Pure 2D screen-space marquee (rubber-band) selection math: Rhino
 * Window (left→right drag, full containment) vs Crossing (right→left
 * drag, intersection) for BOTH meshes and curves. Extracted from
 * `components/Viewport3D.tsx` (Wave A modularization); both use a
 * cropped view frustum so clipped geometry cannot be selected.
 * Records are structural (`{id, object, box}` / `{id, object, points}`)
 * so `MeshRecord`/`CurveRecord` from `./materials` satisfy them.
 */
import { marqueeProjection, meshMarqueeTest } from "./marqueeMesh";
import * as THREE from "three";
import type { PaneRect } from "./osnap";
import type { TriMeshData } from "../types/blueprint";

export type PhysicalEdgePick = {
  source: TriMeshData;
  edge: readonly [number, number];
  a: [number, number, number];
  b: [number, number, number];
};

export interface MarqueeState {
  startX: number;
  startY: number;
  curX: number;
  curY: number;
}

export interface MarqueeRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
  /** true = Window (L→R, full containment); false = Crossing (R→L). */
  windowSelect: boolean;
}

export interface MarqueeMeshLike {
  id: string;
  object: THREE.Object3D;
  box: THREE.Box3;
}

export interface MarqueeCurveLike {
  id: string;
  object: THREE.Object3D;
  points: readonly (readonly [number, number, number])[];
  closed?: boolean;
}

export function marqueeRectFromState(m: MarqueeState | null | undefined): MarqueeRect {
  const n = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
  const sx = n(m?.startX), cx = n(m?.curX), sy = n(m?.startY), cy = n(m?.curY);
  return {
    left: Math.min(sx, cx),
    right: Math.max(sx, cx),
    top: Math.min(sy, cy),
    bottom: Math.max(sy, cy),
    windowSelect: cx >= sx, /* left -> right */
  };
}

export function pointInMarqueeRect(
  p: { x?: number; y?: number } | null | undefined,
  rect: MarqueeRect | null | undefined,
): boolean {
  if (!p || !rect) return false;
  const x = typeof p.x === "number" && Number.isFinite(p.x) ? p.x : NaN;
  const y = typeof p.y === "number" && Number.isFinite(p.y) ? p.y : NaN;
  if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
  if (!Number.isFinite(rect.left) || !Number.isFinite(rect.right) ||
      !Number.isFinite(rect.top) || !Number.isFinite(rect.bottom)) return false;
  return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
}

/** World-space bbox corners of a mesh-like record (matrixWorld applied). */
export function bboxCornersWorld(rec: MarqueeMeshLike | null | undefined): THREE.Vector3[] {
  if (!rec || !rec.object || !rec.box) return [];
  const box = rec.box;
  if (!Number.isFinite(box.min?.x) || !Number.isFinite(box.min?.y) || !Number.isFinite(box.min?.z) ||
      !Number.isFinite(box.max?.x) || !Number.isFinite(box.max?.y) || !Number.isFinite(box.max?.z)) return [];
  try { rec.object.updateWorldMatrix(true, false); } catch { return []; }
  const { min, max } = box;
  const corners: THREE.Vector3[] = [];
  for (const cx of [min.x, max.x]) {
    for (const cy of [min.y, max.y]) {
      for (const cz of [min.z, max.z]) {
        corners.push(new THREE.Vector3(cx, cy, cz).applyMatrix4(rec.object.matrixWorld));
      }
    }
  }
  return corners;
}

/** Cull boxes first; resolve partial overlaps against the actual faces. */
export function computeMarqueeMeshSelection(
  records: readonly MarqueeMeshLike[] | null | undefined,
  m: MarqueeState,
  camera: THREE.Camera,
  paneRect: PaneRect,
  lockedIds: ReadonlySet<string> | null | undefined,
): string[] {
  if (!Array.isArray(records)) return [];
  let hit: (rec: MarqueeMeshLike) => boolean;
  try { hit = meshMarqueeTest(camera, paneRect, marqueeRectFromState(m)); } catch { return []; }
  const locked = lockedIds ?? new Set<string>();
  const out: string[] = [];
  for (const rec of records) {
    if (!rec || !rec.id) continue;
    try {
      if (locked.has(rec.id)) continue;
      if (hit(rec)) out.push(rec.id);
    } catch { /* skip malformed record */ }
  }
  return out;
}

/** Intersect all six visible half-spaces before projecting either endpoint. */
export function segmentIntersectsMarquee(a: THREE.Vector3 | null | undefined, b: THREE.Vector3 | null | undefined, frustum: THREE.Frustum | null | undefined): boolean {
  if (!a || !b || !frustum || !Array.isArray(frustum.planes)) return false;
  if (!Number.isFinite(a.x) || !Number.isFinite(a.y) || !Number.isFinite(a.z) ||
      !Number.isFinite(b.x) || !Number.isFinite(b.y) || !Number.isFinite(b.z)) return false;
  let enter = 0;
  let exit = 1;
  for (const plane of frustum.planes) {
    if (!plane || typeof plane.distanceToPoint !== "function") return false;
    const start = plane.distanceToPoint(a);
    const end = plane.distanceToPoint(b);
    if (!Number.isFinite(start) || !Number.isFinite(end)) return false;
    if (start < 0 && end < 0) return false;
    const denom = start - end;
    if (denom === 0) {
      // Parallel to the plane: keep the more conservative bound.
      if (start < 0) return false;
      continue;
    }
    if (start < 0) enter = Math.max(enter, start / denom);
    if (end < 0) exit = Math.min(exit, start / denom);
    if (enter > exit) return false;
  }
  return enter <= exit + Number.EPSILON;
}

/** Window contains the full edge; crossing includes an intersection
 * anywhere along the edge path, even when both ends fall outside. */
export function marqueeEdgeTest(m: MarqueeState, camera: THREE.Camera, pane: PaneRect) {
  if (!camera || !pane || !Number.isFinite(pane.width) || !Number.isFinite(pane.height)) return () => false;
  const rect = marqueeRectFromState(m);
  let view: THREE.Matrix4 | null = null;
  try { view = marqueeProjection(camera, pane, {
    ...rect, left: Math.max(pane.left, rect.left), top: Math.max(pane.top, rect.top),
    right: Math.min(pane.left + pane.width, rect.right), bottom: Math.min(pane.top + pane.height, rect.bottom),
  }); } catch { view = null; }
  if (!view) return () => false;
  const frustum = new THREE.Frustum().setFromProjectionMatrix(view);
  const previous = new THREE.Vector3(), next = new THREE.Vector3();
  return (points: readonly (readonly [number, number, number])[] | null | undefined) => {
    if (!Array.isArray(points) || points.length < 2) return false;
    if (points.some((point) => !Array.isArray(point) || point.length < 3 || !point.every((v) => typeof v === "number" && Number.isFinite(v)))) return false;
    try { previous.fromArray(points[0] as number[]); } catch { return false; }
    if (rect.windowSelect && !frustum.containsPoint(previous)) return false;
    for (let i = 1; i < points.length; i++) {
      try { next.fromArray(points[i] as number[]); } catch { return false; }
      if (rect.windowSelect ? !frustum.containsPoint(next) : segmentIntersectsMarquee(previous, next, frustum))
        return !rect.windowSelect;
      previous.copy(next);
    }
    return rect.windowSelect;
  };
}

/** Curve Window uses full containment; Crossing also includes intersecting segments. */
export function computeMarqueeCurveSelection(
  records: readonly MarqueeCurveLike[] | null | undefined,
  m: MarqueeState,
  camera: THREE.Camera,
  paneRect: PaneRect,
  lockedIds: ReadonlySet<string> | null | undefined,
): string[] {
  if (!Array.isArray(records)) return [];
  const rect = marqueeRectFromState(m);
  let view: THREE.Matrix4 | null = null;
  try { view = marqueeProjection(camera, paneRect, rect); } catch { view = null; }
  if (!view) return [];
  const frustum = new THREE.Frustum().setFromProjectionMatrix(view);
  const ids: string[] = [];
  const first = new THREE.Vector3();
  let prev = new THREE.Vector3(), next = new THREE.Vector3();
  const locked = lockedIds ?? new Set<string>();
  for (const rec of records) {
    if (!rec || !rec.id) continue;
    const object = rec.object;
    const points = rec.points;
    if (!object || !Array.isArray(points) || points.length === 0) continue;
    if (locked.has(rec.id)) continue;
    try { if (!object.visible) continue; } catch { continue; }
    try { object.updateWorldMatrix(true, false); } catch { continue; }
    try { first.fromArray(points[0] as number[]).applyMatrix4(object.matrixWorld); } catch { continue; }
    if (!Number.isFinite(first.x) || !Number.isFinite(first.y) || !Number.isFinite(first.z)) continue;
    prev.copy(first);
    let hit = Number.isFinite(first.lengthSq()) && frustum.containsPoint(first);
    // Window stops at the first excluded point; Crossing at the first hit.
    for (let i = 1; i < points.length && hit === rect.windowSelect; i++) {
      const pt = points[i];
      if (!Array.isArray(pt) || pt.length < 3 || !pt.every((v) => typeof v === "number" && Number.isFinite(v))) { hit = false; break; }
      try { next.fromArray(pt as number[]).applyMatrix4(object.matrixWorld); } catch { hit = false; break; }
      if (!Number.isFinite(next.x) || !Number.isFinite(next.y) || !Number.isFinite(next.z)) { hit = false; break; }
      hit = rect.windowSelect
        ? Number.isFinite(next.lengthSq()) && frustum.containsPoint(next)
        : segmentIntersectsMarquee(prev, next, frustum);
      const tmp = prev;
      prev = next;
      next = tmp;
    }
    if (hit || (!rect.windowSelect && !!rec.closed && points.length > 2 && segmentIntersectsMarquee(prev, first, frustum))) {
      ids.push(rec.id);
    }
  }
  return ids;
}
