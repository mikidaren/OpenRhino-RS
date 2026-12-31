/*
 * Pure camera helpers for the Rhino-style multi-pane viewport: pane
 * camera creation/resize, RMB-orbit spherical deltas, Shift+RMB pan,
 * wheel zoom-toward-cursor, Ctrl+RMB dolly, `fitCameraToBounds` and
 * `cameraViewMatrix`. Extracted from `components/Viewport3D.tsx`
 * (Wave A modularization); the component keeps thin wrappers so all
 * existing behaviour (OrbitControls still drives live mouse orbit/pan/
 * wheel in the render loop) is preserved 1:1.
 */
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { CameraPreset } from "../types/blueprint";
import { CAMERA_PRESETS, presetDirection, presetUp } from "./constants";
import type { PaneRect } from "./osnap";
import { middleMouseButton, rightMouseButton, type InteractionProfile } from "./interactionProfile";

// Blank-document framing only; fit, saved views and scene units stay untouched.
const INITIAL_PERSPECTIVE_DISTANCE = 47.5;
const INITIAL_ORTHO_HEIGHT = 50;

export interface PaneState {
  preset: CameraPreset;
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  target: THREE.Vector3;
  controls: OrbitControls;
  /** Orthographic frustum height in world units (at zoom 1). */
  viewHeight: number;
}

// Set on capture, before OrbitControls handles pointerdown. Shift reverses
// orbit/pan inside OrbitControls; left-click tools and touch are unchanged.
export function applyPaneMouseProfile(
  controls: OrbitControls, preset: CameraPreset, profile: InteractionProfile = "rhino",
) {
  controls.mouseButtons.LEFT = null;
  controls.mouseButtons.MIDDLE = middleMouseButton(profile);
  controls.mouseButtons.RIGHT = rightMouseButton(profile, preset === "perspective");
}

/** One camera + OrbitControls per preset. */
export function createPaneCameras(
  domElement: HTMLElement,
  startAspect: number,
): Map<CameraPreset, PaneState> {
  const panes = new Map<CameraPreset, PaneState>();
  const startCenter = new THREE.Vector3(0, 0, 10);
  const startAspectSafe = Number.isFinite(startAspect) && startAspect > 0 ? startAspect : 1;
  for (const preset of CAMERA_PRESETS.map((p) => p.id)) {
    let camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
    if (preset === "perspective") {
      camera = new THREE.PerspectiveCamera(45, startAspectSafe, 0.1, 5000);
    } else {
      camera = new THREE.OrthographicCamera(
        -INITIAL_ORTHO_HEIGHT / 2 * startAspectSafe, INITIAL_ORTHO_HEIGHT / 2 * startAspectSafe,
        INITIAL_ORTHO_HEIGHT / 2, -INITIAL_ORTHO_HEIGHT / 2, 0.1, 5000,
      );
    }
    camera.up.copy(presetUp(preset));
    const dist = preset === "perspective" ? INITIAL_PERSPECTIVE_DISTANCE : 250;
    camera.position.copy(startCenter).addScaledVector(presetDirection(preset), dist);
    camera.lookAt(startCenter);

    const target = startCenter.clone();
    const controls = new OrbitControls(camera, domElement);
    controls.target = target;
    controls.enableDamping = true;
    controls.dampingFactor = 0.09;
    controls.screenSpacePanning = true;
    controls.rotateSpeed = 0.85;
    controls.panSpeed = 0.9;
    controls.zoomSpeed = 0.9;
    controls.minDistance = 0.5;
    controls.maxDistance = 2000;
    if (camera instanceof THREE.OrthographicCamera) {
      controls.minZoom = 0.02;
      controls.maxZoom = 200;
    }
    applyPaneMouseProfile(controls, preset);
    controls.touches = { ONE: THREE.TOUCH.ROTATE, TWO: THREE.TOUCH.DOLLY_PAN };
    controls.enabled = false;
    // OrbitControls initializes against world origin; commit the preset target before any pane renders.
    controls.update();
    panes.set(preset, { preset, camera, target, controls, viewHeight: INITIAL_ORTHO_HEIGHT });
  }
  return panes;
}

/** A precision left-pick should use the currently displayed ray, not an
 * unfinished orbit's drifting camera. Flush only residual OrbitControls
 * motion and restore the pose/target exactly; future RMB navigation still
 * uses normal damping. */
export function settleCameraForExactPick(pane:Pick<PaneState,"camera"|"controls">):void{
  const {camera,controls}=pane;
  if(!controls.enableDamping)return;
  const position=camera.position.clone(),rotation=camera.quaternion.clone(),target=controls.target.clone(),zoom=camera.zoom;
  const damping=controls.enableDamping,autoRotate=controls.autoRotate;
  controls.enableDamping=false;controls.autoRotate=false;
  try{
    controls.update();
    camera.position.copy(position);camera.quaternion.copy(rotation);controls.target.copy(target);camera.zoom=zoom;
    camera.updateProjectionMatrix();camera.updateMatrixWorld();
  }finally{controls.enableDamping=damping;controls.autoRotate=autoRotate;}
}

export function applyOrthoFrustum(
  pane: PaneState,
  aspect: number,
  resetZoom = false,
): void {
  if (!(pane.camera instanceof THREE.OrthographicCamera)) return;
  const a = Number.isFinite(aspect) ? Math.max(aspect, 0.0001) : 0.0001;
  const vh = Number.isFinite(pane.viewHeight) && pane.viewHeight > 0 ? pane.viewHeight : INITIAL_ORTHO_HEIGHT;
  const halfH = vh / 2;
  const halfW = halfH * a;
  pane.camera.left = -halfW;
  pane.camera.right = halfW;
  pane.camera.top = halfH;
  pane.camera.bottom = -halfH;
  if (resetZoom || !Number.isFinite(pane.camera.zoom) || pane.camera.zoom <= 0) pane.camera.zoom = 1;
  pane.camera.updateProjectionMatrix();
}

export function syncPaneCameraSizes(
  panes: Map<CameraPreset, PaneState>,
  containerW: number,
  containerH: number,
  paneRectForPreset: (preset: CameraPreset, w: number, h: number) => PaneRect,
): void {
  panes.forEach((pane) => {
    const rect = paneRectForPreset(pane.preset, containerW, containerH);
    const w = Number.isFinite(rect.width) ? rect.width : 0;
    const h = Number.isFinite(rect.height) ? rect.height : 0;
    const aspect = w / Math.max(1, h);
    if (pane.camera instanceof THREE.PerspectiveCamera) {
      pane.camera.aspect = Number.isFinite(aspect) && aspect > 0 ? aspect : 1;
      pane.camera.updateProjectionMatrix();
    } else {
      applyOrthoFrustum(pane, aspect);
    }
  });
}

/**
 * Fit one pane camera to `box` (ZoomExtents). `orthoAspect` is the pane
 * rect aspect computed by the caller (container size is component-owned).
 */
export function fitCameraToBounds(
  pane: PaneState,
  box: THREE.Box3,
  usePresetDir: boolean,
  orthoAspect: number,
  fit: "default" | "import" = "default",
): void {
  const camera = pane.camera;
  if (!box || box.isEmpty()) return;
  const boxCoords = [box.min.x, box.min.y, box.min.z, box.max.x, box.max.y, box.max.z];
  if (!boxCoords.every(Number.isFinite)) return;
  let dir: THREE.Vector3;
  if (usePresetDir) {
    dir = presetDirection(pane.preset);
    camera.up.copy(presetUp(pane.preset));
  } else {
    const cur = camera.position.clone().sub(pane.target);
    dir = cur.lengthSq() > 0.0001 ? cur.normalize() : presetDirection(pane.preset);
  }
  const center = box.getCenter(new THREE.Vector3());
  if (![center.x, center.y, center.z].every(Number.isFinite)) return;
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const radius = Math.max(Number.isFinite(sphere.radius) ? sphere.radius : 0, 1);
  pane.target.copy(center);
  // A fitted CAD or survey-scale drawing may span millions of source units.
  // Fixed 2 km orbit distance / 200x orthographic zoom made its first fit
  // clamp to the wrong eye position and prevented detailed navigation. Adapt
  // to the actual fitted extent, while retaining ordinary small-scene limits.
  const navigationExtent = (distance: number) => {
    pane.controls.maxDistance = Math.max(2000, distance * 4, radius * 4);
    camera.far = Math.max(5000, pane.controls.maxDistance + radius * 2);
    if (camera instanceof THREE.OrthographicCamera) {
      // Permit examination of sub-unit source details even if the uncalibrated
      // drawing spans millions of raw units. This is display, not a unit guess.
      pane.controls.maxZoom = Math.max(200, pane.viewHeight / 0.25);
    }
    camera.updateProjectionMatrix();
  };

  if (camera instanceof THREE.PerspectiveCamera) {
    const aspect = Number.isFinite(camera.aspect) && camera.aspect > 0 ? camera.aspect : 1;
    const halfV = THREE.MathUtils.degToRad(Number.isFinite(camera.fov) ? camera.fov : 45) / 2;
    if (!Number.isFinite(halfV) || halfV <= 0) return;
    const halfH = Math.atan(Math.tan(halfV) * aspect);
    const halfEff = Math.min(halfV, halfH);
    if (!Number.isFinite(halfEff) || halfEff <= 0) return;
    // The 18 m scene overview leaves small imported components almost
    // invisible. Fit their actual extent, except for a point with no scale.
    const detail = fit === "import" && sphere.radius > 0;
    const fitRadius = detail ? sphere.radius : radius;
    const minimum = detail ? Math.max(pane.controls.minDistance, fitRadius + camera.near * 1.08) : 18;
    const sinEff = Math.sin(halfEff);
    if (!Number.isFinite(sinEff) || sinEff <= 0) return;
    const dist = Math.max((fitRadius / sinEff) * 1.08, minimum);
    navigationExtent(dist);
    camera.position.copy(center).addScaledVector(dir, dist);
  } else {
    const aspect = Number.isFinite(orthoAspect) && orthoAspect > 0 ? Math.max(orthoAspect, 0.0001) : 1;
    const halfH = Math.max(radius, radius / aspect) * 1.08;
    if (!Number.isFinite(halfH) || halfH <= 0) return;
    pane.viewHeight = Math.max(halfH * 2, 2);
    const dist = Math.max(250, radius * 4 + 50);
    navigationExtent(dist);
    camera.position.copy(center).addScaledVector(dir, dist);
    applyOrthoFrustum(pane, aspect, true);
  }
  camera.lookAt(center);
  pane.controls.target.copy(center);
  pane.controls.update();
}

/** World→view matrix for `camera` (refreshes its world matrix first). */
export function cameraViewMatrix(camera: THREE.Camera): THREE.Matrix4 {
  camera.updateMatrixWorld();
  return camera.matrixWorldInverse.clone();
}

/* ------------------------------------------------------------------ */
/* Pure pointer-delta camera math (Rhino RMB orbit / Shift+RMB pan /   */
/* wheel zoom). Live dragging in the component still goes through      */
/* OrbitControls; these helpers expose the same conventions          */
/* (rotateSpeed/panSpeed defaults mirror `createPaneCameras`) for      */
/* programmatic moves and tests.                                       */
/* ------------------------------------------------------------------ */

/** Spherical deltas OrbitControls applies for a pixel drag. */
export function orbitDeltaAngles(
  deltaX: number,
  deltaY: number,
  viewportHeightPx: number,
  rotateSpeed = 0.85,
): { theta: number; phi: number } {
  const h = Number.isFinite(viewportHeightPx) && viewportHeightPx > 0 ? Math.max(1, viewportHeightPx) : 1;
  return {
    theta: -((2 * Math.PI * deltaX) / h) * rotateSpeed,
    phi: -((2 * Math.PI * deltaY) / h) * rotateSpeed,
  };
}

export function applyOrbitSphericalDelta(
  camera: THREE.Camera,
  target: THREE.Vector3,
  deltaX: number,
  deltaY: number,
  viewportHeightPx: number,
  rotateSpeed = 0.85,
): void {
  const offset = camera.position.clone().sub(target);
  if (![camera.position.x,camera.position.y,camera.position.z,target.x,target.y,target.z].every(Number.isFinite)) return;
  if (offset.lengthSq() < 1e-12) return;
  const spherical = new THREE.Spherical().setFromVector3(offset);
  const { theta, phi } = orbitDeltaAngles(deltaX, deltaY, viewportHeightPx, rotateSpeed);
  spherical.theta += theta;
  spherical.phi += phi;
  spherical.phi = THREE.MathUtils.clamp(spherical.phi, 0, Math.PI);
  spherical.makeSafe();
  camera.position.copy(target).add(new THREE.Vector3().setFromSpherical(spherical));
  camera.lookAt(target);
}

/** Screen-space pan for a pixel drag (Shift+RMB convention). */
export function panCameraByDelta(
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera,
  target: THREE.Vector3,
  deltaX: number,
  deltaY: number,
  viewportHeightPx: number,
  panSpeed = 0.9,
): void {
  const h = Number.isFinite(viewportHeightPx) && viewportHeightPx > 0 ? viewportHeightPx : 1;
  const hSafe = Math.max(1, h);
  let worldPerPixel: number;
  if (camera instanceof THREE.PerspectiveCamera) {
    const dist = camera.position.distanceTo(target);
    if (!Number.isFinite(dist) || dist < 1e-12) return;
    const fov = Number.isFinite(camera.fov) ? camera.fov : 45;
    worldPerPixel = (2 * dist * Math.tan(THREE.MathUtils.degToRad(fov) / 2)) / hSafe;
    if (!Number.isFinite(worldPerPixel)) return;
  } else {
    const span = Number.isFinite(camera.top) && Number.isFinite(camera.bottom) ? camera.top - camera.bottom : 0;
    const zoom = Number.isFinite(camera.zoom) && camera.zoom > 0 ? camera.zoom : 1;
    worldPerPixel = span / Math.max(zoom, 1e-6) / hSafe;
    if (!Number.isFinite(worldPerPixel)) return;
  }
  camera.updateMatrixWorld();
  const e = camera.matrixWorld.elements;
  const right = new THREE.Vector3(e[0] as number, e[1] as number, e[2] as number).normalize();
  const up = new THREE.Vector3(e[4] as number, e[5] as number, e[6] as number).normalize();
  const move = right
    .multiplyScalar(-deltaX * panSpeed * worldPerPixel)
    .add(up.multiplyScalar(deltaY * panSpeed * worldPerPixel));
  camera.position.add(move);
  target.add(move);
  camera.lookAt(target);
}

/** Distance-scale factor for a wheel delta (`factor < 1` zooms in). */
export function wheelDeltaFactor(deltaY: number): number {
  if (!Number.isFinite(deltaY)) return 1;
  return THREE.MathUtils.clamp(Math.exp(deltaY * 0.001), 0.5, 2);
}

/** Dolly so the world point under the cursor stays under the cursor. */
export function zoomTowardCursor(
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera,
  target: THREE.Vector3,
  anchor: THREE.Vector3,
  factor: number,
  minZoom = 0.02,
  maxZoom = 200,
): void {
  if (!Number.isFinite(factor) || factor <= 0 || factor === 1) return;
  if (![target.x,target.y,target.z,anchor.x,anchor.y,anchor.z].every(Number.isFinite)) return;
  const mn = Number.isFinite(minZoom) && minZoom > 0 ? minZoom : 0.02;
  const mx = Number.isFinite(maxZoom) && maxZoom > mn ? maxZoom : 200;
  const newTarget = anchor.clone().add(target.clone().sub(anchor).multiplyScalar(factor));
  if (!newTarget.toArray().every(Number.isFinite)) return;
  if (camera instanceof THREE.PerspectiveCamera) {
    if (![camera.position.x,camera.position.y,camera.position.z].every(Number.isFinite)) return;
    const offset = camera.position.clone().sub(target).multiplyScalar(factor);
    if (!offset.toArray().every(Number.isFinite)) return;
    camera.position.copy(newTarget).add(offset);
  } else {
    const z = Number.isFinite(camera.zoom) && camera.zoom > 0 ? camera.zoom : 1;
    camera.zoom = THREE.MathUtils.clamp(z / factor, mn, mx);
    if (!Number.isFinite(camera.zoom) || camera.zoom <= 0) camera.zoom = 1;
    camera.updateProjectionMatrix();
  }
  target.copy(newTarget);
  if (camera.position.distanceTo(target) > 1e-12) camera.lookAt(target);
}

/**
 * Ctrl+RMB vertical dolly (exact former Viewport3D inline math):
 * perspective scales distance by exp(dy·0.005) clamped per-step and
 * overall to [0.5, 2000]; ortho scales zoom by exp(−dy·0.005) clamped
 * to [0.02, 200].
 */
export function dollyPaneByDragDelta(pane: PaneState, dy: number): void {
  const camera = pane.camera;
  if (camera instanceof THREE.PerspectiveCamera) {
    const offset = camera.position.clone().sub(pane.target);
    const dist = offset.length();
    if (dist > 0.001 && Number.isFinite(dist)) {
      const factor = THREE.MathUtils.clamp(Math.exp(dy * 0.005), 0.5, 2);
      const minD = Number.isFinite(pane.controls.minDistance) && pane.controls.minDistance > 0 ? pane.controls.minDistance : 0.5;
      const maxD = Number.isFinite(pane.controls.maxDistance) && pane.controls.maxDistance > minD ? pane.controls.maxDistance : 2000;
      const next = THREE.MathUtils.clamp(dist * factor, minD, maxD);
      camera.position.copy(pane.target).addScaledVector(offset.normalize(), next);
      camera.lookAt(pane.target);
      pane.controls.target.copy(pane.target);
    }
  } else {
    const minZ = Number.isFinite(pane.controls.minZoom) && pane.controls.minZoom > 0 ? pane.controls.minZoom : 0.02;
    const maxZ = Number.isFinite(pane.controls.maxZoom) && pane.controls.maxZoom > minZ ? pane.controls.maxZoom : 200;
    const z = Number.isFinite(camera.zoom) && camera.zoom > 0 ? camera.zoom : 1;
    camera.zoom = THREE.MathUtils.clamp(z * Math.exp(-dy * 0.005), minZ, maxZ);
    if (!Number.isFinite(camera.zoom) || camera.zoom <= 0) camera.zoom = 1;
    camera.updateProjectionMatrix();
  }
}

/** Client point → pane NDC (exact former `ndcForClient` formula). */
export function clientToPaneNdc(
  clientX: number,
  clientY: number,
  containerRect: { left: number; top: number; width: number; height: number },
  pane: PaneRect,
): THREE.Vector2 | null {
  if (!Number.isFinite(containerRect.width) || !Number.isFinite(containerRect.height) || containerRect.width <= 0 || containerRect.height <= 0) return null;
  if (!Number.isFinite(pane.width) || !Number.isFinite(pane.height) || pane.width <= 0 || pane.height <= 0) return null;
  const x = clientX - containerRect.left - pane.left;
  const y = clientY - containerRect.top - pane.top;
  return new THREE.Vector2((x / pane.width) * 2 - 1, -(y / pane.height) * 2 + 1);
}
