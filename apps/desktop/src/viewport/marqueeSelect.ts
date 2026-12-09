/*
 * Pure 2D screen-space marquee (rubber-band) selection math: Rhino
 * Window (left→right drag, full containment) vs Crossing (right→left
 * drag, intersection) for BOTH meshes and curves. Extracted from
 * `components/Viewport3D.tsx` (Wave A modularization); projection and
 * behind-camera rejection reuse `projectToContainer` from `./osnap`.
 * Records are structural (`{id, object, box}` / `{id, object, points}`)
 * so `MeshRecord`/`CurveRecord` from `./materials` satisfy them.
 */
import * as THREE from "three";
import { projectToContainer } from "./osnap";
import type { PaneRect } from "./osnap";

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
}

export function marqueeRectFromState(m: MarqueeState): MarqueeRect {
  return {
    left: Math.min(m.startX, m.curX),
    right: Math.max(m.startX, m.curX),
    top: Math.min(m.startY, m.curY),
    bottom: Math.max(m.startY, m.curY),
    windowSelect: m.curX >= m.startX, /* left -> right */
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

interface ProjectedSet {
  points: { x: number; y: number }[];
  behind: boolean;
}

/**
 * Mesh marquee: Window requires ALL 8 projected bbox corners inside
 * (and none behind the camera); Crossing requires the projected bbox
 * to intersect the rectangle.
 */
export function computeMarqueeMeshSelection(
  records: readonly MarqueeMeshLike[],
  m: MarqueeState,
  camera: THREE.Camera,
  paneRect: PaneRect,
  lockedIds: ReadonlySet<string>,
): string[] {
  const rect = marqueeRectFromState(m);
  const ids: string[] = [];
  for (const rec of records) {
    if (lockedIds.has(rec.id)) continue;
    const projected: ProjectedSet = { points: [], behind: false };
    for (const corner of bboxCornersWorld(rec)) {
      const p = projectToContainer(corner, camera, paneRect);
      if (!p) projected.behind = true;
      else projected.points.push(p);
    }
    if (projected.points.length === 0) continue;
    if (rect.windowSelect) {
      /* Window: ALL 8 projected bbox corners must lie inside. */
      if (projected.behind) continue;
      if (projected.points.every((p) => pointInMarqueeRect(p, rect))) ids.push(rec.id);
    } else {
      /* Crossing: projected bbox intersects the rectangle. */
      let minX = Infinity;
      let maxX = -Infinity;
      let minY = Infinity;
      let maxY = -Infinity;
      for (const p of projected.points) {
        if (p.x < minX) minX = p.x;
        if (p.x > maxX) maxX = p.x;
        if (p.y < minY) minY = p.y;
        if (p.y > maxY) maxY = p.y;
      }
      if (minX <= rect.right && maxX >= rect.left && minY <= rect.bottom && maxY >= rect.top) {
        ids.push(rec.id);
      }
    }
  }
  return ids;
}

/**
 * Curve marquee: Window requires ALL projected curve vertices inside
 * (and none behind the camera); Crossing requires ANY projected vertex
 * inside the rectangle.
 */
export function computeMarqueeCurveSelection(
  records: readonly MarqueeCurveLike[],
  m: MarqueeState,
  camera: THREE.Camera,
  paneRect: PaneRect,
  lockedIds: ReadonlySet<string>,
): string[] {
  const rect = marqueeRectFromState(m);
  const ids: string[] = [];
  for (const rec of records) {
    if (lockedIds.has(rec.id)) continue;
    rec.object.updateWorldMatrix(true, false);
    const projected: ProjectedSet = { points: [], behind: false };
    for (const p of rec.points) {
      const world = new THREE.Vector3(p[0], p[1], p[2]).applyMatrix4(rec.object.matrixWorld);
      const sp = projectToContainer(world, camera, paneRect);
      if (!sp) projected.behind = true;
      else projected.points.push(sp);
    }
    if (projected.points.length === 0) continue;
    if (rect.windowSelect) {
      /* Window: ALL projected curve vertices must lie inside. */
      if (projected.behind) continue;
      if (projected.points.every((pt) => pointInMarqueeRect(pt, rect))) ids.push(rec.id);
    } else {
      /* Crossing: any projected curve vertex inside the rectangle. */
      if (projected.points.some((pt) => pointInMarqueeRect(pt, rect))) ids.push(rec.id);
    }
  }
  return ids;
}
