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
  /** Keep the press/release direction if clamping collapses the horizontal span. */
  windowSelect?:boolean;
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

/** Only the original pane owns a marquee. Clamp before any ordinary,
 * curve, component or exact callback and use the same bounds for preview. */
export function clampMarqueeToPane(m:MarqueeState,pane:PaneRect):MarqueeState {
  const bound=(n:number,min:number,max:number)=>Math.max(min,Math.min(max,n));
  const startX=bound(m.startX,pane.left,pane.left+pane.width),curX=bound(m.curX,pane.left,pane.left+pane.width);
  const startY=bound(m.startY,pane.top,pane.top+pane.height),curY=bound(m.curY,pane.top,pane.top+pane.height);
  const windowSelect=m.windowSelect??m.curX>=m.startX;
  return {startX,startY,curX,curY,...(windowSelect!==(curX>=startX)?{windowSelect}:{})};
}

export function marqueeRectFromState(m: MarqueeState): MarqueeRect {
  return {
    left: Math.min(m.startX, m.curX),
    right: Math.max(m.startX, m.curX),
    top: Math.min(m.startY, m.curY),
    bottom: Math.max(m.startY, m.curY),
    windowSelect: m.windowSelect ?? m.curX >= m.startX, /* left -> right */
  };
}

export function pointInMarqueeRect(
  p: { x: number; y: number },
  rect: MarqueeRect,
): boolean {
  return p.x >= rect.left && p.x <= rect.right && p.y >= rect.top && p.y <= rect.bottom;
}

/** World-space bbox corners of a mesh-like record (matrixWorld applied). */
export function bboxCornersWorld(rec: MarqueeMeshLike): THREE.Vector3[] {
  rec.object.updateWorldMatrix(true, false);
  const { min, max } = rec.box;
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
  records: readonly MarqueeMeshLike[],
  m: MarqueeState,
  camera: THREE.Camera,
  paneRect: PaneRect,
  lockedIds: ReadonlySet<string>,
): string[] {
  const hit = meshMarqueeTest(camera,paneRect,marqueeRectFromState(m));
  return records.filter(rec=>!lockedIds.has(rec.id) && hit(rec)).map(rec=>rec.id);
}

/** Intersect all six visible half-spaces before projecting either endpoint. */
export function segmentIntersectsMarquee(a: THREE.Vector3, b: THREE.Vector3, frustum: THREE.Frustum): boolean {
  let enter = 0;
  let exit = 1;
  for (const plane of frustum.planes) {
    const start = plane.distanceToPoint(a);
    const end = plane.distanceToPoint(b);
    if (!Number.isFinite(start) || !Number.isFinite(end)) return false;
    if (start < 0 && end < 0) return false;
    if (start < 0) enter = Math.max(enter, start / (start - end));
    if (end < 0) exit = Math.min(exit, start / (start - end));
    if (enter > exit) return false;
  }
  return true;
}

/** Window contains the full edge; crossing includes an intersection
 * anywhere along the edge path, even when both ends fall outside. */
export function marqueeEdgeTest(m: MarqueeState, camera: THREE.Camera, pane: PaneRect) {
  const rect = marqueeRectFromState(m);
  const view = marqueeProjection(camera, pane, {
    ...rect, left: Math.max(pane.left, rect.left), top: Math.max(pane.top, rect.top),
    right: Math.min(pane.left + pane.width, rect.right), bottom: Math.min(pane.top + pane.height, rect.bottom),
  });
  if (!view) return () => false;
  const frustum = new THREE.Frustum().setFromProjectionMatrix(view);
  const previous = new THREE.Vector3(), next = new THREE.Vector3();
  return (points: readonly (readonly [number, number, number])[]) => {
    if (points.length < 2 || points.some(point => !point.every(Number.isFinite))) return false;
    previous.fromArray(points[0]!);
    if (rect.windowSelect && !frustum.containsPoint(previous)) return false;
    for (let i = 1; i < points.length; i++) {
      next.fromArray(points[i]!);
      if (rect.windowSelect ? !frustum.containsPoint(next) : segmentIntersectsMarquee(previous, next, frustum))
        return !rect.windowSelect;
      previous.copy(next);
    }
    return rect.windowSelect;
  };
}

/** Curve Window uses full containment; Crossing also includes intersecting segments. */
export function computeMarqueeCurveSelection(
  records: readonly MarqueeCurveLike[],
  m: MarqueeState,
  camera: THREE.Camera,
  paneRect: PaneRect,
  lockedIds: ReadonlySet<string>,
): string[] {
  const rect = marqueeRectFromState(m);
  const view = marqueeProjection(camera, paneRect, rect);
  if (!view) return [];
  const frustum = new THREE.Frustum().setFromProjectionMatrix(view);
  const ids: string[] = [];
  const first = new THREE.Vector3();
  let prev = new THREE.Vector3(), next = new THREE.Vector3();
  for (const { object, id, points, closed } of records) {
    if (!object.visible || lockedIds.has(id) || points.length === 0) continue;
    object.updateWorldMatrix(true, false);
    first.fromArray(points[0]!).applyMatrix4(object.matrixWorld);
    prev.copy(first);
    let hit = Number.isFinite(first.lengthSq()) && frustum.containsPoint(first);
    // Window stops at the first excluded point; Crossing at the first hit.
    for (let i = 1; i < points.length && hit === rect.windowSelect; i++) {
      next.fromArray(points[i]!).applyMatrix4(object.matrixWorld);
      hit = rect.windowSelect
        ? Number.isFinite(next.lengthSq()) && frustum.containsPoint(next)
        : segmentIntersectsMarquee(prev, next, frustum);
      const tmp = prev;
      prev = next;
      next = tmp;
    }
    if (hit || (!rect.windowSelect && closed && points.length > 2 && segmentIntersectsMarquee(prev, first, frustum))) {
      ids.push(id);
    }
  }
  return ids;
}
