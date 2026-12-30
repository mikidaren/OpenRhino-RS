import * as THREE from "three";
import type { GumballMode, GumballTransformDelta, TriMeshData } from "../types/blueprint";
import type { RhinoGumballHandleKind } from "./rhinoGumball";
import { invalidateCurvePickBounds } from "./curvePickSpatialIndex";

/** Internal interaction-only quaternion; never serialized to the native command. */
export type GumballWorldDelta = GumballTransformDelta & {worldRotationQuaternion?: readonly [number,number,number,number]};
export interface GumballSnapshot {
  mode: GumballMode;
  selectedIds: string[];
  selectedCurveIds: string[];
  startPos: THREE.Vector3;
  startQuat: THREE.Quaternion;
  startScale: THREE.Vector3;
  startMatrix: THREE.Matrix4;
  originals: { object: THREE.Object3D; matrix: THREE.Matrix4; matrixAutoUpdate?: boolean }[];
}

/* Apply the live pivot delta (vs. drag start) to every original object. */
export function applyGumballDeltaToOriginals(pivot: THREE.Object3D | null | undefined, snap: GumballSnapshot | null | undefined, finishing = false): void {
  if (!pivot || !snap) return;
  pivot.updateMatrixWorld?.(true);
  if (!snap.startMatrix) return;
  const startMatrix = snap.startMatrix.clone();
  if (!Number.isFinite(startMatrix.determinant()) || Math.abs(startMatrix.determinant()) < 1e-30) return;
  const delta = pivot.matrixWorld.clone().multiply(startMatrix.invert());
  const pos = new THREE.Vector3();
  const quat = new THREE.Quaternion();
  const scale = new THREE.Vector3();
  const preview = new THREE.Matrix4();
  const rotatedScale = snap.mode === "scale" && Number.isFinite(snap.startQuat?.w ?? NaN) && Math.abs(snap.startQuat.w) < 0.999999999;
  for (const orig of snap.originals ?? []) {
    if (!orig?.object || !orig.matrix) continue;
    invalidateCurvePickBounds(orig.object);
    preview.multiplyMatrices(delta, orig.matrix);
    if (rotatedScale || orig.matrixAutoUpdate === false) {
      orig.object.matrix.copy(preview);
      orig.object.matrixAutoUpdate = false;
      orig.object.matrixWorldNeedsUpdate = true;
      if (finishing) {
        orig.object.matrixAutoUpdate = orig.matrixAutoUpdate ?? true;
      }
      continue;
    }
    preview.decompose(pos, quat, scale);
    if (!Number.isFinite(pos.x) || !Number.isFinite(quat.x) || !Number.isFinite(scale.x)) continue;
    orig.object.position.copy(pos);
    orig.object.quaternion.copy(quat);
    orig.object.scale.copy(scale);
  }
}

/* Pure drag-delta computation for the Ctrl-copy-aware Gumball commit.
   Returns null when the drag was trivial (no translate/rotate/scale). */
export function buildGumballTransformDelta(
  snap: GumballSnapshot | null | undefined,
  pivot: THREE.Object3D | null | undefined,
  copy: boolean,
): GumballWorldDelta | null {
  if (!snap || !pivot) return null;
  if (!Number.isFinite(pivot.position.x) || !Number.isFinite(pivot.position.y) || !Number.isFinite(pivot.position.z)) return null;
  if (!Number.isFinite(pivot.quaternion.x) || !Number.isFinite(pivot.quaternion.y) || !Number.isFinite(pivot.quaternion.z) || !Number.isFinite(pivot.quaternion.w)) return null;
  if (!Number.isFinite(pivot.scale.x) || !Number.isFinite(pivot.scale.y) || !Number.isFinite(pivot.scale.z)) return null;
  if (!snap.startPos || !Number.isFinite(snap.startPos.x) || !Number.isFinite(snap.startPos.y) || !Number.isFinite(snap.startPos.z)) return null;
  if (!snap.startQuat || !Number.isFinite(snap.startQuat.x) || !Number.isFinite(snap.startQuat.y) || !Number.isFinite(snap.startQuat.z) || !Number.isFinite(snap.startQuat.w) || snap.startQuat.lengthSq() < 1e-30) return null;
  if (!snap.startScale || !Number.isFinite(snap.startScale.x) || !Number.isFinite(snap.startScale.y) || !Number.isFinite(snap.startScale.z)) return null;
  const deltaQuat = pivot.quaternion
    .clone()
    .multiply(snap.startQuat.clone().invert());
  if (!Number.isFinite(deltaQuat.x) || !Number.isFinite(deltaQuat.y) || !Number.isFinite(deltaQuat.z) || !Number.isFinite(deltaQuat.w)) return null;
  const euler = new THREE.Euler().setFromQuaternion(deltaQuat, "ZYX");
  const rotateDeg: [number, number, number] = [
    THREE.MathUtils.radToDeg(euler.x),
    THREE.MathUtils.radToDeg(euler.y),
    THREE.MathUtils.radToDeg(euler.z),
  ];
  if (rotateDeg.some((v) => !Number.isFinite(v))) return null;
  const translateVec = pivot.position.clone().sub(snap.startPos);
  if (!Number.isFinite(translateVec.x) || !Number.isFinite(translateVec.y) || !Number.isFinite(translateVec.z)) return null;
  const scale: [number, number, number] = [
    snap.startScale.x !== 0 ? pivot.scale.x / snap.startScale.x : 1,
    snap.startScale.y !== 0 ? pivot.scale.y / snap.startScale.y : 1,
    snap.startScale.z !== 0 ? pivot.scale.z / snap.startScale.z : 1,
  ];
  if (scale.some((v) => !Number.isFinite(v))) return null;
  const nontrivial =
    translateVec.lengthSq() > 1e-12 ||
    Math.abs(rotateDeg[0]) > 1e-6 ||
    Math.abs(rotateDeg[1]) > 1e-6 ||
    Math.abs(rotateDeg[2]) > 1e-6 ||
    Math.abs(scale[0] - 1) > 1e-9 ||
    Math.abs(scale[1] - 1) > 1e-9 ||
    Math.abs(scale[2] - 1) > 1e-9;
  if (!nontrivial) return null;
  const delta: GumballWorldDelta = {
    mode: snap.mode,
    translate: [translateVec.x, translateVec.y, translateVec.z],
    rotateDeg,
    scale,
    pivot: [snap.startPos.x, snap.startPos.y, snap.startPos.z],
    copy,
    ...(snap.mode === "rotate"?{worldRotationQuaternion:deltaQuat.toArray()}:{}),
  };
  const nonuniform =
    Math.abs(scale[0] - scale[1]) > 1e-9 ||
    Math.abs(scale[1] - scale[2]) > 1e-9 ||
    Math.abs(scale[0] - scale[2]) > 1e-9;
  const rotatedStart = 1 - Math.abs(snap.startQuat.w) > 1e-9;
  if (nonuniform && rotatedStart) {
    const r = new THREE.Matrix4().makeRotationFromQuaternion(snap.startQuat);
    const s = new THREE.Matrix4().makeScale(scale[0], scale[1], scale[2]);
    const m = r.clone().multiply(s).multiply(r.clone().transpose());
    const e = m.elements;
    delta.scaleMatrix = [e[0], e[4], e[8], e[1], e[5], e[9], e[2], e[6], e[10]];
  }
  return delta;
}

export interface GumballPickRecordLike {
  displayEdge?: THREE.LineSegments;
  id: string;
  object: THREE.Object3D;
}

/* All-in-one Rhino 9 Gumball: the reported delta mode follows the handle
   that was actually dragged (arrows/planes/center -> translate, arcs ->
   rotate, scale squares -> scale) instead of a global M/R/S toggle. */
export function gumballModeForHandleKind(kind: RhinoGumballHandleKind | null | undefined): GumballMode {
  if (kind === "rotate") return "rotate";
  if (kind === "scale") return "scale";
  return "translate";
}

/**
 * Area-weighted surface normal of a genuinely planar mesh (a Rhino `Plane`
 * surface / flat plate), or null when the mesh is not planar — opposing
 * normals (a box's top+bottom) cancel out, fanned normals (a cylinder
 * side) fail the 2° cone test.
 */
export function planarMeshNormal(mesh: TriMeshData | null | undefined): THREE.Vector3 | null {
  const pos = mesh?.positions ?? [];
  const idx = mesh?.indices ?? [];
  const triCount = Math.floor(idx.length / 3);
  if (triCount < 1 || pos.length < 3) return null;
  const avg = new THREE.Vector3();
  const normals: THREE.Vector3[] = [];
  let totalArea = 0;
  for (let t = 0; t < triCount; t++) {
    const ai = idx[t * 3];
    const bi = idx[t * 3 + 1];
    const ci = idx[t * 3 + 2];
    if (typeof ai !== "number" || typeof bi !== "number" || typeof ci !== "number") continue;
    if (!Number.isInteger(ai) || !Number.isInteger(bi) || !Number.isInteger(ci)) continue;
    if (ai < 0 || bi < 0 || ci < 0 || ai >= pos.length || bi >= pos.length || ci >= pos.length) continue;
    const a = pos[ai];
    const b = pos[bi];
    const c = pos[ci];
    if (!a || !b || !c) continue;
    if (!Number.isFinite(a[0]) || !Number.isFinite(a[1]) || !Number.isFinite(a[2]) ||
        !Number.isFinite(b[0]) || !Number.isFinite(b[1]) || !Number.isFinite(b[2]) ||
        !Number.isFinite(c[0]) || !Number.isFinite(c[1]) || !Number.isFinite(c[2])) continue;
    const ab = new THREE.Vector3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    const ac = new THREE.Vector3(c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    const n = new THREE.Vector3().crossVectors(ab, ac);
    const twiceArea = n.length();
    if (!Number.isFinite(twiceArea) || twiceArea < 1e-12) continue;
    n.multiplyScalar(1 / twiceArea);
    if (!Number.isFinite(n.x) || !Number.isFinite(n.y) || !Number.isFinite(n.z)) continue;
    normals.push(n);
    avg.addScaledVector(n, twiceArea * 0.5);
    totalArea += twiceArea * 0.5;
  }
  if (normals.length === 0 || !Number.isFinite(totalArea) || totalArea < 1e-9) return null;
  if (!Number.isFinite(avg.lengthSq()) || avg.lengthSq() < 1e-14) return null; /* degenerate: normals cancel */
  const dir = avg.clone().normalize();
  if (!Number.isFinite(dir.x) || !Number.isFinite(dir.y) || !Number.isFinite(dir.z)) return null;
  const cosTol = Math.cos(THREE.MathUtils.degToRad(2));
  for (const n of normals) {
    const d = n.dot(dir);
    if (!Number.isFinite(d) || d < cosTol) return null;
  }
  return dir;
}

/* Snapshot every selected (non-locked) mesh/curve object's local matrix
   plus the pivot's start transform, taken at Gumball drag start. */
export function buildGumballSnapshot(args: {
  mode: GumballMode;
  pivot: THREE.Object3D;
  pickedMeshes: readonly GumballPickRecordLike[] | null | undefined;
  pickedCurves: readonly GumballPickRecordLike[] | null | undefined;
}): GumballSnapshot {
  const { pivot, pickedMeshes, pickedCurves } = args;
  pivot?.updateMatrixWorld?.(true);
  const originals: GumballSnapshot["originals"] = [];
  function capture(object: THREE.Object3D | null | undefined) {
    if (!object) return;
    if (object.matrixAutoUpdate) object.updateMatrix();
    originals.push({ object, matrix: object.matrix.clone(), matrixAutoUpdate: object.matrixAutoUpdate });
  }
  for (const rec of pickedMeshes ?? []) {
    if (!rec) continue;
    capture(rec.object);
    const displayEdge = rec.displayEdge;
    // World-space edges are siblings. Anchored children already inherit the transform.
    if (displayEdge && rec.object?.parent && displayEdge.parent === rec.object.parent) capture(displayEdge);
  }
  for (const rec of pickedCurves ?? []) {
    if (!rec) continue;
    capture(rec.object);
  }
  return {
    mode: args.mode,
    selectedIds: (pickedMeshes ?? []).map((r: any) => r?.id) as string[],
    selectedCurveIds: (pickedCurves ?? []).map((r: any) => r?.id) as string[],
    startPos: pivot.position.clone(),
    startQuat: pivot.quaternion.clone(),
    startScale: pivot.scale.clone(),
    startMatrix: pivot.matrixWorld.clone(),
    originals,
  };
}
