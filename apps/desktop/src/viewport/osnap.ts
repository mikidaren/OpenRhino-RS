import * as THREE from "three";
import type {
  CameraPreset,
  CurveData,
  InteractiveSessionState,
  ModelingAids,
  OsnapKind,
  RhinoOptionsState,
  SnapHit,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";
import { FOUR_POS, finiteOr } from "./constants";


export interface PaneRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export function paneRectForLayout(
  layout: ViewportLayout,
  preset: CameraPreset,
  w: number,
  h: number,
): PaneRect {
  if (layout !== "4view") return { left: 0, top: 0, width: w, height: h };
  const pos = FOUR_POS[preset];
  return { left: (pos.col * w) / 2, top: (pos.row * h) / 2, width: w / 2, height: h / 2 };
}

export function projectToContainer(
  point: THREE.Vector3,
  camera: THREE.Camera,
  rect: PaneRect,
): { x: number; y: number } | null {
  /* Reject points behind a perspective camera (project() would flip them). */
  if (camera instanceof THREE.PerspectiveCamera) {
    const dir = camera.getWorldDirection(new THREE.Vector3());
    const toPoint = point.clone().sub(camera.position);
    if (dir.dot(toPoint) <= 0) return null;
  }
  const p = point.clone().project(camera);
  if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) return null;
  return {
    x: rect.left + ((p.x + 1) / 2) * rect.width,
    y: rect.top + ((1 - p.y) / 2) * rect.height,
  };
}

export interface SnapCandidate {
  point: [number, number, number];
  kind: Exclude<OsnapKind, "Grid">;
}
export const SNAP_END_CAP = 1100;
export const SNAP_MID_CAP = 1100;
export const SNAP_CEN_CAP = 300;

export function buildSnapCandidates(
  meshes: TriMeshData[],
  curves: CurveData[],
  hiddenIds: ReadonlySet<string>,
  hiddenCurveIds: ReadonlySet<string> = new Set<string>(),
): SnapCandidate[] {
  const ends: SnapCandidate[] = [];
  const mids: SnapCandidate[] = [];
  const cens: SnapCandidate[] = [];
  const seenEnd = new Set<string>();
  const seenMid = new Set<string>();
  const seenCen = new Set<string>();
  const keyOf = (p: [number, number, number]) =>
    `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`;
  const add = (
    list: SnapCandidate[],
    seen: Set<string>,
    cap: number,
    kind: SnapCandidate["kind"],
    p: [number, number, number],
  ) => {
    if (list.length >= cap) return;
    const key = keyOf(p);
    if (seen.has(key)) return;
    seen.add(key);
    list.push({ point: [p[0], p[1], p[2]], kind });
  };
  const midOf = (
    a: [number, number, number],
    b: [number, number, number],
  ): [number, number, number] => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2];

  for (let curveIndex = 0; curveIndex < curves.length; curveIndex++) {
    const curve = curves[curveIndex];
    const curveId = curve.id || "curve_" + curveIndex;
    if (hiddenCurveIds.has(curveId)) continue;
    if (!curve.points || curve.points.length === 0) continue;
    const pts: [number, number, number][] = curve.points.map((p) => [p.x, p.y, p.z]);
    add(ends, seenEnd, SNAP_END_CAP, "End", pts[0]);
    if (!curve.closed && pts.length > 1) {
      add(ends, seenEnd, SNAP_END_CAP, "End", pts[pts.length - 1]);
    }
    const segCount = curve.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < segCount; i++) {
      const a = pts[i % pts.length];
      const b = pts[(i + 1) % pts.length];
      add(mids, seenMid, SNAP_MID_CAP, "Mid", midOf(a, b));
    }
    if (curve.closed && pts.length >= 3) {
      const c: [number, number, number] = [0, 0, 0];
      for (const p of pts) {
        c[0] += p[0];
        c[1] += p[1];
        c[2] += p[2];
      }
      add(cens, seenCen, SNAP_CEN_CAP, "Cen", [c[0] / pts.length, c[1] / pts.length, c[2] / pts.length]);
    }
  }

  for (const mesh of meshes) {
    if (hiddenIds.has(mesh.id)) continue;
    if (mesh.positions && mesh.positions.length > 0) {
      let minX = Infinity, minY = Infinity, minZ = Infinity;
      let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
      for (const p of mesh.positions) {
        if (p[0] < minX) minX = p[0];
        if (p[1] < minY) minY = p[1];
        if (p[2] < minZ) minZ = p[2];
        if (p[0] > maxX) maxX = p[0];
        if (p[1] > maxY) maxY = p[1];
        if (p[2] > maxZ) maxZ = p[2];
      }
      if (Number.isFinite(minX)) {
        add(cens, seenCen, SNAP_CEN_CAP, "Cen", [
          (minX + maxX) / 2,
          (minY + maxY) / 2,
          (minZ + maxZ) / 2,
        ]);
      }
    }
    if (mesh.edges && mesh.edges.length >= 2) {
      for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
        const a = mesh.edges[i];
        const b = mesh.edges[i + 1];
        add(ends, seenEnd, SNAP_END_CAP, "End", a);
        add(ends, seenEnd, SNAP_END_CAP, "End", b);
        add(mids, seenMid, SNAP_MID_CAP, "Mid", midOf(a, b));
      }
    } else if (mesh.indices && mesh.indices.length >= 3 && mesh.positions) {
      for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
        const a = mesh.positions[mesh.indices[i]];
        const b = mesh.positions[mesh.indices[i + 1]];
        const c = mesh.positions[mesh.indices[i + 2]];
        if (!a || !b || !c) continue;
        const pairs: Array<[[number, number, number], [number, number, number]]> = [
          [a, b],
          [b, c],
          [c, a],
        ];
        for (const [p, q] of pairs) {
          add(ends, seenEnd, SNAP_END_CAP, "End", p);
          add(ends, seenEnd, SNAP_END_CAP, "End", q);
          add(mids, seenMid, SNAP_MID_CAP, "Mid", midOf(p, q));
        }
      }
    }
  }
  return [...ends, ...mids, ...cens];
}

export interface OsnapPaneLike {
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  target: THREE.Vector3;
}

export interface FindOsnapHitContext {
  aids: ModelingAids;
  options: RhinoOptionsState | undefined;
  layout: ViewportLayout;
  panes: Map<CameraPreset, OsnapPaneLike>;
  canvasWrapEl: HTMLDivElement | null;
  snapCandidates: SnapCandidate[];
}

export function findOsnapHit(
  clientX: number,
  clientY: number,
  preset: CameraPreset,
  ctx: FindOsnapHitContext,
): SnapHit | null {
  const a = ctx.aids;
  if (!a.osnap) return null;
  const filters = a.osnapFilters;
  const enabled: Record<OsnapKind, boolean> = {
    End: filters?.end ?? true,
    Mid: filters?.mid ?? true,
    Cen: filters?.cen ?? true,
    Grid: filters?.grid ?? true,
  };
  if (!enabled.End && !enabled.Mid && !enabled.Cen) return null;
  const pane = ctx.panes.get(preset);
  const el = ctx.canvasWrapEl;
  if (!pane || !el) return null;
  pane.camera.updateMatrixWorld();
  pane.camera.updateProjectionMatrix();
  const rect = el.getBoundingClientRect();
  if (rect.width === 0 || rect.height === 0) return null;
  const paneRect = paneRectForLayout(ctx.layout, preset, rect.width, rect.height);
  const pointerX = clientX - rect.left;
  const pointerY = clientY - rect.top;
  const isPerspective = pane.camera instanceof THREE.PerspectiveCamera;
  const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
  const v = new THREE.Vector3();
  const toPoint = new THREE.Vector3();
  const osnapRadiusPx = finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) > 0 ? finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) : 14;
  type OsnapCandidateHit = {
    point: [number, number, number];
    screenX: number;
    screenY: number;
    dist2: number;
    camDepth: number;
  };
  const byKind = new Map<Exclude<OsnapKind, "Grid">, OsnapCandidateHit[]>();
  for (const cand of ctx.snapCandidates) {
    if (!enabled[cand.kind]) continue;
    v.set(cand.point[0], cand.point[1], cand.point[2]);
    if (isPerspective) {
      toPoint.copy(v).sub(pane.camera.position);
      if (camDir.dot(toPoint) <= 0) continue;
    }
    /* Camera depth BEFORE project() mutates v into NDC. Front corners
       must beat occluded back corners at a similar screen position. */
    const camDepth = v.distanceTo(pane.camera.position);
    const p = v.project(pane.camera);
    if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) continue;
    if (!(p.z >= -1 && p.z <= 1)) continue;
    const sx = paneRect.left + ((p.x + 1) / 2) * paneRect.width;
    const sy = paneRect.top + ((1 - p.y) / 2) * paneRect.height;
    const dx = sx - pointerX;
    const dy = sy - pointerY;
    const dist2 = dx * dx + dy * dy;
    if (dist2 > osnapRadiusPx * osnapRadiusPx) continue;
    const entry: OsnapCandidateHit = {
      point: [cand.point[0], cand.point[1], cand.point[2]],
      screenX: sx,
      screenY: sy,
      dist2,
      camDepth,
    };
    const list = byKind.get(cand.kind);
    if (list) list.push(entry);
    else byKind.set(cand.kind, [entry]);
  }
  /* Priority End > Mid > Cen (Grid is resolved by the caller). Within a
     kind, a combined score favours closest pixel distance and, as a
     depth tie-break, points closer to the camera. The depth term is
     normalised across the in-radius candidates of that kind, so it can
     overturn only a near-tie on screen (up to half the snap radius). */
  for (const kind of ["End", "Mid", "Cen"] as const) {
    const candidates = byKind.get(kind);
    if (!candidates || candidates.length === 0) continue;
    let minDepth = Infinity;
    let maxDepth = -Infinity;
    for (const c of candidates) {
      if (c.camDepth < minDepth) minDepth = c.camDepth;
      if (c.camDepth > maxDepth) maxDepth = c.camDepth;
    }
    const depthRange = maxDepth - minDepth;
    let bestHit: OsnapCandidateHit | null = null;
    let bestScore = Infinity;
    for (const c of candidates) {
      const pixelDist = Math.sqrt(c.dist2);
      const depthNorm = depthRange > 1e-9 ? (c.camDepth - minDepth) / depthRange : 0;
      const score = pixelDist + depthNorm * osnapRadiusPx * 0.5;
      if (score < bestScore) {
        bestScore = score;
        bestHit = c;
      }
    }
    if (bestHit) {
      return { point: bestHit.point, kind, screenX: bestHit.screenX, screenY: bestHit.screenY };
    }
  }
  return null;
}

export interface ComputeInteractivePointContext {
  session: InteractiveSessionState | null;
  panes: Map<CameraPreset, OsnapPaneLike>;
  aids: ModelingAids;
  options: RhinoOptionsState | undefined;
  layout: ViewportLayout;
  canvasWrapEl: HTMLDivElement | null;
  ndcForClient: (clientX: number, clientY: number, preset: CameraPreset) => THREE.Vector2 | null;
  findOsnapHit: (clientX: number, clientY: number, preset: CameraPreset) => SnapHit | null;
}

export function computeInteractivePoint(
  clientX: number,
  clientY: number,
  preset: CameraPreset,
  shiftKey: boolean,
  ctx: ComputeInteractivePointContext,
): { point: [number, number, number]; snap: SnapHit | null } | null {
  const session = ctx.session;
  const pane = ctx.panes.get(preset);
  if (!session || !pane) return null;
  const ndc = ctx.ndcForClient(clientX, clientY, preset);
  if (!ndc) return null;
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, pane.camera);
  const a = ctx.aids;
  const step = a.gridSnapStep;

  /* Osnap FIRST — before any plane intersection, in every constraint.
     A snapped 3D point keeps its true height instead of being flattened
     onto the construction plane (the old cplane bug). */
  const snap = ctx.findOsnapHit(clientX, clientY, preset);

  if (session.pickConstraint.kind === "height") {
    const base = session.pickConstraint.basePoint;
    if (snap) {
      /* Roof-corner Z wins: keep base X/Y, snap height straight to it. */
      return { point: [base[0], base[1], snap.point[2]], snap };
    }
    const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
    /* Vertical plane through basePoint, normal = horizontal camera forward. */
    const normal = new THREE.Vector3(camDir.x, camDir.y, 0);
    if (normal.lengthSq() < 1e-8) {
      /* Top view looks along Z: height on a vertical plane is degenerate. */
      return { point: [base[0], base[1], base[2]], snap: null };
    }
    normal.normalize();
    const baseVec = new THREE.Vector3(base[0], base[1], base[2]);
    const plane = new THREE.Plane(normal, -normal.dot(baseVec));
    const hit = new THREE.Vector3();
    const heightHitOk =
      ray.ray.intersectPlane(plane, hit) !== null &&
      hit.clone().sub(ray.ray.origin).dot(ray.ray.direction) > 0;
    if (!heightHitOk) {
      return { point: [base[0], base[1], base[2]], snap: null };
    }
    let z = hit.z;
    if (a.gridSnap && step > 0) z = Math.round(z / step) * step;
    return { point: [base[0], base[1], z], snap: null };
  }

  if (snap) return { point: [snap.point[0], snap.point[1], snap.point[2]], snap };

  const picked = session.pickedPoints;
  const last = picked.length > 0 ? picked[picked.length - 1] : null;
  const zPlane = a.planar && last ? last[2] : 0;
  /* Pane-aware construction plane when no object snap hits:
     front -> XZ (y = last?.y ?? 0), right -> YZ (x = last?.x ?? 0),
     top & perspective -> XY (z = zPlane). Ortho/Grid act on the plane's
     own two axes (u, v); the third coordinate stays on the plane. */
  let plane: THREE.Plane;
  if (preset === "front") {
    plane = new THREE.Plane(new THREE.Vector3(0, 1, 0), -(last ? last[1] : 0));
  } else if (preset === "right") {
    plane = new THREE.Plane(new THREE.Vector3(1, 0, 0), -(last ? last[0] : 0));
  } else {
    plane = new THREE.Plane(new THREE.Vector3(0, 0, 1), -zPlane);
  }

  const camPos = pane.camera.position.clone();
  const rayDir = ray.ray.direction.clone();
  const anchorVec = last
    ? new THREE.Vector3(last[0], last[1], last[2])
    : pane.target.clone();
  const isFrontOfCamera = (h: THREE.Vector3): boolean =>
    h.clone().sub(camPos).dot(rayDir) > 0 && h.distanceTo(camPos) < 4000;
  const hit = new THREE.Vector3();
  let hasHit = ray.ray.intersectPlane(plane, hit) !== null && isFrontOfCamera(hit);
  if (!hasHit) {
    /* Looking above the horizon (or parallel): fall back to a
       camera-facing plane through the anchor so picking never fails. */
    const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
    const fallbackPlane = new THREE.Plane().setFromNormalAndCoplanarPoint(camDir, anchorVec);
    const fbHit = new THREE.Vector3();
    if (ray.ray.intersectPlane(fallbackPlane, fbHit) !== null && isFrontOfCamera(fbHit)) {
      hit.copy(fbHit);
      hasHit = true;
    } else {
      return { point: [anchorVec.x, anchorVec.y, anchorVec.z], snap: null };
    }
  }

  let u = preset === "right" ? hit.y : hit.x;
  let v = preset === "top" || preset === "perspective" ? hit.y : hit.z;
  const fixed = preset === "front" ? hit.y : preset === "right" ? hit.x : hit.z;
  const lastPair: [number, number] | null = !last
    ? null
    : preset === "right"
      ? [last[1], last[2]]
      : preset === "front"
        ? [last[0], last[2]]
        : [last[0], last[1]];
  let lockAxis: "u" | "v" | null = null;
  let orthoLockedPoint: [number, number] | null = null;
  /* Shift temporarily toggles Ortho, exactly like Rhino. Angle snap honours
     options.modelingAids.orthoAngleDeg (15/30/45/90, default 90). */
  const orthoActive = Boolean(a.ortho) !== Boolean(shiftKey);
  const orthoAngleDegRaw = finiteOr(ctx.options?.modelingAids.orthoAngleDeg, 90);
  const orthoAngleDeg = orthoAngleDegRaw > 0 ? orthoAngleDegRaw : 90;
  if (orthoActive && lastPair) {
    const [lastU, lastV] = lastPair;
    if (orthoAngleDeg >= 89) {
      if (Math.abs(u - lastU) >= Math.abs(v - lastV)) {
        v = lastV;
        lockAxis = "v";
      } else {
        u = lastU;
        lockAxis = "u";
      }
    } else {
      const dx0 = u - lastU;
      const dy0 = v - lastV;
      const len0 = Math.hypot(dx0, dy0);
      if (len0 > 1e-9) {
        const ang = Math.atan2(dy0, dx0);
        const snapped = Math.round(THREE.MathUtils.radToDeg(ang) / orthoAngleDeg) * orthoAngleDeg;
        const rad = THREE.MathUtils.degToRad(snapped);
        u = lastU + Math.cos(rad) * len0;
        v = lastV + Math.sin(rad) * len0;
        orthoLockedPoint = [u, v];
      }
    }
  }

  const filtersGrid = a.osnapFilters?.grid ?? true;
  const gridActive = a.gridSnap || (a.osnap && filtersGrid);
  if (gridActive && step > 0) {
    u = Math.round(u / step) * step;
    v = Math.round(v / step) * step;
    /* Keep the Ortho-locked coordinate exact after grid snapping. */
    if (lockAxis === "u" && lastPair) u = lastPair[0];
    if (lockAxis === "v" && lastPair) v = lastPair[1];
    if (orthoLockedPoint) { u = orthoLockedPoint[0]; v = orthoLockedPoint[1]; }
  }

  const point: [number, number, number] =
    preset === "front" ? [u, fixed, v] : preset === "right" ? [fixed, u, v] : [u, v, fixed];

  let gridSnapHit: SnapHit | null = null;
  if (a.osnap && filtersGrid && gridActive && step > 0) {
    const el = ctx.canvasWrapEl;
    if (el) {
      const elRect = el.getBoundingClientRect();
      const paneRect = paneRectForLayout(ctx.layout, preset, elRect.width, elRect.height);
      const projected = projectToContainer(new THREE.Vector3(point[0], point[1], point[2]), pane.camera, paneRect);
      if (projected) {
        const dx = projected.x - (clientX - elRect.left);
        const dy = projected.y - (clientY - elRect.top);
        const gridOsnapR = finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) > 0 ? finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) : 14;
        if (dx * dx + dy * dy <= gridOsnapR * gridOsnapR) {
          gridSnapHit = {
            point,
            kind: "Grid",
            screenX: projected.x,
            screenY: projected.y,
          };
        }
      }
    }
  }
  return { point, snap: gridSnapHit };
}
