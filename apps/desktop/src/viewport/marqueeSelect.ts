/*
 * Pure 2D screen-space marquee (rubber-band) selection math: Rhino
 * Window (left→right drag, full containment) vs Crossing (right→left
 * drag, intersection) for BOTH meshes and curves. Extracted from
 * `components/Viewport3D.tsx` (Wave A modularization); projection and
 * behind-camera rejection reuse `projectToContainer` from `./osnap`.
 * Records are structural (`{id, object, box}` / `{id, object, points}`)
 * so `MeshRecord`/`CurveRecord` from `./materials` satisfy them.
 */
import { meshMarqueeTest } from "./marqueeMesh";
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
  closed?: boolean;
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

function segmentIntersectsMarquee(
  a: { x: number; y: number },
  b: { x: number; y: number },
  rect: MarqueeRect,
): boolean {
  let enter = 0;
  let exit = 1;
  for (const [start, end, low, high] of [
    [a.x, b.x, rect.left, rect.right],
    [a.y, b.y, rect.top, rect.bottom],
  ] as const) {
    const delta = end - start;
    if (delta === 0) {
      if (start < low || start > high) return false;
      continue;
    }
    const t0 = (low - start) / delta;
    const t1 = (high - start) / delta;
    enter = Math.max(enter, Math.min(t0, t1));
    exit = Math.min(exit, Math.max(t0, t1));
    if (enter > exit) return false;
  }
  return true;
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
  const ids: string[] = [];
  for (const rec of records) {
    if (!rec.object.visible || lockedIds.has(rec.id)) continue;
    rec.object.updateWorldMatrix(true, false);
    const points = rec.points.map(([x, y, z]) => {
      const world = new THREE.Vector3(x, y, z).applyMatrix4(rec.object.matrixWorld);
      return projectToContainer(world, camera, paneRect);
    });
    if (points.length === 0) continue;
    if (rect.windowSelect) {
      if (points.every((point) => point != null && pointInMarqueeRect(point, rect))) ids.push(rec.id);
      continue;
    }
    if (points.some((point) => point != null && pointInMarqueeRect(point, rect))) {
      ids.push(rec.id);
      continue;
    }
    const segmentCount = rec.closed && points.length > 2 ? points.length : points.length - 1;
    for (let i = 0; i < segmentCount; i++) {
      const a = points[i];
      const b = points[(i + 1) % points.length];
      if (a && b && segmentIntersectsMarquee(a, b, rect)) {
        ids.push(rec.id);
        break;
      }
    }
  }
  return ids;
}
