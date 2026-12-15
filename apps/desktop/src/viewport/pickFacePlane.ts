import * as THREE from "three";
import type { FacePlane } from "../rhino/facePlane";
import type { Pt } from "../core/geometry/math";
import type { SnapHit } from "../types/blueprint";
import type { SnapCandidate } from "./osnap";

// Projection roundoff can place an exact near/far plane vertex a handful
// of ulps outside the normalized clip interval.
const inClip = (coordinate: number) =>
  Number.isFinite(coordinate) && Math.abs(coordinate) <= 1 + 64 * Number.EPSILON;

// Never filter by selection or editability here. Locked foreground geometry
// also occludes the target. Ignore the target's own boundary ties only.
export function pickFacePlane(
  lock: FacePlane, camera: THREE.Camera, ndc: THREE.Vector2, objects: THREE.Mesh[],
  osnap: (points: SnapCandidate[]) => SnapHit|null, picked: Pt[], ortho: boolean,
) {
  if (!lock.current()) return null;
  const ray = new THREE.Raycaster();
  camera.updateMatrixWorld();
  ray.setFromCamera(ndc,camera);
  // Raycaster does not use camera near/far clipping. A clipped hit cannot
  // hide a visible face, at the cursor or at a reprojected snap destination.
  const clip = new THREE.Vector3();
  const visibleHits = () => ray.intersectObjects(objects,false).filter(hit => {
    const z = clip.copy(hit.point).project(camera).z;
    return inClip(z);
  });
  const hits = visibleHits();
  const first = hits[0];
  const target = (hit: THREE.Intersection) => hit.object.userData.meshId === lock.face.meshId;
  if (!first || !target(first) || !lock.face.triangleIndices.includes(first.faceIndex ?? -1) ||
      hits.some(h => !target(h) && h.distance <= first.distance+lock.eps)) return null;
  const origin = ray.ray.origin.toArray(), direction = ray.ray.direction.toArray();
  const point = lock.intersect(origin,direction);
  if (!point || !inClip(new THREE.Vector3(...point).project(camera).z)) return null;
  const candidates = picked.length >= 3 ? [{kind:"End" as const,point:picked[0]},...lock.snaps] : lock.snaps;
  // Give real End/Mid targets precedence. The inferred fourth corner still
  // goes through the user's Point filter, pixel radius and a fresh depth test.
  const real = osnap(candidates);
  const corner = !real && lock.fourthCorner(picked);
  const snap = real ?? (corner ? osnap([corner]) : null);
  if (!snap && (!ortho || !picked.length)) return {point,snap:null};
  const adjusted = snap?.point ?? lock.intersect(origin,direction,picked[picked.length-1]);
  if (!adjusted || !lock.contains(adjusted)) return null;

  // A visible cursor does not imply its snap/orthogonal destination is visible.
  // Reproject it; a silhouette corner may have no Float32 triangle hit.
  const world = new THREE.Vector3(...adjusted);
  const p = world.clone().project(camera);
  if (!inClip(p.x) || !inClip(p.y) || !inClip(p.z)) return null;
  ray.setFromCamera(new THREE.Vector2(p.x,p.y),camera);
  const d = ray.ray.origin.distanceTo(world);
  const adjustedHits = visibleHits();
  const front = adjustedHits[0];
  if (snap?.kind === "Point" && (!front || !target(front) || !lock.face.triangleIndices.includes(front.faceIndex ?? -1))) return null;
  if (adjustedHits.some(h => !target(h) ? h.distance <= d+lock.eps :
      !lock.face.triangleIndices.includes(h.faceIndex ?? -1) && h.distance < d-lock.eps)) return null;
  return {point:adjusted,snap};
}
