/*
 * Rhino 9 `PointsOn` control-point grips + live `ClippingPlane` section
 * helpers (Wave L3). Pure Three.js builders extracted from
 * `components/Viewport3D.tsx`: white-square grips (gold `#f59e0b` when
 * hovered/active) with dashed light-gray control-polygon lines, the
 * axis/position/flip section-plane factory, and the translucent cyan
 * architectural section gizmo. `_identity` group objects share no state,
 * so the component can rebuild overlays freely on data/selection ticks.
 */
import * as THREE from "three";
import type { CurveData } from "../types/blueprint";

export interface ControlPointHandle {
  targetKind: "curve" | "subd";
  targetId: string;
  pointIndex: number;
  mesh: THREE.Mesh;
}

export interface ClippingPlaneConfig {
  enabled: boolean;
  axis: "z" | "x" | "y";
  position: number;
  flip?: boolean;
}

export const GRIP_COLOR = 0xffffff;
export const GRIP_ACTIVE_COLOR = 0xf59e0b;

function finiteVec(p: [number, number, number] | { x: number; y: number; z: number }): THREE.Vector3 | null {
  const x = Array.isArray(p) ? p[0] : p.x;
  const y = Array.isArray(p) ? p[1] : p.y;
  const z = Array.isArray(p) ? p[2] : p.z;
  if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) return null;
  return new THREE.Vector3(x, y, z);
}

/**
 * Build the `PointsOn` overlay: one white-square grip per control point of
 * every selected curve (plus a dashed light-gray control-polygon through
 * them) and per point of every selected SubD entry in `subdPoints`.
 * Grip size scales cleanly with the overlay bounding box (0.18 floor).
 * Each grip mesh carries `userData.controlPoint = {targetKind, targetId,
 * pointIndex}` (mirrored in the returned `handles`) for raycasting.
 */
export function buildControlPointOverlay(
  curves: CurveData[],
  selectedCurveIds: Set<string>,
  subdPoints: Record<string, [number, number, number][]>,
  selectedMeshIds: Set<string>,
  activeGrip?: { targetId: string; pointIndex: number; targetKind?: "curve" | "subd" } | null,
): { group: THREE.Group; handles: ControlPointHandle[] } {
  const group = new THREE.Group();
  group.name = "RhinoPointsOnOverlay";
  const handles: ControlPointHandle[] = [];

  const safeCurves = Array.isArray(curves) ? curves : [];
  const safeSelectedCurves = selectedCurveIds instanceof Set ? selectedCurveIds : new Set<string>();
  const safeSubd = (subdPoints && typeof subdPoints === "object") ? subdPoints : {};
  const safeSelectedMeshes = selectedMeshIds instanceof Set ? selectedMeshIds : new Set<string>();

  /* Dashed control-polygon lines under the grips (curve CPs only). */
  const polygonSpecs: { targetId: string; closed: boolean; points: THREE.Vector3[] }[] = [];
  const gripSpecs: { targetKind: "curve" | "subd"; targetId: string; pointIndex: number; pos: THREE.Vector3 }[] = [];
  const bounds = new THREE.Box3();
  let hasBounds = false;
  const include = (v: THREE.Vector3) => {
    if (hasBounds) bounds.expandByPoint(v);
    else {
      bounds.copy(new THREE.Box3().makeEmpty().expandByPoint(v));
      hasBounds = true;
    }
  };

  safeCurves.forEach((curve, ci) => {
    if (!curve || typeof curve !== "object") return;
    const targetId = (typeof curve.id === "string" && curve.id.trim().length > 0) ? curve.id : `curve_${ci}`;
    if (!safeSelectedCurves.has(targetId) || !Array.isArray(curve.points) || curve.points.length === 0) return;
    const pts: THREE.Vector3[] = [];
    curve.points.forEach((p, pointIndex) => {
      const v = finiteVec(p);
      if (!v) return;
      pts.push(v);
      gripSpecs.push({ targetKind: "curve", targetId, pointIndex, pos: v });
      include(v);
    });
    if (pts.length >= 2) polygonSpecs.push({ targetId, closed: !!curve.closed && pts.length > 2, points: pts });
  });

  for (const targetId of safeSelectedMeshes) {
    if (typeof targetId !== "string") continue;
    const pts = safeSubd[targetId];
    if (!Array.isArray(pts)) continue;
    pts.forEach((p, pointIndex) => {
      const v = finiteVec(p);
      if (!v) return;
      gripSpecs.push({ targetKind: "subd", targetId, pointIndex, pos: v });
      include(v);
    });
  }

  const diag = hasBounds ? bounds.getSize(new THREE.Vector3()).length() : 0;
  const gripSize = diag > 0 ? THREE.MathUtils.clamp(diag * 0.02, 0.18, 2.5) : 0.18;
  const dash = Math.max(gripSize * 0.9, 0.12);

  for (const spec of polygonSpecs) {
    const geo = new THREE.BufferGeometry().setFromPoints(spec.points);
    const mat = new THREE.LineDashedMaterial({
      color: 0xb8bfcc,
      dashSize: dash,
      gapSize: dash * 0.62,
      transparent: true,
      opacity: 0.85,
      depthTest: false,
    });
    const line = spec.closed ? new THREE.LineLoop(geo, mat) : new THREE.Line(geo, mat);
    line.name = `control_polygon_${spec.targetId}`;
    line.renderOrder = 28;
    /* Lets the viewport drag loop keep the polygon glued to a moving grip. */
    line.userData.controlPolygonTargetId = spec.targetId;
    line.computeLineDistances();
    group.add(line);
  }

  if (gripSpecs.length === 0) return { group, handles };
  const gripGeo = new THREE.BoxGeometry(gripSize, gripSize, gripSize);
  for (const spec of gripSpecs) {
    const isActive =
      !!activeGrip &&
      activeGrip.targetId === spec.targetId &&
      activeGrip.pointIndex === spec.pointIndex &&
      (!activeGrip.targetKind || activeGrip.targetKind === spec.targetKind);
    const mat = new THREE.MeshBasicMaterial({
      color: isActive ? GRIP_ACTIVE_COLOR : GRIP_COLOR,
      depthTest: false,
      transparent: true,
      opacity: 0.98,
    });
    const mesh = new THREE.Mesh(gripGeo, mat);
    mesh.name = `grip_${spec.targetKind}_${spec.targetId}_${spec.pointIndex}`;
    mesh.position.copy(spec.pos);
    mesh.renderOrder = 30;
    mesh.userData.controlPoint = {
      targetKind: spec.targetKind,
      targetId: spec.targetId,
      pointIndex: spec.pointIndex,
    } satisfies Omit<ControlPointHandle, "mesh">;
    group.add(mesh);
    handles.push({ targetKind: spec.targetKind, targetId: spec.targetId, pointIndex: spec.pointIndex, mesh });
  }
  return { group, handles };
}

/** THREE.Plane for a Rhino section config (normal flips with `flip`). */
export function makeThreeClippingPlane(cfg: ClippingPlaneConfig | null | undefined): THREE.Plane {
  const safe = cfg && typeof cfg === "object" ? cfg : ({} as ClippingPlaneConfig);
  const flip = !!safe.flip;
  const position = Number.isFinite(safe.position) ? (safe.position as number) : 0;
  const axis = safe.axis === "x" || safe.axis === "y" || safe.axis === "z" ? safe.axis : "z";
  const normal =
    axis === "x"
      ? new THREE.Vector3(flip ? 1 : -1, 0, 0)
      : axis === "y"
        ? new THREE.Vector3(0, flip ? 1 : -1, 0)
        : new THREE.Vector3(0, 0, flip ? 1 : -1);
  return new THREE.Plane(normal, flip ? -position : position);
}

/**
 * Crisp translucent cyan Rhino-style architectural section frame at the
 * active cut plane: a `extent`-sized rectangle outline + subtle fill
 * (`opacity: 0.08`, `depthWrite: false`, `clippingPlanes: []` so the
 * gizmo itself is never sectioned). Oriented per `cfg.axis`.
 */
export function buildClippingPlaneGizmo(cfg: ClippingPlaneConfig | null | undefined, extent: number): THREE.Group {
  const group = new THREE.Group();
  group.name = "RhinoClippingPlaneGizmo";
  const safe = cfg && typeof cfg === "object" ? cfg : ({} as ClippingPlaneConfig);
  const size = Number.isFinite(extent) && extent > 0 ? extent : 60;
  const half = size / 2;
  const position = Number.isFinite(safe.position) ? (safe.position as number) : 0;
  const axis = safe.axis === "x" || safe.axis === "y" || safe.axis === "z" ? safe.axis : "z";

  const outline: THREE.Vector3[] = [
    new THREE.Vector3(-half, -half, 0),
    new THREE.Vector3(half, -half, 0),
    new THREE.Vector3(half, half, 0),
    new THREE.Vector3(-half, half, 0),
  ];
  const frame = new THREE.LineLoop(
    new THREE.BufferGeometry().setFromPoints(outline),
    new THREE.LineBasicMaterial({
      color: 0x22d3ee,
      transparent: true,
      opacity: 0.95,
      depthTest: false,
      clippingPlanes: [],
    }),
  );
  frame.name = "clipping_plane_frame";
  frame.renderOrder = 26;
  group.add(frame);

  const fill = new THREE.Mesh(
    new THREE.PlaneGeometry(size, size),
    new THREE.MeshBasicMaterial({
      color: 0x22d3ee,
      transparent: true,
      opacity: 0.08,
      depthWrite: false,
      side: THREE.DoubleSide,
      depthTest: false,
      clippingPlanes: [],
    }),
  );
  fill.name = "clipping_plane_fill";
  fill.renderOrder = 25;
  group.add(fill);

  if (axis === "x") {
    group.position.set(position, 0, 0);
    group.rotation.y = Math.PI / 2;
  } else if (axis === "y") {
    group.position.set(0, position, 0);
    group.rotation.x = Math.PI / 2;
  } else {
    group.position.set(0, 0, position);
  }
  return group;
}
